//! Starting a program with its three ends, and stopping it with everything it started.
//!
//! macOS: the ends are sockets, because a socket can be read with a time limit, and the program leads a process group.
//! Windows: the ends are pipes with a thread each, and the program is in a job object. Killing the job closes the
//! pipes, so the threads end too.

use std::process::{Child, Command};

/// What a started program is reached by.
pub struct Started {
    pub child: Child,
    pub group: Group,
    pub to: To,
    pub from: From,
    pub errors: Errors,
}

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{Read, Result, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::time::Duration;

    #[derive(Debug)]
    pub struct Group(i32);

    impl Group {
        pub fn kill(&self) {
            unsafe extern "C" {
                fn killpg(group: i32, signal: i32) -> i32;
            }
            const SIGKILL: i32 = 9;
            // SAFETY: a plain system call with two numbers; std has no way to stop a whole process group.
            unsafe { killpg(self.0, SIGKILL) };
        }
    }

    pub struct To(UnixStream);
    pub struct From(UnixStream);
    pub struct Errors(UnixStream);

    impl To {
        /// As much as goes in now. `WouldBlock` when it is full.
        pub fn write(&mut self, bytes: &[u8]) -> Result<usize> {
            self.0.write(bytes)
        }
        pub fn close(self) {
            let _ = self.0.shutdown(std::net::Shutdown::Write);
        }
    }
    impl From {
        /// Waits 20 ms at most, then `WouldBlock` or `TimedOut`. 0 = closed.
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            self.0.read(buf)
        }
    }
    impl Errors {
        /// Never waits.
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            self.0.read(buf)
        }
    }

    pub fn start(mut c: Command) -> Result<Started> {
        let (to, stdin) = UnixStream::pair()?;
        let (from, stdout) = UnixStream::pair()?;
        let (errors, stderr) = UnixStream::pair()?;
        from.set_read_timeout(Some(Duration::from_millis(20)))?;
        to.set_nonblocking(true)?;
        errors.set_nonblocking(true)?;
        let end = |s: UnixStream| Stdio::from(OwnedFd::from(s));
        let child = c.stdin(end(stdin)).stdout(end(stdout)).stderr(end(stderr)).process_group(0).spawn()?;
        // our copies of the program's ends must close, or the end of its output is never seen
        drop(c);
        let group = Group(child.id() as i32);
        Ok(Started { child, group, to: To(to), from: From(from), errors: Errors(errors) })
    }

    /// For a program that is only waited for.
    pub fn start_quietly(mut c: Command) -> Result<(Child, Group)> {
        // piped, not null: some sign-ins take a closed stdin for "cancel"
        let c = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        let child = c.spawn()?;
        let group = Group(child.id() as i32);
        Ok((child, group))
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::io::{ErrorKind, Read, Result, Write};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// No black window for the program.
    pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

    /// A job object: everything the program starts belongs to it, and ends when it does.
    #[derive(Debug)]
    pub struct Group(HANDLE);
    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Group {}

    impl Group {
        /// `all`: what the program starts belongs to the group too.
        fn of(child: &Child, all: bool) -> Result<Group> {
            // SAFETY: null attributes and name are allowed; the sizes match the structure; the handles are live.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Group(job);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | if all { 0 } else { JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK };
                let size = size_of_val(&info) as u32;
                let set =
                    SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const info).cast(), size);
                if set == 0 || AssignProcessToJobObject(job.0, child.as_raw_handle()) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }
        pub fn kill(&self) {
            // SAFETY: the handle lives as long as self.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Group {
        fn drop(&mut self) {
            // SAFETY: closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub struct To(Sender<Vec<u8>>);
    pub struct From(Receiver<Vec<u8>>, Vec<u8>);
    pub struct Errors(Receiver<Vec<u8>>);

    impl To {
        pub fn write(&mut self, bytes: &[u8]) -> Result<usize> {
            self.0.send(bytes.to_vec()).map(|()| bytes.len()).map_err(|_| ErrorKind::BrokenPipe.into())
        }
        /// Dropping the sender ends the thread, which closes the pipe.
        pub fn close(self) {}
    }
    impl From {
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            if self.1.is_empty() {
                match self.0.recv_timeout(Duration::from_millis(20)) {
                    Ok(b) => self.1 = b,
                    Err(RecvTimeoutError::Timeout) => return Err(ErrorKind::TimedOut.into()),
                    Err(RecvTimeoutError::Disconnected) => return Ok(0),
                }
            }
            let n = self.1.len().min(buf.len());
            buf[..n].copy_from_slice(&self.1[..n]);
            self.1.drain(..n);
            Ok(n)
        }
    }
    impl Errors {
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            let Ok(b) = self.0.try_recv() else { return Err(ErrorKind::WouldBlock.into()) };
            // pieces are never larger than the 4 KB they are read with
            let n = b.len().min(buf.len());
            buf[..n].copy_from_slice(&b[..n]);
            Ok(n)
        }
    }

    fn pump(mut from: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = from.read(&mut buf)
                && n > 0
                && tx.send(buf[..n].to_vec()).is_ok()
            {}
        });
        rx
    }

    pub fn start(mut c: Command) -> Result<Started> {
        let c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW);
        let mut child = c.spawn()?;
        let group = Group::of(&child, true).inspect_err(|_| {
            let _ = child.kill();
        })?;
        let gone = || std::io::Error::from(ErrorKind::BrokenPipe);
        let mut stdin = child.stdin.take().ok_or_else(gone)?;
        let from = pump(child.stdout.take().ok_or_else(gone)?);
        let errors = pump(child.stderr.take().ok_or_else(gone)?);
        let (to, rx) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for b in rx {
                if stdin.write_all(&b).is_err() {
                    return;
                }
            }
        });
        Ok(Started { child, group, to: To(to), from: From(from, Vec::new()), errors: Errors(errors) })
    }

    pub fn start_quietly(mut c: Command) -> Result<(Child, Group)> {
        let c = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW);
        let mut child = c.spawn()?;
        // not what it starts: that is the writer's browser, which must stay open when the sign-in is done
        let group = Group::of(&child, false).inspect_err(|_| {
            let _ = child.kill();
        })?;
        Ok((child, group))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn all(from: &mut From) -> Vec<u8> {
        let (mut out, mut buf) = (Vec::new(), [0u8; 512]);
        loop {
            match from.read(&mut buf) {
                Ok(0) => return out,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => {}
            }
        }
    }

    #[test]
    fn text_goes_in_and_comes_out() {
        let mut c = Command::new("findstr");
        c.arg("^");
        let mut s = start(c).unwrap();
        let text = "INT. RUMAH - MALAM\r\n".repeat(3000);
        s.to.write(text.as_bytes()).unwrap();
        s.to.close();
        assert_eq!(all(&mut s.from), text.as_bytes());
        assert!(s.child.wait().unwrap().success());
    }

    #[test]
    fn stopping_takes_what_it_started_with_it() {
        let mut c = Command::new("cmd");
        c.args(["/c", "ping -n 60 127.0.0.1"]);
        let mut s = start(c).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let t = Instant::now();
        s.group.kill();
        // the pipe closes only when ping, which cmd started, is gone too
        all(&mut s.from);
        assert!(t.elapsed() < Duration::from_secs(5));
    }
}
