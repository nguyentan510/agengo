use anyhow::{anyhow, bail, Context, Result};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

pub static INTERRUPTED: AtomicBool = AtomicBool::new(false);
pub static CANCEL_ASSIGNMENTS: AtomicBool = AtomicBool::new(false);

/// How many times a rate limit has lowered the number of parallel attempts
/// in this process.
static RATE_LIMIT_STEPS: AtomicUsize = AtomicUsize::new(0);
static LAST_RATE_LIMIT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// Rate limits seen within this time of the last one count as the same event,
/// so a burst from several parallel attempts lowers the number only once.
const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

/// Record that an agent was refused for sending too much. Returns true when
/// this lowered the number of parallel attempts (see `parallel_jobs`).
pub fn note_rate_limit() -> bool {
    let mut last = LAST_RATE_LIMIT.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|at| at.elapsed() < RATE_LIMIT_WINDOW) {
        return false;
    }
    *last = Some(Instant::now());
    RATE_LIMIT_STEPS.fetch_add(1, Ordering::Relaxed);
    true
}

/// The number of attempts to run at once: `jobs`, halved (never below 1) for
/// each rate limit seen by this process.
pub fn parallel_jobs(jobs: usize) -> usize {
    let steps = RATE_LIMIT_STEPS.load(Ordering::Relaxed).min(16);
    (jobs >> steps).max(1)
}

const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;

/// How long a finished command's background processes may keep its output
/// pipes open before agengo stops them. Waiting twice as long gives up on
/// the pipes entirely, for processes that left the process group.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// A `git` command for agengo's own Git operations. Hooks and fsmonitor are
/// disabled: worktrees share hooks and configuration with the repository, so
/// an agent could otherwise make agengo run code outside its worktree.
pub fn git_command() -> Command {
    let mut command = Command::new("git");
    command.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
    ]);
    // Worktrees live below the user's cache directory, so checkouts with deep
    // trees (node_modules) pass the 260-character Windows path limit.
    #[cfg(windows)]
    command.args(["-c", "core.longpaths=true"]);
    command
}

pub fn run(command: &mut Command, input: Option<&[u8]>, timeout: Option<u64>) -> Result<Output> {
    run_with_limit(command, input, timeout, OUTPUT_LIMIT)
}

/// Which output pipe a chunk came from.
#[derive(Clone, Copy)]
enum Pipe {
    Stdout,
    Stderr,
}

