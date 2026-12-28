use std::path::Path;

use super::{EnvError, Result, Target, process::Process};

pub(crate) struct Game {
    path: Option<String>,
    title: Option<String>,
}

impl Game {
    pub(super) fn new(path: Option<&str>, title: Option<&str>) -> Result<Self> {
        if !cfg!(windows) {
            return Err(EnvError::Unsupported("Win32 requires Windows".into()));
        }
        if let Some(path) = path {
            let path = Path::new(path);
            if !path.is_absolute()
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                return Err(EnvError::Window(
                    "device.path must be an absolute path to a game executable (.exe)".into(),
                ));
            }
        }
        Ok(Self {
            path: path.map(str::to_owned),
            title: title.map(str::to_owned),
        })
    }

    pub(super) fn find(&self) -> Result<Option<Target>> {
        platform::find(self.path.as_deref(), self.title.as_deref())
    }

    pub(super) async fn ensure_running(&self, start: bool, started: &mut bool) -> Result<Target> {
        if let Some(target) = self.find()? {
            return Ok(target);
        }
        if !start {
            return Err(EnvError::NotRunning(format!(
                "the visible Win32 window for {}",
                self.path.as_deref().unwrap_or("Arknights.exe")
            )));
        }
        let path = self.path.as_deref().ok_or_else(|| {
            EnvError::Window("start Arknights.exe first or set device.path to its full path".into())
        })?;
        let mut command = tokio::process::Command::new(path);
        if let Some(parent) = Path::new(path).parent() {
            command.current_dir(parent);
        }
        let mut child = match Process::spawn(command) {
            Ok(child) => Some(child),
            #[cfg(windows)]
            Err(EnvError::Run { source, .. }) if source.raw_os_error() == Some(740) => {
                // Let Windows handle a game that requests elevation in its manifest.
                let path = path.to_owned();
                tokio::task::spawn_blocking(move || platform::open(&path))
                    .await
                    .map_err(|e| EnvError::Window(e.to_string()))??;
                None
            }
            Err(error) => return Err(error),
        };
        *started = true;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if let Some(target) = self.find()? {
                return Ok(target);
            }
            if let Some(process) = &mut child
                && let Some(status) = process.exit_status()?
                && let Some(child) = child.take()
            {
                if !status.success() {
                    return Err(child.failed(status));
                }
                return Err(EnvError::Window(
                    "the game exited before its window appeared".into(),
                ));
            }
        }
    }

    pub(crate) async fn close(&self) -> Result<()> {
        super::limited(
            super::STOP_LIMIT,
            "the Win32 game to close",
            self.close_window(),
        )
        .await
    }

    async fn close_window(&self) -> Result<()> {
        if let Some(target) = self.find()? {
            platform::close(&target)?;
            while self.find()?.as_ref() == Some(&target) {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{EnvError, Result, Target};

    pub(super) fn find(_: Option<&str>, _: Option<&str>) -> Result<Option<Target>> {
        Err(EnvError::Unsupported("Win32 requires Windows".into()))
    }

    pub(super) fn close(_: &Target) -> Result<()> {
        Err(EnvError::Unsupported("Win32 requires Windows".into()))
    }
}

#[cfg(windows)]
mod platform {
    use std::{
        io,
        num::{NonZeroU32, NonZeroUsize},
    };

    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
            WM_CLOSE,
        },
    };

    use super::{EnvError, Path, Result, Target};

    pub(super) fn open(path: &str) -> Result<()> {
        use std::ptr::{null, null_mut};

        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let dir = Path::new(path)
            .parent()
            .and_then(Path::to_str)
            .unwrap_or_default();
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let (file, dir) = (wide(path), wide(dir));
        // SAFETY: both buffers are NUL-terminated and live until ShellExecuteW returns.
        let code = unsafe {
            ShellExecuteW(
                null_mut(),
                windows_sys::w!("open"),
                file.as_ptr(),
                null(),
                dir.as_ptr(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if code <= 32 {
            return Err(EnvError::Window(format!(
                "Windows could not open the game (ShellExecute error {code})"
            )));
        }
        Ok(())
    }

    struct Search<'a> {
        path: Option<&'a str>,
        title: Option<&'a str>,
        matches: Vec<Target>,
    }

    pub(super) fn find(path: Option<&str>, title: Option<&str>) -> Result<Option<Target>> {
        let mut search = Search {
            path,
            title,
            matches: Vec::new(),
        };
        // SAFETY: EnumWindows calls visit synchronously with this live, exclusive Search.
        if unsafe { EnumWindows(Some(visit), (&raw mut search) as LPARAM) } == 0 {
            return Err(EnvError::Window(io::Error::last_os_error().to_string()));
        }
        if search.matches.len() > 1 {
            return Err(EnvError::Window(
                "multiple windows match, specify a unique device.window_name".into(),
            ));
        }
        Ok(search.matches.pop())
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        // SAFETY: only find supplies this pointer, which remains valid for this callback.
        let search = unsafe { &mut *(data as *mut Search<'_>) };
        if let Some(window) = matching_window(hwnd, search) {
            search.matches.push(window);
        }
        1
    }

    fn owner(hwnd: HWND) -> Option<NonZeroU32> {
        let mut pid = 0;
        // SAFETY: the OS validates the handle and pid is writable.
        unsafe { GetWindowThreadProcessId(hwnd, &raw mut pid) };
        NonZeroU32::new(pid)
    }

    fn matching_window(hwnd: HWND, search: &Search<'_>) -> Option<Target> {
        let pid = owner(hwnd)?;
        // SAFETY: no OS pointer is dereferenced by Rust. The buffers remain writable for
        // their reported lengths, and we close only the process handle we opened.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return None;
            }
            let mut text = [0u16; 1024];
            let len = usize::try_from(GetWindowTextW(hwnd, text.as_mut_ptr(), 1024)).ok()?;
            if len == 0
                || search
                    .title
                    .is_some_and(|t| !t.encode_utf16().eq(text[..len].iter().copied()))
            {
                return None;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid.get());
            if handle.is_null() {
                return None;
            }
            let mut buf = vec![0u16; 32768];
            let mut size = 32768;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &raw mut size);
            CloseHandle(handle);
            if ok == 0 {
                return None;
            }
            let image = String::from_utf16(&buf[..size as usize]).ok()?;
            let matched = match search.path {
                Some(path) => Path::new(&image)
                    .as_os_str()
                    .eq_ignore_ascii_case(path.replace('/', "\\").as_str()),
                None => Path::new(&image)
                    .file_name()?
                    .eq_ignore_ascii_case("Arknights.exe"),
            };
            if !matched {
                return None;
            }
        }
        Some(Target::Win32 {
            hwnd: NonZeroUsize::new(hwnd as usize)?,
            pid,
        })
    }

    pub(super) fn close(target: &Target) -> Result<()> {
        let Target::Win32 { hwnd, pid } = target else {
            unreachable!()
        };
        let hwnd = hwnd.get() as HWND;
        if owner(hwnd) != Some(*pid) {
            return Ok(());
        }
        // SAFETY: WM_CLOSE carries no pointers. Do not terminate an unresponsive game.
        if unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) } == 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::PermissionDenied {
                return Err(EnvError::Window("cannot close the game: access denied. Close it manually or run the executor at the same privilege level as the game".into()));
            }
            return Err(EnvError::Window(error.to_string()));
        }
        Ok(())
    }
}
