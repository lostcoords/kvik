//! The start and the signals of child programs. A detached one leads a new session, so a signal reaches its whole
//! process group; any other one stays in the group of kvik, as a child of Node does.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::os::fd::{BorrowedFd, RawFd};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// The time between SIGTERM and SIGKILL when a process group stops.
const GRACE: Duration = Duration::from_secs(2);

/// The wait between two checks for a process that remains in a stopping group.
const GROUP_POLL: Duration = Duration::from_millis(20);

/// The home folder for a child when the inherited `HOME` is missing or empty: the home folder of the user in the
/// system user database. A service or a container can start the process without `HOME`, and many tools need it.
fn recovered_home(inherited: Option<&OsStr>) -> Option<PathBuf> {
    match inherited {
        Some(home) if !home.is_empty() => None,
        _ => std::env::home_dir().filter(|home| home.is_absolute()),
    }
}

/// Make the child of `command` lead a new session with no controlling terminal: a prompt such as the password of
/// `ssh` fails at once. The new session is a new process group too.
#[expect(
    unsafe_code,
    reason = "the hook runs between fork and exec, where only async-signal-safe calls are sound"
)]
fn new_session(command: &mut std::process::Command) {
    // SAFETY: the hook makes one system call, `setsid`, which POSIX lists as async-signal-safe, and it allocates nothing.
    unsafe {
        command.pre_exec(|| match rustix::process::setsid() {
            Ok(_) => Ok(()),
            Err(error) => Err(error.into()),
        });
    }
}

/// What a standard stream of a program is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Io {
    /// A pipe that the runtime writes or reads.
    Pipe,
    /// The null device.
    Ignore,
    /// A copy of this descriptor of kvik, such as 1 for the stdout of kvik.
    Fd(RawFd),
}

impl Io {
    /// The [`Stdio`] of the stream number `index`: the stream of kvik itself for its own number, as `inherit`.
    fn stdio(self, index: RawFd) -> io::Result<Stdio> {
        Ok(match self {
            Self::Pipe => Stdio::piped(),
            Self::Ignore => Stdio::null(),
            Self::Fd(fd) if fd == index => Stdio::inherit(),
            Self::Fd(fd) => {
                // SAFETY: the clone is checked: an fd that kvik has not open fails with `EBADF` here.
                #[expect(
                    unsafe_code,
                    reason = "a descriptor number from the script becomes a borrowed fd to clone"
                )]
                let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
                Stdio::from(borrowed.try_clone_to_owned()?)
            }
        })
    }
}

/// A program that a script starts, with its arguments and without a shell.
pub(crate) struct Program {
    /// The program: a name that the `PATH` finds, or a path.
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
    /// The first item of the arguments that the program sees, when it is not `command`.
    pub(crate) argv0: Option<String>,
    /// The folder of the program. Without it, the program runs in the working folder of the process.
    pub(crate) cwd: Option<String>,
    /// The environment variables beside the environment of the process, or in place of it with `clear_env`.
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) clear_env: bool,
    /// stdin, stdout, and stderr.
    pub(crate) stdio: [Io; 3],
    /// Whether the program leads a new session with no controlling terminal.
    pub(crate) detached: bool,
    /// The user and the group of the program, when they are not those of kvik.
    pub(crate) uid: Option<u32>,
    pub(crate) gid: Option<u32>,
}

/// How a program ended.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProgramStatus {
    /// The exit code, or 128 and the number of the signal that ended the program.
    pub(crate) code: i32,
    /// The name of the signal that ended the program, such as `SIGTERM`.
    pub(crate) signal: Option<&'static str>,
}

/// The status of a spawned program, or the failure of its wait. `None` until the leader exits.
pub(crate) type SpawnedStatus = Option<Result<ProgramStatus, String>>;

/// A spawned program: its process, which leads its group when it is detached, its pipes, its status, and its stop.
#[derive(Debug)]
pub(crate) struct Spawned {
    pub(crate) pid: Pid,
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    pub(crate) stderr: Option<ChildStderr>,
    pub(crate) status: watch::Receiver<SpawnedStatus>,
    /// A cancel before the exit stops the process group: SIGTERM, then SIGKILL after a grace.
    pub(crate) stop: CancellationToken,
}

/// The process id of a child.
fn pid_of(child: &Child) -> io::Result<Pid> {
    child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::Error::other("the child has no process id"))
}

/// Send `signal` to `group`. A group with no process left counts as done.
pub(crate) fn signal_group(group: Pid, signal: Signal) -> io::Result<()> {
    match kill_process_group(group, signal) {
        Ok(()) => Ok(()),
        Err(error) if error == rustix::io::Errno::SRCH => Ok(()),
        Err(error) => Err(error.into()),
    }
}

