use std::{fs::File, io};

/// Takes standard output for the protocol, and redirects everything that is written to it from now
/// on to standard error.
///
/// Programs started by MaaCore, such as the adb server, do not inherit the returned copy.
#[cfg(unix)]
pub(super) fn take_stdout() -> io::Result<File> {
    use std::os::fd::AsFd;

    let output = io::stdout().as_fd().try_clone_to_owned()?;
    rustix::stdio::dup2_stdout(io::stderr())?;
    Ok(output.into())
}

/// Takes standard output for the protocol, and redirects everything that is written to it from now
/// on to standard error, or nowhere if there is none.
///
/// Windows and the C runtime, which MaaCore uses, each have their own standard output.
#[cfg(windows)]
pub(super) fn take_stdout() -> io::Result<File> {
    use std::os::windows::io::{AsHandle, AsRawHandle, IntoRawHandle};

    use windows_sys::Win32::System::Console::{STD_OUTPUT_HANDLE, SetStdHandle};

    const STDOUT: libc::c_int = 1;

    let output = io::stdout().as_handle().try_clone_to_owned()?;

    let stderr = io::stderr();
    let target = if stderr.as_raw_handle().is_null() {
        File::options().write(true).open("NUL")?
    } else {
        stderr.as_handle().try_clone_to_owned()?.into()
    };

    // SAFETY: The handle is valid, and the C runtime owns it from now on.
    let fd = unsafe { libc::open_osfhandle(target.into_raw_handle() as libc::intptr_t, 0) };
    // SAFETY: Both are plain calls of the C runtime with valid file descriptors.
    if fd == -1 || unsafe { libc::dup2(fd, STDOUT) } == -1 {
        // The C runtime does not report its errors to Windows.
        return Err(io::Error::other(
            "cannot redirect the standard output of the C runtime",
        ));
    }
    // SAFETY: The file descriptor was opened above and is not used any more.
    unsafe { libc::close(fd) };
    // SAFETY: Standard output of the C runtime was just opened and stays open.
    if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, libc::get_osfhandle(STDOUT) as _) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(output.into())
}
