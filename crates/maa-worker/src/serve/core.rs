use std::path::Path;

use maa_core::{Assistant, Result};
use maa_types::{InstanceOptionKey, MessageKind, StaticOptionKey, primitive::AsstTaskId};

use super::ConnectParams;
use crate::{CoreSpec, OcrDevice, Rejected, Task};

/// The part of MaaCore that a worker uses, which tests can replace.
pub(crate) trait Core: Sized {
    /// Loads the library and returns its version.
    fn load(library: &Path) -> Result<String, Rejected>;

    /// Loads the resources and creates the instance. The library must be loaded.
    ///
    /// MaaCore calls the callback from a thread of its own, in the order in which things happened.
    fn init(
        spec: &CoreSpec,
        user_dir: &Path,
        callback: impl Fn(MessageKind, Option<&str>) + Send + Sync + 'static,
    ) -> Result<Self, Rejected>;

    /// Starts connecting. An `AsyncCallInfo` reports the result, also for the next two.
    fn connect(&self, params: ConnectParams<'_>) -> Result<()>;
    fn screencap(&self) -> Result<()>;
    fn click(&self, x: i32, y: i32) -> Result<()>;
    /// Returns the last screenshot encoded as PNG.
    fn image(&self) -> Result<Option<Vec<u8>>>;

    fn append(&self, task: &Task) -> Result<AsstTaskId>;
    fn start(&self) -> Result<()>;
    fn stop(&self) -> Result<()>;
    fn running(&self) -> bool;

    fn set_deployment_with_pause(&self, enabled: bool) -> Result<()>;
}

impl Core for Assistant {
    fn load(library: &Path) -> Result<String, Rejected> {
        Assistant::load(library)?;
        Ok(Assistant::get_version()?)
    }

    fn init(
        spec: &CoreSpec,
        user_dir: &Path,
        callback: impl Fn(MessageKind, Option<&str>) + Send + Sync + 'static,
    ) -> Result<Self, Rejected> {
        Assistant::set_user_dir(user_dir)?;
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
        Ok(Assistant::new_with_callback(callback)?)
    }

    fn connect(&self, params: ConnectParams<'_>) -> Result<()> {
        let params = match params {
            ConnectParams::Connect(endpoint) => endpoint,
            ConnectParams::Attach {
                client_type,
                hwnd,
                pid,
                methods,
            } => {
                #[cfg(windows)]
                {
                    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
                    let mut owner = 0;
                    // SAFETY: the handle is opaque and owner is writable for this call.
                    unsafe { GetWindowThreadProcessId(hwnd.get() as _, &raw mut owner) };
                    if owner != pid.get() {
                        return Err(maa_core::Error::MAAError);
                    }
                    self.set_instance_option(InstanceOptionKey::ClientType, client_type)?;
                    self.async_attach_window(
                        hwnd,
                        methods.screencap_method as u64,
                        methods.mouse_method as u64,
                        methods.keyboard_method as u64,
                        false,
                    )?;
                    return Ok(());
                }
                #[cfg(not(windows))]
                {
                    let _ = (client_type, hwnd, pid, methods);
                    return Err(maa_core::Error::MAAError);
                }
            }
        };
        self.set_instance_option(InstanceOptionKey::TouchMode, params.touch_mode)?;
        self.set_instance_option(InstanceOptionKey::AdbLiteEnabled, params.adb_lite)?;
        self.set_instance_option(InstanceOptionKey::ClientType, params.client_type)?;
        if let Some(extras) = params.extras {
            Assistant::set_connection_extras(params.config, extras.to_string())?;
        }
        self.async_connect(params.adb_path, params.address, params.config, false)?;
        Ok(())
    }

    fn screencap(&self) -> Result<()> {
        self.async_screencap(false)?;
        Ok(())
    }

    fn click(&self, x: i32, y: i32) -> Result<()> {
        self.async_click(x, y, false)?;
        Ok(())
    }

    fn image(&self) -> Result<Option<Vec<u8>>> {
        self.get_image()
    }

    fn append(&self, task: &Task) -> Result<AsstTaskId> {
        self.append_task(task.kind, task.params.get())
    }

    fn start(&self) -> Result<()> {
        Assistant::start(self)
    }

    fn stop(&self) -> Result<()> {
        Assistant::stop(self)
    }

    fn running(&self) -> bool {
        Assistant::running(self)
    }

    fn set_deployment_with_pause(&self, enabled: bool) -> Result<()> {
        self.set_instance_option(InstanceOptionKey::DeploymentWithPause, enabled)
    }
}

/// Tests with the installed MaaCore and a script in place of adb.
#[cfg(all(test, unix))]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    use maa_run_types::{Adb, AdbTouchMode, Controller};
    use maa_types::{ClientType, TaskType};
    use serde_json::json;
    use tokio::time::{sleep, timeout};

    use crate::{Connection, CoreSpec, Error, Event, Events, Rejected, Task, Worker, testing};

