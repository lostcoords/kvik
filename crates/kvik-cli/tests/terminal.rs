//! A terminal that a program leaves raw: `kvik <file>` on a pseudo-terminal gives it back as it found it at each end of the
//! program, as Node does, also when a `SIGTERM` ends it, or when a child changed it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

/// A new pseudo-terminal: its master, and its terminal, in the normal mode.
#[expect(
    unsafe_code,
    reason = "posix_openpt(3) and its companions take and give only descriptors and a path"
)]
fn pseudo_terminal() -> (OwnedFd, File) {
    unsafe {
        let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(master >= 0, "posix_openpt failed");
        assert_eq!(libc::grantpt(master), 0);
        assert_eq!(libc::unlockpt(master), 0);
        let name = std::ffi::CStr::from_ptr(libc::ptsname(master))
            .to_str()
            .unwrap()
            .to_owned();
        let terminal = std::fs::OpenOptions::new().read(true).write(true).open(name).unwrap();
        (OwnedFd::from_raw_fd(master), terminal)
    }
}

/// Whether `terminal` echoes and reads by lines, as the normal mode does.
#[expect(unsafe_code, reason = "tcgetattr(3) fills only the local structure")]
fn is_normal(terminal: &File) -> bool {
    let mut settings = unsafe { std::mem::zeroed::<libc::termios>() };
    assert_eq!(unsafe { libc::tcgetattr(terminal.as_raw_fd(), &raw mut settings) }, 0);
    settings.c_lflag & (libc::ICANON | libc::ECHO) == (libc::ICANON | libc::ECHO)
}

/// Run `source` with the terminal of a new pseudo-terminal as its stdin, stdout, and stderr; give how it ended and
/// whether the terminal is in the normal mode after it.
fn run_on_terminal(name: &str, source: &str) -> (ExitStatus, bool) {
    let folder = kvik_core::testing::folder(&format!("kvik-cli-terminal-{name}"));
    std::fs::write(folder.join("main.js"), source).unwrap();
    let (_master, terminal) = pseudo_terminal();
    assert!(is_normal(&terminal), "a new pseudo-terminal is in the normal mode");
    let status = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .arg("main.js")
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(terminal.try_clone().unwrap())
        .stdout(terminal.try_clone().unwrap())
        .stderr(terminal.try_clone().unwrap())
        .status()
        .unwrap();
    (status, is_normal(&terminal))
}

#[test]
fn each_end_of_a_program_gives_back_a_terminal_that_it_left_raw() {
    let raw = "process.stdin.setRawMode(true);";
    for (name, end, code) in [
        ("end", "", Some(0)),
        ("exit", "process.exit(3);", Some(3)),
        ("throw", "throw new Error('raw');", Some(1)),
    ] {
        let (status, normal) = run_on_terminal(name, &format!("{raw} {end}"));
        assert_eq!(status.code(), code, "{name}");
        assert!(normal, "the terminal is raw after the {name} of the program");
    }
}

#[test]
fn a_sigterm_gives_back_the_terminal_and_still_ends_the_program() {
    let (status, normal) = run_on_terminal(
        "sigterm",
        "process.stdin.setRawMode(true); process.kill(process.pid, 'SIGTERM'); setTimeout(() => {}, 5000);",
    );
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGTERM)
    );
    assert!(normal, "the terminal is raw after a SIGTERM");
}

#[test]
fn a_terminal_that_a_child_left_raw_comes_back_at_the_end() {
    let (status, normal) = run_on_terminal(
        "child",
        "import { spawnSync } from 'node:child_process'; spawnSync('stty', ['raw', '-echo'], { stdio: 'inherit' });",
    );
    assert_eq!(status.code(), Some(0));
    assert!(
        normal,
        "the terminal is raw after the end of a program whose child made it raw"
    );
}

/// The pseudo-terminal is the controlling terminal of a job-control shell, and kvik runs as its background job. The
/// thread drains the terminal, since the shell on macOS does not exit before its output is read.
#[test]
fn a_background_job_ends_without_waiting_to_be_brought_to_the_foreground() {
    let folder = kvik_core::testing::folder("kvik-cli-terminal-background");
    std::fs::write(folder.join("main.js"), "console.log('done');").unwrap();
    let (master, terminal) = pseudo_terminal();
    let mut output = File::from(master);
    std::thread::spawn(move || std::io::copy(&mut output, &mut std::io::sink()));
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", r#"set -m; "$0" main.js & wait $!"#, env!("CARGO_BIN_EXE_kvik")])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(terminal.try_clone().unwrap())
        .stdout(terminal.try_clone().unwrap())
        .stderr(terminal);
    #[cfg_attr(
        target_os = "linux",
        expect(clippy::useless_conversion, reason = "TIOCSCTTY has the type of ioctl(2) on Linux")
    )]
    let take_terminal: libc::c_ulong = libc::TIOCSCTTY.into();
    #[expect(unsafe_code, reason = "setsid(2) and ioctl(2) run between the fork and the exec")]
    // SAFETY: the closure makes only async-signal-safe system calls.
    unsafe {
        command.pre_exec(move || {
            if libc::setsid() == -1 || libc::ioctl(0, take_terminal, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut shell = command.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = shell.try_wait().unwrap() {
            break status.code();
        }
        if Instant::now() > deadline {
            _ = shell.kill();
            _ = shell.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status, Some(0), "kvik stopped on SIGTTOU at its exit");
}

/// Run `source` with a new pseudo-terminal as stdin and stderr and a pipe as stdout. After its first line, make the
/// terminal raw as a pager does, and send it a byte. Give whether the terminal is normal after the end.
#[expect(
    unsafe_code,
    reason = "cfmakeraw(3) and tcsetattr(3) change only the local structure and the terminal"
)]
fn run_before_a_pager(name: &str, source: &str) -> bool {
    use std::io::{BufRead, Write};

    let folder = kvik_core::testing::folder(&format!("kvik-cli-terminal-{name}"));
    std::fs::write(folder.join("main.js"), source).unwrap();
    let (master, terminal) = pseudo_terminal();
    let mut program = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .arg("main.js")
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(terminal.try_clone().unwrap())
        .stdout(std::process::Stdio::piped())
        .stderr(terminal.try_clone().unwrap())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(program.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let mut settings = unsafe { std::mem::zeroed::<libc::termios>() };
    unsafe {
        assert_eq!(libc::tcgetattr(terminal.as_raw_fd(), &raw mut settings), 0);
        libc::cfmakeraw(&raw mut settings);
        assert_eq!(
            libc::tcsetattr(terminal.as_raw_fd(), libc::TCSANOW, &raw const settings),
            0
        );
    }
    let mut master = File::from(master);
    master.write_all(b"x").unwrap();
    assert_eq!(program.wait().unwrap().code(), Some(0));
    is_normal(&terminal)
}

#[test]
fn the_end_of_a_program_whose_stdout_is_a_pipe_puts_back_only_the_modes_that_it_set() {
    let wait = "console.log('ready'); process.stdin.once('data', () => process.exit(0));";
    assert!(
        !run_before_a_pager("pager", wait),
        "the end put back the settings of a terminal that the program never changed"
    );
    assert!(
        run_before_a_pager("pager-raw", &format!("process.stdin.setRawMode(true); {wait}")),
        "the end did not put back a terminal that the program made raw"
    );
}
