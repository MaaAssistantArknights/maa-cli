//! The worker process.

use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
};

use base64::prelude::{BASE64_STANDARD, Engine};
use maa_core::Assistant;
use maa_types::{InstanceOptionKey, MessageKind, StaticOptionKey};
use serde_json::Value;

use crate::{
    CallError, DeviceLock, lock,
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
pub(crate) struct Output(Arc<Mutex<()>>);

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

pub(crate) struct Core {
    output: Output,
    loaded: bool,
    instance: Option<Assistant>,
    /// Dropped after the instance, which may still use the device.
    device: Option<(PathBuf, DeviceLock)>,
}

impl Core {
    pub(crate) fn new(output: Output) -> Self {
        Self {
            output,
            loaded: false,
            instance: None,
            device: None,
        }
    }

    pub(crate) fn handle(&mut self, request: Request) -> Result<Value, CallError> {
        Ok(match request {
            Request::Load(spec) => self.load(&spec)?.into(),
            Request::Version(library) => self.version(&library)?.into(),
            Request::LockDevice(path) => self.lock_device(path)?.into(),
            Request::CreateInstance(options) => self.create_instance(&options)?.into(),
            Request::AppendTask { task_type, params } => {
                self.ensure_idle()?;
                self.instance()?
                    .append_task(task_type, params.to_string())?
                    .into()
            }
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
            Request::Screencap => self.instance()?.async_screencap(false)?.into(),
            Request::Click { x, y } => {
                self.ensure_idle()?;
                self.instance()?.async_click(x, y, false)?.into()
            }
            Request::Image => self
                .instance()?
                .get_image()?
                .map(|image| BASE64_STANDARD.encode(image))
                .into(),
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

    /// MaaCore accepts these calls while stopped tasks are still winding down, but a start silently
    /// cancels the stop and continues the old tasks, and an appended task is removed in place of
    /// the old one.
    fn ensure_idle(&self) -> Result<(), CallError> {
        if self.running() {
            Err(CallError::Busy)
        } else {
            Ok(())
        }
    }

    /// Called before loading: a failed attempt may leave some settings behind.
    fn mark_loaded(&mut self) -> Result<(), CallError> {
        if std::mem::replace(&mut self.loaded, true) {
            Err(CallError::AlreadyLoaded)
        } else {
            Ok(())
        }
    }

    fn version(&mut self, library: &Path) -> Result<String, CallError> {
        self.mark_loaded()?;
        Assistant::load(library)?;
        Ok(Assistant::get_version()?)
    }

    fn lock_device(&mut self, path: PathBuf) -> Result<(), CallError> {
        match &self.device {
            Some((locked, _)) if *locked == path => Ok(()),
            Some(_) => Err(CallError::OtherDevice),
            None => {
                let lock = DeviceLock::lock(&path)?.ok_or(CallError::DeviceInUse)?;
                self.device = Some((path, lock));
                Ok(())
            }
        }
    }

    fn load(&mut self, spec: &CoreSpec) -> Result<(), CallError> {
        self.mark_loaded()?;
        lock::hold_shared(&spec.locks)?;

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
        for request in [
            Request::Start,
            Request::Stop,
            Request::Connected,
            Request::Screencap,
            Request::Click { x: 0, y: 0 },
            Request::Image,
        ] {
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
        for request in [Request::Version(spec.library.clone()), Request::Load(spec)] {
            assert_eq!(core.handle(request), Err(CallError::AlreadyLoaded));
        }
    }
}