impl Pipe {
    fn name(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

/// What the pipe threads report to the coordinating loop.
enum Event {
    Data(Pipe, Vec<u8>),
    /// The pipe reached end of file, or failed.
    Closed(Pipe, Option<io::Error>),
    /// Writing the input failed for a reason other than the child closing it.
    InputFailed(io::Error),
}

/// Copy a pipe to the channel until end of file. Threads (rather than
/// polling) work the same way on every platform: Windows anonymous pipes
/// cannot be polled or made non-blocking.
fn pump(pipe: Pipe, mut reader: impl Read + Send + 'static, events: Sender<Event>) {
    thread::spawn(move || {
        let mut chunk = vec![0; 16 * 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => {
                    let _ = events.send(Event::Closed(pipe, None));
                    return;
                }
                Ok(count) => {
                    if events
                        .send(Event::Data(pipe, chunk[..count].to_vec()))
                        .is_err()
                    {
                        return;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    let _ = events.send(Event::Closed(pipe, Some(error)));
                    return;
                }
            }
        }
    });
}

fn feed(mut writer: impl Write + Send + 'static, input: Vec<u8>, events: Sender<Event>) {
    thread::spawn(move || {
        if let Err(error) = writer.write_all(&input) {
            if error.kind() != io::ErrorKind::BrokenPipe {
                let _ = events.send(Event::InputFailed(error));
            }
        }
    });
}

/// What a command has written so far, and how many pipes are still open.
struct Collected {
    out: Vec<u8>,
    err: Vec<u8>,
    open: usize,
    limit: usize,
}

impl Collected {
    /// Take in one event from the pipe threads.
    fn accept(&mut self, event: Event, program: &OsStr) -> Result<()> {
        match event {
            Event::Data(pipe, bytes) => {
                let output = match pipe {
                    Pipe::Stdout => &mut self.out,
                    Pipe::Stderr => &mut self.err,
                };
                if bytes.len() > self.limit - output.len() {
                    return Err(anyhow!("output exceeded the {}-byte limit", self.limit))
                        .with_context(|| format!("{program:?} {}", pipe.name()));
                }
                output.extend_from_slice(&bytes);
            }
            Event::Closed(pipe, error) => {
                self.open -= 1;
                if let Some(error) = error {
                    return Err(error).with_context(|| format!("{program:?} {}", pipe.name()));
                }
            }
            Event::InputFailed(error) => {
                return Err(error).with_context(|| format!("{program:?} stdin"));
            }
        }
        Ok(())
    }
}

/// Where the commands of the run in progress are listed, one file each, for
/// as long as they run. A coordinator that is killed outright cannot stop its
/// agents, so the next one reads this folder and does.
static TRACKED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// List the commands this process starts in `directory` from now on.
pub fn track_children(directory: PathBuf) {
    *TRACKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(directory);
}

/// The listing of one running command; dropped when it ends.
struct Tracked(Option<PathBuf>);

impl Tracked {
    fn new(child: &Child) -> Self {
        let directory = TRACKED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let entry = directory.and_then(|directory| {
            let pid = child.id();
            let started = start_time(pid)?;
            fs::create_dir_all(&directory).ok()?;
            let path = directory.join(pid.to_string());
            fs::write(&path, format!("{pid} {started}")).ok()?;
            Some(path)
        });
        Self(entry)
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// When process `pid` started, as text that is the same for as long as it
/// lives and differs for a later process with the same id.
#[cfg(unix)]
fn start_time(pid: u32) -> Option<String> {
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        // The name is in parentheses and may hold spaces; field 22 is the
        // start time, the 20th field after the closing parenthesis.
        return stat
            .rsplit_once(')')?
            .1
            .split_whitespace()
            .nth(19)
            .map(str::to_owned);
    }
    let output = Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

#[cfg(not(unix))]
fn start_time(_pid: u32) -> Option<String> {
    None
}

/// Stop the commands that a coordinator which died left running, as listed in
/// `directory`, and forget the listing. Returns how many were stopped. A
/// process is stopped only if it is the one that was listed (same start time),
/// or if its group is still alive after its leader has gone.
#[cfg(unix)]
pub fn stop_orphans(directory: &Path) -> usize {
    let Ok(entries) = fs::read_dir(directory) else {
        return 0;
    };
    let mut stopped = 0;
    for entry in entries.flatten() {
        let text = fs::read_to_string(entry.path()).unwrap_or_default();
        let _ = fs::remove_file(entry.path());
        let mut parts = text.trim().splitn(2, ' ');
        let (Some(pid), Some(started)) = (
            parts.next().and_then(|pid| pid.parse::<i32>().ok()),
            parts.next(),
        ) else {
            continue;
        };
        let ours = match start_time(pid as u32) {
            Some(now) => now == started,
            // The leader is gone; its group may still have members.
            None => (unsafe { libc::kill(-pid, 0) }) == 0,
        };
        if ours && (unsafe { libc::kill(-pid, libc::SIGKILL) }) == 0 {
            stopped += 1;
        }
    }
    stopped
}

#[cfg(not(unix))]
pub fn stop_orphans(directory: &Path) -> usize {
    let _ = fs::remove_dir_all(directory);
    0
}

/// How long a command that must stop gets after SIGTERM before SIGKILL.
#[cfg(unix)]
const TERM_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// A command ran past its time limit. A typed error so callers can tell "ran
/// out of time" from "failed" without reading the message.
#[derive(Debug)]
pub struct TimedOut(String);
impl std::fmt::Display for TimedOut {
    fn fmt(&self, display: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        display.write_str(&self.0)
    }
}
impl std::error::Error for TimedOut {}

/// Fail when the run was interrupted or cancelled, or the command ran out of time.
fn check_still_wanted(program: &OsStr, start: Instant, timeout: Option<u64>) -> Result<()> {
    if INTERRUPTED.load(Ordering::Relaxed) {
        bail!("run interrupted");
    }
    if CANCEL_ASSIGNMENTS.load(Ordering::Relaxed) {
        bail!("assignment cancelled");
    }
    if timeout.is_some_and(|seconds| start.elapsed().as_secs() >= seconds) {
        return Err(TimedOut(format!("{program:?} exceeded the timeout")).into());
    }
    Ok(())
}

pub fn run_with_limit(
    command: &mut Command,
    input: Option<&[u8]>,
    timeout: Option<u64>,
    limit: usize,
) -> Result<Output> {
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    group::prepare(command);
    let program = command.get_program().to_owned();
    let mut child = command
        .spawn()
        .with_context(|| format!("cannot launch {program:?}"))?;
    let group = match group::attach(&child) {
        Ok(group) => group,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error).with_context(|| format!("cannot start {program:?}"));
        }
    };

    let _tracked = Tracked::new(&child);
    let (events, received) = mpsc::channel();
    if let Some(stdin) = child.stdin.take() {
        // An empty input closes stdin at once, as before.
        if let Some(input) = input.filter(|input| !input.is_empty()) {
            feed(stdin, input.to_vec(), events.clone());
        }
    }
    let mut collected = Collected {
        out: Vec::new(),
        err: Vec::new(),
        open: 0,
        limit,
    };
    if let Some(stdout) = child.stdout.take() {
        pump(Pipe::Stdout, stdout, events.clone());
        collected.open += 1;
    }
    if let Some(stderr) = child.stderr.take() {
        pump(Pipe::Stderr, stderr, events.clone());
        collected.open += 1;
    }
    drop(events);

    let result = wait_for_exit(
        &mut child,
        &group,
        &received,
        &mut collected,
        &program,
        timeout,
    );
    if result.is_err() {
        group.kill(&mut child);
        let _ = child.wait();
    }
    result
}

/// Collect output until the command has exited and its pipes are closed (or
/// left open by background processes).
fn wait_for_exit(
    child: &mut Child,
    group: &group::Group,
    received: &Receiver<Event>,
    collected: &mut Collected,
    program: &OsStr,
    timeout: Option<u64>,
) -> Result<Output> {
    let start = Instant::now();
    let mut status = None;
    let mut exited = None;
    let mut stopped = false;
    loop {
        check_still_wanted(program, start, timeout)?;
        if status.is_none() {
            status = child.try_wait()?;
            if status.is_some() {
                exited = Some(Instant::now());
            }
        }
        if let Some(status) = status {
            // Background processes started by the command can inherit
            // its pipes and hold them open long after it exits.
            let lingering = exited.map_or(Duration::ZERO, |time| time.elapsed());
            if collected.open == 0 || lingering >= EXIT_GRACE * 2 {
                return Ok(Output {
                    status,
                    stdout: std::mem::take(&mut collected.out),
                    stderr: std::mem::take(&mut collected.err),
                });
            }
            if lingering >= EXIT_GRACE && !stopped {
                group.kill(child);
                stopped = true;
            }
        }
        match received.recv_timeout(Duration::from_millis(10)) {
            Ok(event) => collected.accept(event, program)?,
            Err(RecvTimeoutError::Timeout) => {}
            // Every pipe is closed; only the exit status is outstanding.
            Err(RecvTimeoutError::Disconnected) => thread::sleep(Duration::from_millis(2)),
        }
    }
}

/// Stopping a command together with every process it started.
#[cfg(unix)]
mod group {
    use std::{
        io,
        os::unix::process::CommandExt,
        process::{Child, Command},
    };

    /// The child leads a new process group, so the terminal's Ctrl+C does not
    /// reach it and agengo can stop the whole group.
    pub fn prepare(command: &mut Command) {
        command.process_group(0);
    }

    pub struct Group(i32);

    pub fn attach(child: &Child) -> io::Result<Group> {
        Ok(Group(child.id() as i32))
    }

    impl Group {
        pub fn kill(&self, child: &mut Child) {
            // The child was spawned with process_group(0), so its pid is the
            // group id. Ask first so an agent can save what it was doing;
            // after a short grace (or as soon as the leader is gone) kill
            // whatever is left of the group.
            unsafe {
                libc::kill(-self.0, libc::SIGTERM);
            }
            let deadline = std::time::Instant::now() + super::TERM_GRACE;
            while std::time::Instant::now() < deadline {
                if !matches!(child.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}

/// Stopping a command together with every process it started: the child
/// starts suspended, joins a Job Object, and only then runs, so none of its
/// descendants can start outside the job.
#[cfg(windows)]
mod group {
    use std::{
        io,
        os::windows::{io::AsRawHandle, process::CommandExt},
        process::{Child, Command},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD,
                THREADENTRY32,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Threading::{
                OpenThread, ResumeThread, CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED,
                THREAD_SUSPEND_RESUME,
            },
        },
    };

    /// `CREATE_NEW_PROCESS_GROUP` keeps the console's Ctrl+C from reaching
    /// the child, as a new process group does on Unix.
    pub fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP);
    }

    pub struct Group {
        /// `None` when the job could not be created; agengo then stops only
        /// the child itself.
        job: Option<HANDLE>,
    }

    // The job handle is only used through thread-safe Win32 calls.
    unsafe impl Send for Group {}

    pub fn attach(child: &Child) -> io::Result<Group> {
        let process = child.as_raw_handle() as HANDLE;
        // Owned by the returned Group, which closes it.
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        // When the last handle to the job closes, Windows ends every process in
        // it. That includes the case where agengo itself is killed, so a
        // command cannot outlive its coordinator.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let job = if job.is_null() {
            None
        } else if unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
            || unsafe { AssignProcessToJobObject(job, process) } == 0
        {
            unsafe { CloseHandle(job) };
            None
        } else {
            Some(job)
        };
        resume(child.id())?;
        Ok(Group { job })
    }

    /// Resume the threads of a process created with `CREATE_SUSPENDED`.
    fn resume(pid: u32) -> io::Result<()> {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut resumed = 0;
        let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if !thread.is_null() {
                    if unsafe { ResumeThread(thread) } != u32::MAX {
                        resumed += 1;
                    }
                    unsafe { CloseHandle(thread) };
                }
            }
            more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
        }
        unsafe { CloseHandle(snapshot) };
        if resumed == 0 {
            return Err(io::Error::other("cannot resume the new process"));
        }
        Ok(())
    }