async fn stop_group(group: Pid, child: &mut Child) -> io::Result<ExitStatus> {
    signal_group(group, Signal::TERM)?;
    let deadline = tokio::time::Instant::now() + GRACE;
    let Ok(status) = tokio::time::timeout_at(deadline, child.wait()).await else {
        signal_group(group, Signal::KILL)?;
        return child.wait().await;
    };
    while group_has_processes(group) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(GROUP_POLL).await;
    }
    kill_rest_of_group(group);
    status
}

/// Kill each process that remains in `group` after the wait reaped its leader. A refused kill is no failure.
pub(crate) fn kill_rest_of_group(group: Pid) {
    // External: macOS can refuse this kill with `EPERM` although no process of the group remains.
    _ = signal_group(group, Signal::KILL);
}

/// Whether `group` still holds a process.
pub(crate) fn group_has_processes(group: Pid) -> bool {
    rustix::process::test_kill_process_group(group) != Err(rustix::io::Errno::SRCH)
}

/// The [`std::process::Command`] of `program`.
fn command_of(program: &Program) -> io::Result<std::process::Command> {
    let [stdin, stdout, stderr] = program.stdio;
    let mut command = std::process::Command::new(&program.command);
    command
        .args(&program.args)
        .stdin(stdin.stdio(0)?)
        .stdout(stdout.stdio(1)?)
        .stderr(stderr.stdio(2)?);
    if let Some(argv0) = &program.argv0 {
        command.arg0(argv0);
    }
    if let Some(cwd) = &program.cwd {
        command.current_dir(cwd);
    }
    if program.clear_env {
        command.env_clear();
    } else if let Some(home) = recovered_home(std::env::var_os("HOME").as_deref()) {
        command.env("HOME", home);
    }
    command.envs(&program.env);
    if let Some(uid) = program.uid {
        command.uid(uid);
    }
    if let Some(gid) = program.gid {
        command.gid(gid);
    }
    if program.detached {
        new_session(&mut command);
    }
    Ok(command)
}

/// Start `program`, and give its pipes. The start blocks this thread until the child calls exec, as the spawn of
/// Node and Deno does. A task waits for the exit of the child.
pub(crate) fn spawn_program(program: &Program) -> io::Result<Spawned> {
    let mut command = Command::from(command_of(program)?);
    let mut child = command.spawn()?;
    // External: the command keeps copies of the pipe write ends, so a read sees the end only after this drop.
    drop(command);
    let pid = pid_of(&child)?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (sender, status) = watch::channel(None);
    let stop = CancellationToken::new();
    let stopped = stop.clone();
    tokio::task::spawn_local(async move {
        let status = tokio::select! {
            status = child.wait() => status,
            () = stopped.cancelled() => stop_group(pid, &mut child).await,
        };
        _ = sender.send(Some(status.map(status_of).map_err(|error| error.to_string())));
    });
    Ok(Spawned {
        pid,
        stdin,
        stdout,
        stderr,
        status,
        stop,
    })
}

/// What `spawnSync` of Node gives: the process id, the status, the output of each pipe, and the error of the run,
/// `ETIMEDOUT` after the timeout or `ENOBUFS` past `max_buffer` bytes of output, when the program got the kill signal
/// for it, or the failed write of the input. As in Node, an output keeps the bytes that it read past the limit.
pub(crate) struct Finished {
    pub(crate) pid: i32,
    pub(crate) status: ProgramStatus,
    pub(crate) stdout: Option<Vec<u8>>,
    pub(crate) stderr: Option<Vec<u8>>,
    pub(crate) error: Option<io::Error>,
}

/// The limits of [`run_program`]: the bytes for stdin, the time, the signal that ends a program past a limit, and the
/// most bytes of the outputs together, with 0 for no limit, as in Node.
pub(crate) struct Limits {
    pub(crate) input: Option<Vec<u8>>,
    pub(crate) timeout: Option<Duration>,
    pub(crate) kill_signal: Signal,
    pub(crate) max_buffer: usize,
}

/// What the threads of [`run_program`] tell it, and the end of its time.
enum Event {
    /// Bytes of stdout (0) or stderr (1).
    Output(usize, Vec<u8>),
    /// The end of one output.
    End,
    /// The failed write of the input.
    Input(io::Error),
    Exit(io::Result<ExitStatus>),
    Timeout,
}

/// Read `pipe` to its end on a new thread, as output `index`.
fn read_on_thread(pipe: impl io::Read + Send + 'static, index: usize, sender: mpsc::Sender<Event>) {
    let mut pipe = pipe;
    std::thread::spawn(move || {
        let mut chunk = vec![0; 64 * 1024];
        while let Ok(count @ 1..) = pipe.read(&mut chunk) {
            if sender.send(Event::Output(index, chunk[..count].to_vec())).is_err() {
                return;
            }
        }
        _ = sender.send(Event::End);
    });
}

