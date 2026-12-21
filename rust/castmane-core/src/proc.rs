//! Process signal lifecycle for the encoder child, ported from
//! `FfmpegX11Recorder` (`src/castmane/recorder.py`).
//!
//! Order is load-bearing and unchanged: graceful `SIGINT` first (ffmpeg
//! writes the trailer), then `SIGTERM`, then `SIGKILL`. Pause/resume is
//! `SIGSTOP`/`SIGCONT`. Liveness is polled via `/proc/<pid>/stat`
//! (state `Z` counts as gone) instead of `waitpid`: the Python parent
//! still owns the child and reaps it with `Popen.wait()`, so this
//! module must never reap it behind Python's back.

use std::io;
use std::time::{Duration, Instant};

use nix::sys::signal::{kill, Signal};
use nix::unistd::Pid;

fn send(pid: i32, sig: Signal) -> io::Result<()> {
    kill(Pid::from_raw(pid), sig).map_err(io::Error::from)
}

/// Freeze the encoder process (SIGSTOP).
pub fn pause_process(pid: i32) -> io::Result<()> {
    send(pid, Signal::SIGSTOP)
}

/// Resume a frozen encoder process (SIGCONT).
pub fn resume_process(pid: i32) -> io::Result<()> {
    send(pid, Signal::SIGCONT)
}

fn process_gone(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => {
            // Field 3 (state) follows the parenthesised comm, which may
            // itself contain spaces/parens — take the last ')'.
            match stat.rfind(')') {
                Some(idx) => stat[idx + 2..].starts_with('Z'),
                None => true,
            }
        }
        Err(_) => true,
    }
}

fn wait_gone(pid: i32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if process_gone(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return process_gone(pid);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Graceful stop with escalation: SIGINT (wait up to 5s, ffmpeg writes
/// its trailer) → SIGTERM (3s) → SIGKILL. Returns once the process is
/// gone (or SIGKILL was delivered and a final grace window elapsed).
pub fn stop_process(pid: i32) -> io::Result<()> {
    send(pid, Signal::SIGINT)?;
    if wait_gone(pid, Duration::from_secs(5)) {
        return Ok(());
    }
    send(pid, Signal::SIGTERM)?;
    if wait_gone(pid, Duration::from_secs(3)) {
        return Ok(());
    }
    send(pid, Signal::SIGKILL)?;
    let _ = wait_gone(pid, Duration::from_secs(2));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn spawn_sleep() -> Child {
        Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("sleep binary available")
    }

    fn state(pid: i32) -> String {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let idx = stat.rfind(')').unwrap();
        stat[idx + 2..].chars().next().unwrap().to_string()
    }

    #[test]
    fn pause_and_resume_cycle() {
        let mut child = spawn_sleep();
        let pid = child.id() as i32;
        pause_process(pid).unwrap();
        // SIGSTOP delivery is async; poll briefly for the T state.
        let deadline = Instant::now() + Duration::from_secs(2);
        while state(pid) != "T" && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(state(pid), "T");
        resume_process(pid).unwrap();
        stop_process(pid).unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn stop_process_terminates() {
        let mut child = spawn_sleep();
        let pid = child.id() as i32;
        let started = Instant::now();
        stop_process(pid).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        let status = child.wait().unwrap();
        assert!(!status.success());
    }
}