    impl Group {
        pub fn kill(&self, child: &mut Child) {
            match self.job {
                Some(job) => unsafe {
                    TerminateJobObject(job, 1);
                },
                None => {
                    let _ = child.kill();
                }
            }
        }
    }

    impl Drop for Group {
        fn drop(&mut self) {
            if let Some(job) = self.job {
                // Closing the last handle ends the processes still in the job
                // (kill on close), as stopping the group does on Unix.
                unsafe { CloseHandle(job) };
            }
        }
    }
}

/// Find an executable the way a shell would: a name with a directory part is
/// taken relative to `base`, a bare name is looked up on `PATH`. On Windows
/// the extensions in `PATHEXT` are tried too, because `Command` itself only
/// adds `.exe` and would not find `claude.cmd` or `npm.cmd`.
pub fn resolve(program: &OsStr, base: &Path) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 || path.is_absolute() {
        return candidates(&base.join(path)).find(|candidate| executable(candidate));
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .flat_map(|directory| candidates(&base.join(directory).join(path)).collect::<Vec<_>>())
        .find(|candidate| executable(candidate))
}

#[cfg(unix)]
fn candidates(path: &Path) -> impl Iterator<Item = PathBuf> {
    std::iter::once(path.to_owned())
}

#[cfg(windows)]
fn candidates(path: &Path) -> impl Iterator<Item = PathBuf> {
    let extensions = std::env::var("PATHEXT")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
    let known = path.extension().is_some_and(|extension| {
        extensions.split(';').any(|known| {
            known
                .trim_start_matches('.')
                .eq_ignore_ascii_case(&extension.to_string_lossy())
        })
    });
    let mut found = Vec::new();
    if known {
        found.push(path.to_owned());
    } else {
        for extension in extensions.split(';').filter(|value| !value.is_empty()) {
            let mut name = path.as_os_str().to_owned();
            name.push(extension.to_ascii_lowercase());
            found.push(PathBuf::from(name));
        }
    }
    found.into_iter()
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn executable(path: &Path) -> bool {
    path.is_file()
}

pub fn checked(output: Output, label: &str) -> Result<String> {
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        let detail = if error.trim().is_empty() {
            String::from_utf8_lossy(&output.stdout)
        } else {
            error
        };
        bail!("{label}: {}", detail.trim());
    }
    String::from_utf8(output.stdout).with_context(|| format!("{label}: invalid UTF-8 output"))
}