/// Run `program` to its end on this thread, as `spawnSync` of Node: threads write the input, read each pipe, and wait
/// for the exit. A program past a limit gets the kill signal, and the run ends at its exit, as Node closes the pipes
/// then: a grandchild that holds a pipe does not keep it.
pub(crate) fn run_program(program: &Program, limits: Limits) -> io::Result<Finished> {
    let mut child = command_of(program)?.spawn()?;
    let pid = Pid::from_child(&child);
    let (sender, events) = mpsc::channel();
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), limits.input) {
        let sender = sender.clone();
        std::thread::spawn(move || {
            if let Err(error) = io::Write::write_all(&mut stdin, &input) {
                _ = sender.send(Event::Input(error));
            }
        });
    }
    let mut outputs = [
        child.stdout.is_some().then(Vec::new),
        child.stderr.is_some().then(Vec::new),
    ];
    let mut open = 0;
    if let Some(pipe) = child.stdout.take() {
        open += 1;
        read_on_thread(pipe, 0, sender.clone());
    }
    if let Some(pipe) = child.stderr.take() {
        open += 1;
        read_on_thread(pipe, 1, sender.clone());
    }
    std::thread::spawn(move || _ = sender.send(Event::Exit(child.wait())));
    let deadline = limits.timeout.map(|timeout| std::time::Instant::now() + timeout);
    let (mut status, mut error, mut killed, mut total) = (None, None, false, 0);
    while status.is_none() || (open > 0 && !killed) {
        let event = match deadline.filter(|_| !killed) {
            Some(deadline) => {
                match events.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                    Ok(event) => event,
                    Err(mpsc::RecvTimeoutError::Timeout) => Event::Timeout,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            None => match events.recv() {
                Ok(event) => event,
                Err(mpsc::RecvError) => break,
            },
        };
        let limit = match event {
            Event::Output(index, bytes) => {
                total += bytes.len();
                outputs[index].get_or_insert_default().extend_from_slice(&bytes);
                (limits.max_buffer > 0 && total > limits.max_buffer)
                    .then(|| io::Error::from_raw_os_error(libc::ENOBUFS))
            }
            Event::End => {
                open -= 1;
                None
            }
            Event::Timeout => Some(io::Error::from_raw_os_error(libc::ETIMEDOUT)),
            Event::Input(failure) => {
                error.get_or_insert(failure);
                None
            }
            Event::Exit(exit) => {
                status = Some(exit?);
                None
            }
        };
        if let Some(limit) = limit.filter(|_| !killed) {
            killed = true;
            error = Some(limit);
            if status.is_none() {
                _ = rustix::process::kill_process(pid, limits.kill_signal);
            }
        }
    }
    let status = status.ok_or_else(|| io::Error::other("the wait of the program ended"))?;
    let [stdout, stderr] = outputs;
    Ok(Finished {
        pid: pid.as_raw_nonzero().get(),
        status: status_of(status),
        stdout,
        stderr,
        error,
    })
}

fn status_of(status: ExitStatus) -> ProgramStatus {
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    ProgramStatus {
        code: status.code().unwrap_or_else(|| 128 + signal.unwrap_or_default()),
        signal: signal.and_then(signal_name),
    }
}

/// The signals that a program can get, with the names of Deno.
const SIGNALS: [(Signal, &str); 29] = [
    (Signal::HUP, "SIGHUP"),
    (Signal::INT, "SIGINT"),
    (Signal::QUIT, "SIGQUIT"),
    (Signal::ILL, "SIGILL"),
    (Signal::TRAP, "SIGTRAP"),
    (Signal::ABORT, "SIGABRT"),
    (Signal::BUS, "SIGBUS"),
    (Signal::FPE, "SIGFPE"),
    (Signal::KILL, "SIGKILL"),
    (Signal::USR1, "SIGUSR1"),
    (Signal::SEGV, "SIGSEGV"),
    (Signal::USR2, "SIGUSR2"),
    (Signal::PIPE, "SIGPIPE"),
    (Signal::ALARM, "SIGALRM"),
    (Signal::TERM, "SIGTERM"),
    (Signal::CHILD, "SIGCHLD"),
    (Signal::CONT, "SIGCONT"),
    (Signal::STOP, "SIGSTOP"),
    (Signal::TSTP, "SIGTSTP"),
    (Signal::TTIN, "SIGTTIN"),
    (Signal::TTOU, "SIGTTOU"),
    (Signal::URG, "SIGURG"),
    (Signal::XCPU, "SIGXCPU"),
    (Signal::XFSZ, "SIGXFSZ"),
    (Signal::VTALARM, "SIGVTALRM"),
    (Signal::PROF, "SIGPROF"),
    (Signal::WINCH, "SIGWINCH"),
    (Signal::IO, "SIGIO"),
    (Signal::SYS, "SIGSYS"),
];

fn signal_name(number: i32) -> Option<&'static str> {
    SIGNALS
        .iter()
        .find(|(signal, _)| signal.as_raw() == number)
        .map(|(_, name)| *name)
}

/// The signal with the Deno name `name`, such as `SIGTERM`.
pub(crate) fn signal_of(name: &str) -> Option<Signal> {
    SIGNALS
        .iter()
        .find(|(_, known)| *known == name)
        .map(|(signal, _)| *signal)
}
