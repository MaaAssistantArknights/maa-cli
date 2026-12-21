//! The worker process.

use std::{
    io::{self, BufRead, Write},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
};

use maa_core::Assistant;
use maa_types::{InstanceOptionKey, MessageKind, StaticOptionKey};
use serde_json::Value;

use crate::{
    CallError,
    protocol::{
        Callback, CoreSpec, InstanceOptions, Message, OcrDevice, PROTOCOL_VERSION, Request,
    },
};

/// Handle requests from standard input until the client asks for a shutdown.
///
/// Standard output carries the replies, so nothing else in the process may write to it.
///
/// The process exits immediately when standard input is closed, even in the middle of a call:
/// the client is gone and nobody else can stop MaaCore.
pub fn serve() -> io::Result<()> {
    let (sender, requests) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if sender.send(serde_json::from_str(&line)).is_err() {
                return;
            }
        }
        std::process::exit(0);
    });

    let output = Output::default();
    output.send(&Message::Hello {
        protocol: PROTOCOL_VERSION,
    })?;

    let mut core = Core::new(output.clone());
    for request in requests {
        let request = request?;
        let shutdown = matches!(request, Request::Shutdown);
        output.send(&Message::Reply(core.handle(request)))?;
        if shutdown {
            break;
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
struct Output(Arc<Mutex<()>>);

impl Output {
    fn send(&self, message: &Message) -> io::Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');

        let _guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut stdout = io::stdout().lock();
        stdout.write_all(&line)?;
        stdout.flush()
    }
}

struct Core {
    output: Output,
    loaded: bool,
    instance: Option<Assistant>,
}

impl Core {
    fn new(output: Output) -> Self {
        Self {
            output,
            loaded: false,
            instance: None,
        }
    }

    fn handle(&mut self, request: Request) -> Result<Value, CallError> {
        Ok(match request {
            Request::Load(spec) => self.load(&spec)?.into(),
            Request::CreateInstance(options) => self.create_instance(&options)?.into(),
            Request::AppendTask { task_type, params } => self
                .instance()?
                .append_task(task_type, params.to_string())?
                .into(),
            // A blocking connect would keep the worker from answering anything else.
            Request::Connect(connection) => self
                .instance()?
                .async_connect(
                    connection.adb_path,
                    connection.address,
                    connection.config,
                    false,
                )?
                .into(),
            Request::Connected => self.instance()?.connected().into(),
            Request::Start => {
                self.ensure_idle()?;
                self.instance()?.start()?.into()
            }
            Request::Running => self.running().into(),
            Request::Stop => self.instance()?.stop()?.into(),
            Request::Shutdown => {
                self.instance = None;
                Value::Null
            }
        })
    }
}

impl Core {
    fn instance(&self) -> Result<&Assistant, CallError> {
        self.instance.as_ref().ok_or(CallError::NoInstance)
    }

    fn running(&self) -> bool {
        self.instance.as_ref().is_some_and(Assistant::running)
    }

    /// MaaCore accepts a start while stopped tasks are still winding down, which silently cancels
    /// the stop and continues the old tasks.
    fn ensure_idle(&self) -> Result<(), CallError> {
        if self.running() {
            Err(CallError::Busy)
        } else {
            Ok(())
        }
    }

    fn load(&mut self, spec: &CoreSpec) -> Result<(), CallError> {
        // Set before loading: a failed attempt may leave some settings behind.
        if std::mem::replace(&mut self.loaded, true) {
            return Err(CallError::AlreadyLoaded);
        }

        Assistant::load(&spec.library)?;
        Assistant::set_user_dir(spec.user_dir.as_path())?;
        match &spec.ocr {
            Some(OcrDevice::Cpu) => Assistant::set_static_option(StaticOptionKey::CpuOCR, true)?,
            Some(OcrDevice::Gpu(selector)) => {
                Assistant::set_static_option(StaticOptionKey::GpuOCR, selector.as_str())?;
            }
            None => {}
        }
        for resource in &spec.resources {
            Assistant::load_resource(resource.as_path())?;
        }
        Ok(())
    }

    fn create_instance(&mut self, options: &InstanceOptions) -> Result<(), CallError> {
        self.ensure_idle()?;
        self.instance = None;

        let output = self.output.clone();
        let instance =
            Assistant::new_with_callback(move |kind: MessageKind, details: Option<&str>| {
                let details = details.map_or(Value::Null, |details| {
                    serde_json::from_str(details).unwrap_or_else(|_| details.into())
                });
                // This only fails if the client is gone, and then the process exits anyway.
                let _ = output.send(&Message::Callback(Callback { kind, details }));
            })?;

        if let Some(mode) = options.touch_mode {
            instance.set_instance_option(InstanceOptionKey::TouchMode, mode)?;
        }
        if let Some(pause) = options.deployment_with_pause {
            instance.set_instance_option(InstanceOptionKey::DeploymentWithPause, pause)?;
        }
        if let Some(enabled) = options.adb_lite_enabled {
            instance.set_instance_option(InstanceOptionKey::AdbLiteEnabled, enabled)?;
        }
        if let Some(kill) = options.kill_adb_on_exit {
            instance.set_instance_option(InstanceOptionKey::KillAdbOnExit, kill)?;
        }
        if let Some(client_type) = options.client_type {
            instance.set_instance_option(InstanceOptionKey::ClientType, client_type.to_str())?;
        }

        self.instance = Some(instance);
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn calls_need_an_instance() {
        let mut core = Core::new(Output::default());
        assert_eq!(core.handle(Request::Running), Ok(json!(false)));
        for request in [Request::Start, Request::Stop, Request::Connected] {
            assert_eq!(core.handle(request), Err(CallError::NoInstance));
        }
    }

    #[test]
    fn load_once() {
        let spec = CoreSpec {
            library: "/missing/libMaaCore".into(),
            user_dir: "/missing".into(),
            ocr: None,
            resources: vec![],
            locks: vec![],
        };
        let mut core = Core::new(Output::default());
        assert!(matches!(
            core.handle(Request::Load(spec.clone())),
            Err(CallError::Core(_))
        ));
        assert_eq!(
            core.handle(Request::Load(spec)),
            Err(CallError::AlreadyLoaded)
        );
    }
}