/// Serialises Git's worktree writes within this process (see `Repo::worktree`).
static WORKTREE_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone)]
pub struct Repo {
    pub root: PathBuf,
    pub data: PathBuf,
    /// Directory holding this repository's agent worktrees. It lives outside
    /// `.git` because coding agents refuse to write below `.git/`.
    pub worktrees: PathBuf,
}

/// Environment variable that overrides the base directory for worktrees.
/// Directories that hold only tool output: Python bytecode, tool caches and
/// installed npm packages.
const ARTIFACT_DIRS: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "node_modules",
];
/// File names and suffixes of tool output (`*.py[cod]`, Finder and Explorer metadata).
const ARTIFACT_FILES: &[&str] = &[".DS_Store", "Thumbs.db"];
const ARTIFACT_SUFFIXES: &[&str] = &[".pyc", ".pyo", ".pyd"];

/// The leading part of the repository-relative `path` that makes it a
/// well-known build artifact, such as `pkg/__pycache__` for
/// `pkg/__pycache__/mod.cpython-312.pyc`, or `None` for ordinary files.
/// Agents create these when they run tests, and repositories without an
/// ignore file would otherwise see them as task output. agengo ignores them
/// on top of the repository's own ignore rules, without touching
/// `core.excludesFile` or `.git/info/exclude`.
pub fn artifact_root(path: &str) -> Option<&str> {
    let mut start = 0;
    for part in path.split('/') {
        let end = start + part.len();
        let artifact = if end == path.len() {
            ARTIFACT_FILES.contains(&part)
                || ARTIFACT_SUFFIXES
                    .iter()
                    .any(|suffix| part.ends_with(suffix))
        } else {
            ARTIFACT_DIRS.contains(&part)
        };
        if artifact {
            return Some(&path[..end]);
        }
        start = end + 1;
    }
    None
}

pub const WORKTREES_ENV: &str = "AGENGO_WORKTREES";

pub fn worktree_base() -> Result<PathBuf> {
    if let Some(base) = std::env::var_os(WORKTREES_ENV).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(base));
    }
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(cache).join("agengo").join("worktrees"));
    }
    // Windows keeps per-user caches in %LOCALAPPDATA%, and PowerShell and
    // cmd do not set HOME.
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(local).join("agengo").join("worktrees"));
    }
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("set HOME, XDG_CACHE_HOME or {WORKTREES_ENV}"))?;
    Ok(PathBuf::from(home)
        .join(".cache")
        .join("agengo")
        .join("worktrees"))
}

/// Read the recorded worktree root, or choose and record a new one.
fn worktree_root(data: &Path, root: &Path) -> Result<PathBuf> {
    let record = data.join("worktree-root");
    if let Ok(saved) = fs::read_to_string(&record) {
        let saved = saved.trim_end_matches('\n');
        if !saved.is_empty() {
            return Ok(PathBuf::from(saved));
        }
    }
    let name: String = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repo")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let chosen = worktree_base()?.join(format!("{name}-{}", &unique[..8]));
    let chosen = if chosen.is_absolute() {
        chosen
    } else {
        std::env::current_dir()?.join(chosen)
    };
    fs::create_dir_all(data)?;
    fs::write(&record, format!("{}\n", chosen.display()))?;
    Ok(chosen)
}