    const DEVICE: &str = r#"case "$*" in
devices) printf '127.0.0.1:1\tdevice\n' ;;
connect*) echo connected ;;
*android_id) echo 0123456789abcdef ;;
*version.release) echo 11 ;;
*'wm size'*) printf '1920\n1080\n' ;;
*gzip*) gzip -1 < screen ;;
*'input tap'*) ;;
*) exit 1 ;;
esac
"#;

    async fn launch(dir: &Path) -> (Worker, Events) {
        // Set by `cargo x test`. The resources are next to the directory of the library.
        let library = PathBuf::from(std::env::var_os("MAA_CORE_DIR").unwrap());
        let lock = dir.join("core.lock");
        fs::write(&lock, "").unwrap();
        let core = CoreSpec {
            library: library.join(maa_dirs::MAA_CORE_LIB),
            resources: vec![library.parent().unwrap().to_owned()],
            locks: vec![lock],
            ocr: None,
        };
        let launcher = testing::launcher("real");
        let version = launcher.core_version(&core.library).await.unwrap();
        let (worker, events) = launcher.launch(&core, dir, drop).await.unwrap();
        assert!(version.starts_with('v'), "{version}");
        assert_eq!(worker.version(), version);
        (worker, events)
    }

    /// Write a script that logs its arguments and then behaves like adb.
    fn connection(dir: &Path, script: &str) -> Connection {
        let adb = dir.join("adb");
        let script = format!(
            "#!/bin/sh\ncd '{}'\necho \"$*\" >> log\n{script}",
            dir.display()
        );
        fs::write(&adb, script).unwrap();
        fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
        let mut endpoint = testing::adb("127.0.0.1:1");
        endpoint.adb_path = adb.to_str().unwrap().to_owned();
        Connection {
            client_type: ClientType::Official,
            controller: Controller::Adb(Adb {
                adb: endpoint,
                config: "General".to_owned(),
                touch_mode: AdbTouchMode::Adb,
            }),
        }
    }

    fn log(dir: &Path) -> String {
        fs::read_to_string(dir.join("log")).unwrap()
    }

    async fn next(events: &mut Events) -> Event {
        let event = timeout(Duration::from_secs(30), events.recv()).await;
        event.expect("MaaCore must answer").unwrap()
    }

    #[tokio::test]
    #[ignore = "need installed MaaCore"]
    async fn control_device() {
        if std::env::var_os("SKIP_CORE_TEST").is_some() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // Width, height, format and opaque pixels.
        let mut screen: Vec<u8> = [1920u32, 1080, 1].map(u32::to_le_bytes).concat();
        screen.resize(screen.len() + 1920 * 1080 * 4, 0xff);
        fs::write(dir.path().join("screen"), screen).unwrap();

        let (mut worker, mut events) = launch(dir.path()).await;
        let broken = connection(dir.path(), "exit 1");
        assert!(matches!(
            worker.connect(&broken).await,
            Err(Error::Rejected(Rejected::ConnectFailed(problem))) if problem != "unknown"
        ));
        let device = connection(dir.path(), DEVICE);
        worker.connect(&device).await.unwrap();
        worker.connect(&device).await.unwrap();

        let frame = worker.screenshot().await.unwrap();
        assert!(frame.png().starts_with(b"\x89PNG\r\n\x1a\n"));
        // The size is at the start of the header chunk.
        let size = [1280u32, 720].map(u32::to_be_bytes).concat();
        assert_eq!(frame.png()[16..24], size);

        let start_up = |client_type| {
            Task::new(TaskType::StartUp, &json!({ "client_type": client_type })).unwrap()
        };
        let valid = start_up("Official");
        assert!(matches!(
            worker.check(&[valid.clone(), start_up("Unknown")]).await,
            Err(Error::Rejected(Rejected::InvalidTask { index: 1 }))
        ));

        for _ in 0..2 {
            worker.start(&valid).await.unwrap();
            while !matches!(next(&mut events).await, Event::Message(message) if message.kind == maa_callback::EventKind::TaskChainStart)
            {
            }
            worker.stop().await.unwrap();
            while !matches!(next(&mut events).await, Event::Finished { connected: true }) {}
        }
        // Nothing is left that could still be running, so this is not `Busy`.
        worker.start(&valid).await.unwrap();
        worker.stop().await.unwrap();
        while !matches!(next(&mut events).await, Event::Finished { .. }) {}

        worker.click(640, 360).await.unwrap();
        assert!(log(dir.path()).contains("input tap 960 540\n"));

        worker.shutdown().await.unwrap();
        assert!(!log(dir.path()).contains("kill-server"));
    }

    #[tokio::test]
    #[ignore = "need installed MaaCore"]
    async fn give_up_connecting() {
        if std::env::var_os("SKIP_CORE_TEST").is_some() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (mut worker, _events) = launch(dir.path()).await;
        let stuck = connection(dir.path(), "touch started\nsleep 5\ntouch finished\n");

        let attempt = async {
            while !dir.path().join("started").exists() {
                sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::select! {
            result = worker.connect(&stuck) => panic!("{result:?}"),
            result = timeout(Duration::from_secs(4), attempt) => result.unwrap(),
        }
        let start = Instant::now();
        worker.kill().await;
        assert!(start.elapsed() < Duration::from_secs(1));

        // Adb survives the worker, but keeps none of its locks.
        let lock = fs::File::open(dir.path().join("core.lock")).unwrap();
        lock.try_lock().unwrap();
        assert!(!dir.path().join("finished").exists());
    }
}
