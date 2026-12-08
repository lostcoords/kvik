//! A terminal that a program leaves raw: `kvik run` on a pseudo-terminal gives it back as it found it at each end of the
//! program, as Node does, also when a `SIGTERM` ends it, or when a child changed it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::{Command, ExitStatus};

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
        .args(["run", "main.js"])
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