impl Repo {
    pub fn open(cwd: &Path) -> Result<Self> {
        let query = |args: &[&str]| {
            checked(
                run(git_command().current_dir(cwd).args(args), None, None)?,
                "git",
            )
            .map_err(|error| {
                if error.to_string().contains("not a git repository") {
                    anyhow!("{error}\nhint: agengo works inside a Git repository; run `git init` and make a first commit (`agengo doctor` checks the rest)")
                } else {
                    error
                }
            })
        };
        let root = PathBuf::from(query(&["rev-parse", "--show-toplevel"])?.trim_end_matches('\n'));
        let common = query(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
        let common_dir = Path::new(common.trim_end_matches('\n'));
        let data = common_dir.join("agengo");
        // Run state used to live in `agent-flow`; move it once so that runs
        // started before the rename keep their history.
        let legacy = common_dir.join("agent-flow");
        if !data.exists() && legacy.is_dir() {
            fs::rename(&legacy, &data)
                .with_context(|| format!("moving {} to {}", legacy.display(), data.display()))?;
        }
        let worktrees = worktree_root(&data, &root)?;
        Ok(Self {
            root,
            data,
            worktrees,
        })
    }
    /// Worktree directories a run may own: the current location and the
    /// location used before 0.3.0.
    pub fn run_worktree_roots(&self, run: &str) -> [PathBuf; 2] {
        [
            self.worktrees.join(run),
            self.data.join("worktrees").join(run),
        ]
    }
    pub fn raw(&self, args: &[&str], cwd: &Path) -> Result<Output> {
        run(git_command().current_dir(cwd).args(args), None, None)
    }
    pub fn git_at(&self, args: &[&str], cwd: &Path) -> Result<String> {
        checked(
            self.raw(args, cwd)?,
            &format!("git {}", args.first().unwrap_or(&"")),
        )
    }
    pub fn git(&self, args: &[&str]) -> Result<String> {
        self.git_at(args, &self.root)
    }
    pub fn sha_at(&self, rev: &str, cwd: &Path) -> Result<String> {
        Ok(self
            .git_at(
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{rev}^{{commit}}"),
                ],
                cwd,
            )?
            .trim()
            .into())
    }
    /// The tree (file contents) that `rev` points at in the repository at
    /// `cwd`. Commits with the same tree hold exactly the same files.
    pub fn tree_at(&self, rev: &str, cwd: &Path) -> Result<String> {
        Ok(self
            .git_at(
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{rev}^{{tree}}"),
                ],
                cwd,
            )?
            .trim()
            .into())
    }
    pub fn sha(&self, rev: &str) -> Result<String> {
        self.sha_at(rev, &self.root)
    }
    pub fn current(&self, name: &str) -> Result<Option<String>> {
        let result = self.raw(
            &["rev-parse", "--verify", "--quiet", "--end-of-options", name],
            &self.root,
        )?;
        if result.status.code() == Some(1) {
            return Ok(None);
        }
        Ok(Some(checked(result, "read ref")?.trim().into()))
    }
    pub fn set_ref(&self, name: &str, sha: &str, expected: Option<&str>) -> Result<()> {
        let zero = "0".repeat(sha.len());
        self.git(&["update-ref", name, sha, expected.unwrap_or(&zero)])?;
        Ok(())
    }
    pub fn worktree(&self, path: &Path, sha: &str, branch: Option<&str>) -> Result<()> {
        // Git reads every registered worktree while it adds one, so two `git
        // worktree add` at once can read the other's half-written entry and
        // fail ("failed to read .../commondir"). Take turns within this process.
        let _turn = WORKTREE_TURN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(path.parent().unwrap())?;
        let path = path
            .to_str()
            .ok_or_else(|| anyhow!("invalid worktree path"))?;
        let mut args = vec!["worktree", "add"];
        if let Some(branch) = branch {
            args.extend(["-b", branch]);
        } else {
            args.push("--detach");
        }
        args.extend([path, sha]);
        self.git(&args)?;
        Ok(())
    }
    /// Remove a worktree created by agengo. Missing worktrees are ignored.
    pub fn remove_worktree(&self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let text = path
            .to_str()
            .ok_or_else(|| anyhow!("invalid worktree path"))?;
        let _turn = WORKTREE_TURN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = self.git(&["worktree", "remove", "--force", "--force", text]) {
            // Git unregisters the worktree before deleting its files. On
            // Windows a file that another program holds open (an editor, a
            // dev server, a virus scanner) leaves the directory behind, and
            // Git no longer treats it as a worktree, so delete it directly.
            if path.exists() && fs::remove_dir_all(path).is_err() {
                return Err(error).with_context(|| {
                    format!(
                        "cannot delete {}; close programs that use files in it, then run agengo clean again",
                        path.display()
                    )
                });
            }
            self.git(&["worktree", "prune"])?;
        }
        Ok(())
    }
    /// Remove every registered worktree below `root`, then the directory itself.
    pub fn remove_worktrees_under(&self, root: &Path) -> Result<usize> {
        let mut removed = 0;
        // Git may report another spelling of the same directory: resolved
        // symlinks (/private/var on macOS), or on Windows the long form of an
        // 8.3 short name (C:\Users\RUNNER~1). Canonical paths agree on both.
        let resolved = fs::canonicalize(root).ok();
        for field in self
            .git(&["worktree", "list", "--porcelain", "-z"])?
            .split('\0')
        {
            if let Some(path) = field.strip_prefix("worktree ") {
                let path = Path::new(path);
                if path.starts_with(root)
                    || resolved.as_ref().is_some_and(|real| {
                        path.starts_with(real)
                            || fs::canonicalize(path).is_ok_and(|own| own.starts_with(real))
                    })
                {
                    self.remove_worktree(path)?;
                    removed += 1;
                }
            }
        }
        if root.exists() {
            fs::remove_dir_all(root)?;
        }
        self.git(&["worktree", "prune"])?;
        Ok(removed)
    }
    /// Delete every ref below the given prefixes. Returns the deleted names.
    pub fn delete_refs(&self, prefixes: &[&str]) -> Result<Vec<String>> {
        let mut args = vec!["for-each-ref", "--format=%(refname)"];
        args.extend(prefixes);
        let names: Vec<String> = self
            .git(&args)?
            .lines()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        for name in &names {
            self.git(&["update-ref", "-d", name])?;
        }
        Ok(names)
    }
    pub fn checked_out(&self, reference: &str) -> Result<bool> {
        Ok(self
            .git(&["worktree", "list", "--porcelain", "-z"])?
            .split('\0')
            .any(|field| field.strip_prefix("branch ") == Some(reference)))
    }
    pub fn ancestor(&self, ancestor: &str, child: &str) -> Result<bool> {
        let output = self.raw(
            &["merge-base", "--is-ancestor", ancestor, child],
            &self.root,
        )?;
        if output.status.code() == Some(1) {
            return Ok(false);
        }
        checked(output, "git merge-base")?;
        Ok(true)
    }
    pub fn changed(&self, base: &str, head: &str) -> Result<Vec<String>> {
        Ok(self
            .git(&[
                "diff",
                "--no-renames",
                "--name-only",
                "-z",
                base,
                head,
                "--",
            ])?
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect())
    }
    pub fn untracked(&self, path: &Path, respect_ignores: bool) -> Result<BTreeSet<String>> {
        let mut args = vec!["ls-files", "--others", "-z"];
        if respect_ignores {
            args.push("--exclude-standard");
        }
        Ok(self
            .git_at(&args, path)?
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// HEAD of a worktree with no changes besides setup output and
    /// well-known build artifacts (see [`artifact_root`]).
    pub fn clean_head(&self, path: &Path, setup_artifacts: &BTreeSet<String>) -> Result<String> {
        // Compare contents with `git diff` rather than reading `git status`:
        // with core.autocrlf=true a file rewritten with other line endings
        // stays "modified" in status although it has nothing to commit.
        if self.differs(&["diff", "--quiet", "--cached", "HEAD", "--"], path)?
            || self.differs(&["diff", "--quiet", "HEAD", "--"], path)?
            || self
                .untracked(path, true)?
                .iter()
                .any(|name| !setup_artifacts.contains(name) && artifact_root(name).is_none())
        {
            bail!("worktree has uncommitted changes");
        }
        self.sha_at("HEAD", path)
    }
    /// Run a `git diff --quiet` command: exit code 1 means a difference.
    fn differs(&self, args: &[&str], path: &Path) -> Result<bool> {
        let output = self.raw(args, path)?;
        match output.status.code() {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => checked(output, "git").map(|_| true),
        }
    }
    pub fn snapshot(&self, path: &Path, head: &str) -> Result<()> {
        if self.sha_at("HEAD", path)? != head {
            bail!("command changed the worktree HEAD");
        }
        if !self
            .raw(&["diff", "--quiet", head, "--"], path)?
            .status
            .success()
        {
            bail!("command modified tracked files");
        }
        Ok(())
    }
}

pub fn argv(command: &[String], cwd: &Path) -> Result<Command> {
    let (executable, arguments) = command
        .split_first()
        .ok_or_else(|| anyhow!("empty command"))?;
    // Windows: `npm` is `npm.cmd`, which `Command` does not find by itself.
    #[cfg(windows)]
    let executable = resolve(executable.as_ref(), cwd)
        .map_or_else(|| executable.into(), PathBuf::into_os_string);
    let mut result = Command::new(executable);
    result.current_dir(cwd).args(arguments);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command that runs `script` with the platform's shell.
    fn shell(unix: &str, windows: &str) -> Command {
        if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/d", "/c", windows]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", unix]);
            command
        }
    }

    #[test]
    fn process_passes_input_and_collects_both_pipes() -> Result<()> {
        let mut command = shell("cat; echo oops >&2", "findstr x & echo oops 1>&2");
        let output = run(&mut command, Some(b"x1\nx2\n"), Some(30))?;
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout)?;
        assert_eq!(stdout.lines().collect::<Vec<_>>(), ["x1", "x2"]);
        assert_eq!(String::from_utf8(output.stderr)?.trim(), "oops");
        Ok(())
    }

    #[test]
    fn artifact_root_names_the_artifact_part() {
        for (path, root) in [
            (
                "pkg/__pycache__/mod.cpython-312.pyc",
                Some("pkg/__pycache__"),
            ),
            ("__pycache__/x.pyc", Some("__pycache__")),
            (
                "app/node_modules/left-pad/index.js",
                Some("app/node_modules"),
            ),
            (".pytest_cache/v/cache/nodeids", Some(".pytest_cache")),
            ("lib/fast.pyd", Some("lib/fast.pyd")),
            ("docs/.DS_Store", Some("docs/.DS_Store")),
            ("Thumbs.db", Some("Thumbs.db")),
            ("src/main.py", None),
            ("src/pyc", None),
            ("node_modules", None),
            ("build/out.o", None),
            ("target/debug/agengo", None),
        ] {
            assert_eq!(artifact_root(path), root, "{path}");
        }
    }

    #[test]
    fn process_reports_output_limit_instead_of_truncating() -> Result<()> {
        let mut command = shell(
            "printf 'more than eight bytes'",
            "echo more than eight bytes",
        );
        let error = run_with_limit(&mut command, None, Some(5), 8)
            .expect_err("output larger than the limit should fail");
        assert!(format!("{error:#}").contains("output exceeded the 8-byte limit"));
        Ok(())
    }

    #[test]
    fn background_processes_do_not_turn_success_into_a_timeout() -> Result<()> {
        let mut command = shell(
            "sleep 30 & echo $!",
            "start /b ping -n 30 127.0.0.1 & echo started",
        );
        let started = Instant::now();
        let output = run(&mut command, None, Some(30))?;
        assert!(output.status.success());
        assert!(started.elapsed() < Duration::from_secs(10));
        // The background process that held the pipe was stopped. It may stay
        // a zombie until whichever process adopted it reaps it.
        #[cfg(unix)]
        {
            let pid = String::from_utf8(output.stdout)?.trim().parse::<i32>()?;
            let state = Command::new("ps")
                .args(["-o", "stat=", "-p", &pid.to_string()])
                .output()?;
            let state = String::from_utf8_lossy(&state.stdout);
            assert!(state.trim().is_empty() || state.trim_start().starts_with('Z'));
        }
        Ok(())
    }

    /// With core.autocrlf=true (the Git for Windows default), a file checked
    /// out with CRLF and rewritten with LF stays "modified" in `git status`
    /// although adding it changes nothing. Formatters do this all the time.
    #[test]
    fn line_ending_rewrites_do_not_count_as_uncommitted_changes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().to_owned();
        let git = |args: &[&str]| -> Result<String> {
            checked(
                run(
                    git_command()
                        .current_dir(&root)
                        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                        .args(args),
                    None,
                    Some(30),
                )?,
                "git",
            )
        };
        git(&["init", "-q", "-b", "main"])?;
        git(&["config", "core.autocrlf", "true"])?;
        fs::write(root.join("a.txt"), "one\ntwo\n")?;
        git(&["add", "a.txt"])?;
        git(&["commit", "-q", "-m", "base"])?;
        fs::remove_file(root.join("a.txt"))?;
        git(&["checkout", "--", "a.txt"])?;
        assert_eq!(fs::read(root.join("a.txt"))?, b"one\r\ntwo\r\n");
        let repo = Repo {
            root: root.clone(),
            data: root.join(".git/agengo"),
            worktrees: temp.path().join("worktrees"),
        };

        fs::write(root.join("a.txt"), "one\ntwo\n")?;
        assert!(!git(&["status", "--porcelain"])?.is_empty(), "Git's quirk");
        assert_eq!(
            repo.clean_head(&root, &BTreeSet::new())?,
            git(&["rev-parse", "HEAD"])?.trim()
        );

        fs::write(root.join("a.txt"), "one\nthree\n")?;
        assert!(repo.clean_head(&root, &BTreeSet::new()).is_err());
        git(&["checkout", "--", "a.txt"])?;
        fs::write(root.join("b.txt"), "new\n")?;
        assert!(repo.clean_head(&root, &BTreeSet::new()).is_err());
        git(&["add", "b.txt"])?;
        fs::remove_file(root.join("b.txt"))?;
        assert!(
            repo.clean_head(&root, &BTreeSet::new()).is_err(),
            "a staged change counts even when the worktree file is gone"
        );
        Ok(())
    }

    /// Windows refuses to delete a file another process holds open; Git then
    /// unregisters the worktree but leaves its directory behind.
    #[cfg(windows)]
    #[test]
    fn worktrees_with_open_files_are_removed_once_the_files_close() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repo");
        fs::create_dir(&root)?;
        let git = |args: &[&str]| -> Result<String> {
            checked(
                run(
                    git_command()
                        .current_dir(&root)
                        .env("GIT_CONFIG_GLOBAL", "/dev/null")
                        .env("GIT_CONFIG_NOSYSTEM", "1")
                        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                        .args(args),
                    None,
                    Some(30),
                )?,
                "git",
            )
        };
        git(&["init", "-q", "-b", "main"])?;
        fs::write(root.join("a.txt"), "a\n")?;
        git(&["add", "a.txt"])?;
        git(&["commit", "-q", "-m", "base"])?;
        let tree = temp.path().join("wt");
        git(&[
            "worktree",
            "add",
            "-q",
            "--detach",
            &tree.to_string_lossy(),
            "HEAD",
        ])?;
        let repo = Repo {
            root: root.clone(),
            data: root.join(".git/agengo"),
            worktrees: temp.path().join("worktrees"),
        };

        // Share reading only, as editors and indexers often do.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(tree.join("a.txt"))?;
        let error = repo
            .remove_worktree(&tree)
            .expect_err("an open file blocks the removal");
        assert!(format!("{error:#}").contains("close programs that use files in it"));

        drop(held);
        repo.remove_worktree(&tree)?;
        assert!(!tree.exists());
        assert!(!git(&["worktree", "list"])?.contains("wt"));
        Ok(())
    }

    #[test]
    fn agengo_git_commands_ignore_hooks() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let marker = temp.path().join("hook-ran");
        let git = |args: &[&str]| -> Result<String> {
            checked(
                run(
                    git_command()
                        .current_dir(temp.path())
                        .env("GIT_CONFIG_GLOBAL", "/dev/null")
                        .env("GIT_CONFIG_NOSYSTEM", "1")
                        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                        .args(args),
                    None,
                    Some(30),
                )?,
                "git",
            )
        };
        git(&["init", "-q", "-b", "main"])?;
        git(&["commit", "-q", "--allow-empty", "-m", "base"])?;
        let hook = temp.path().join(".git/hooks/post-checkout");
        let target = marker.to_string_lossy().replace('\\', "/");
        fs::write(&hook, format!("#!/bin/sh\ntouch '{target}'\n"))?;
        #[cfg(unix)]
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        git(&["worktree", "add", "-q", "--detach", "wt", "HEAD"])?;
        assert!(temp.path().join("wt").exists());
        assert!(!marker.exists(), "agengo must not run repository hooks");
        Ok(())
    }

    #[test]
    fn commits_with_the_same_files_share_a_tree() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let git = |args: &[&str]| -> Result<String> {
            checked(
                run(
                    git_command()
                        .current_dir(temp.path())
                        .env("GIT_CONFIG_GLOBAL", "/dev/null")
                        .env("GIT_CONFIG_NOSYSTEM", "1")
                        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                        .args(args),
                    None,
                    Some(30),
                )?,
                "git",
            )
        };
        git(&["init", "-q", "-b", "main"])?;
        fs::write(temp.path().join("a.txt"), "one")?;
        git(&["add", "a.txt"])?;
        git(&["commit", "-q", "-m", "first"])?;
        git(&["commit", "-q", "--allow-empty", "-m", "same files"])?;
        fs::write(temp.path().join("a.txt"), "two")?;
        git(&["commit", "-q", "-a", "-m", "other files"])?;
        let repo = Repo::open(temp.path())?;
        let (first, same, other) = (
            repo.tree_at("HEAD~2", temp.path())?,
            repo.tree_at("HEAD~1", temp.path())?,
            repo.tree_at("HEAD", temp.path())?,
        );
        assert_ne!(repo.sha("HEAD~2")?, repo.sha("HEAD~1")?);
        assert_eq!(first, same);
        assert_ne!(first, other);
        Ok(())
    }

    /// Several tasks start at once under `--jobs`, so Git is asked for many
    /// worktrees in the same repository at the same moment.
    #[test]
    fn worktrees_can_be_created_at_the_same_time() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("repo");
        fs::create_dir(&root)?;
        let git = |args: &[&str]| -> Result<String> {
            checked(
                run(
                    git_command()
                        .current_dir(&root)
                        .env("GIT_CONFIG_GLOBAL", "/dev/null")
                        .env("GIT_CONFIG_NOSYSTEM", "1")
                        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                        .args(args),
                    None,
                    Some(30),
                )?,
                "git",
            )
        };
        git(&["init", "-q", "-b", "main"])?;
        git(&["commit", "-q", "--allow-empty", "-m", "base"])?;
        let head = git(&["rev-parse", "HEAD"])?.trim().to_owned();
        let repo = Repo {
            root: root.clone(),
            data: root.join(".git/agengo"),
            worktrees: temp.path().join("worktrees"),
        };
        for round in 0..5 {
            let results: Vec<Result<()>> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..12)
                    .map(|n| {
                        let (repo, head) = (&repo, &head);
                        let path = repo.worktrees.join(format!("r{round}-{n}"));
                        scope.spawn(move || {
                            repo.worktree(&path, head, Some(&format!("agengo-work/r{round}/{n}")))
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for result in results {
                result?;
            }
        }
        Ok(())
    }

    #[test]
    fn process_reports_timeout() {
        let mut command = shell("sleep 10", "ping -n 10 127.0.0.1");
        let started = Instant::now();
        let error = run(&mut command, None, Some(1)).expect_err("the command must time out");
        assert!(format!("{error:#}").contains("exceeded the timeout"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn a_timeout_asks_politely_before_it_kills() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let marker = temp.path().join("saved");
        let target = marker.to_string_lossy().into_owned();
        // The command saves its work when asked to stop; a SIGKILL would
        // leave no marker.
        let mut command = shell(
            &format!("trap 'echo saved > \'{target}\'; exit 0' TERM; while :; do sleep 0.1; done"),
            "",
        );
        let error = run(&mut command, None, Some(1)).expect_err("the command must time out");
        assert!(format!("{error:#}").contains("exceeded the timeout"));
        assert!(marker.exists(), "the command was not given time to react");
        Ok(())
    }

    #[test]
    fn timeouts_stop_every_process_the_command_started() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let record = temp.path().join("pid");
        let target = record.to_string_lossy().into_owned();
        let mut command = if cfg!(windows) {
            let mut command = Command::new("powershell");
            command.args([
                "-NoProfile",
                "-Command",
                &format!(
                    "$p = Start-Process ping -ArgumentList '-n','60','127.0.0.1' -PassThru -WindowStyle Hidden; \
                     Set-Content -Path '{target}' -Value $p.Id; Start-Sleep 60"
                ),
            ]);
            command
        } else {
            shell(&format!("sleep 60 & echo $! > '{target}'; wait"), "")
        };
        // PowerShell can take many seconds to start on a busy CI runner; the
        // timeout must leave it time to record the child's PID, and stay
        // below the 60 seconds the child lives.
        let timeout = if cfg!(windows) { 30 } else { 8 };
        let error = run(&mut command, None, Some(timeout)).expect_err("the command must time out");
        assert!(format!("{error:#}").contains("exceeded the timeout"));
        let pid = fs::read_to_string(&record)?.trim().to_owned();
        thread::sleep(Duration::from_millis(500));
        let alive = if cfg!(windows) {
            let list = Command::new("tasklist")
                .args(["/FI", &format!("PID eq {pid}"), "/NH"])
                .output()?;
            String::from_utf8_lossy(&list.stdout).contains(&pid)
        } else {
            let state = Command::new("ps")
                .args(["-o", "stat=", "-p", &pid])
                .output()?;
            let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
            !state.is_empty() && !state.starts_with('Z')
        };
        assert!(!alive, "process {pid} outlived the timed-out command");
        Ok(())
    }

    #[test]
    fn executables_are_found_on_path_with_their_extension() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let name = if cfg!(windows) { "tool.cmd" } else { "tool" };
        let path = directory.path().join(name);
        fs::write(&path, "")?;
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        let found = resolve(OsStr::new("tool"), directory.path());
        // A relative name with a directory part resolves against the base.
        let relative = resolve(OsStr::new("./tool"), directory.path());
        assert_eq!(found, None, "the directory is not on PATH");
        assert_eq!(
            relative.map(|path| path.file_name().map(ToOwned::to_owned)),
            Some(Some(name.into()))
        );
        Ok(())
    }

    #[test]
    fn checked_returns_stdout_and_explains_failures() -> Result<()> {
        let mut ok = shell("printf hi", "echo hi");
        let text = checked(run(&mut ok, None, Some(30))?, "say")?;
        assert_eq!(text.trim(), "hi");

        // The error stream explains a failure; stdout is the fallback.
        let mut bad = shell("echo boom >&2; exit 3", "echo boom 1>&2 & exit 3");
        let error = checked(run(&mut bad, None, Some(30))?, "build").unwrap_err();
        assert_eq!(error.to_string(), "build: boom");
        let mut quiet = shell("echo only; exit 1", "echo only& exit 1");
        let error = checked(run(&mut quiet, None, Some(30))?, "build").unwrap_err();
        assert_eq!(error.to_string(), "build: only");
        Ok(())
    }

    #[test]
    fn argv_splits_program_and_arguments_and_rejects_an_empty_command() -> Result<()> {
        let directory = tempfile::tempdir()?;
        assert!(argv(&[], directory.path()).is_err());
        let command = argv(
            &["git".into(), "--version".into(), "x y".into()],
            directory.path(),
        )?;
        assert_eq!(command.get_current_dir(), Some(directory.path()));
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(
            arguments,
            ["--version", "x y"],
            "arguments are not re-split"
        );
        Ok(())
    }

    #[test]
    fn a_command_that_exits_nonzero_is_not_a_timeout() -> Result<()> {
        let mut command = shell("exit 7", "exit 7");
        let output = run(&mut command, None, Some(30))?;
        assert_eq!(output.status.code(), Some(7));
        Ok(())
    }
}
