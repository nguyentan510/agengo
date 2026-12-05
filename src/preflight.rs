//! What `agengo init` checks before it writes anything: the few things that
//! make init impossible (blocks), and the things that will stop a run later
//! (warnings), each with the command that fixes it. It reuses the platform
//! and agent logic that `agengo doctor` and `agengo setup` use.

use crate::{
    driver,
    platform::{self, Environment},
    process,
};
use std::{ffi::OsStr, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Init cannot do its job; `--skip-checks` still cannot override it.
    Hard,
    /// Init cannot do its job as asked; `--skip-checks` overrides it.
    Block,
    Warn,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub severity: Severity,
    /// Stable name for a coding agent reading `agengo init --json`.
    pub code: &'static str,
    pub text: String,
}

fn finding(severity: Severity, code: &'static str, text: impl Into<String>) -> Finding {
    Finding {
        severity,
        code,
        text: text.into(),
    }
}

/// The command that installs Git here.
pub fn git_install_hint(environment: &Environment) -> &'static str {
    match environment {
        Environment::MacOs => "`xcode-select --install` (or `brew install git`)",
        Environment::Windows => "`winget install Git.Git`, then open a new terminal",
        _ => "`sudo apt-get update && sudo apt-get install -y git` (Ubuntu and WSL2)",
    }
}

fn git_upgrade_hint(environment: &Environment) -> &'static str {
    match environment {
        Environment::MacOs => "`brew install git`",
        Environment::Windows => "`winget upgrade Git.Git`",
        _ => "`sudo add-apt-repository ppa:git-core/ppa && sudo apt-get update && sudo apt-get install -y git`",
    }
}

/// `(major, minor)` of `git version 2.43.0.windows.1`.
pub fn git_version(text: &str) -> Option<(u32, u32)> {
    let number = text
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut parts = number.split('.').map(|part| part.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??))
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = process::run(
        process::git_command().current_dir(cwd).args(args),
        None,
        None,
    )
    .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Free bytes on the disk that holds `path` (or its nearest existing parent).
/// None where agengo cannot tell (Windows) or the call fails.
#[cfg(unix)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let mut existing = path;
    while !existing.exists() {
        existing = existing.parent()?;
    }
    let name = std::ffi::CString::new(existing.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(name.as_ptr(), &mut stat) } == 0)
        .then(|| (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(not(unix))]
pub fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// A warning when the disk that holds agent worktrees has less free space than
/// the committed files of `jobs + 1` checkouts take. It is a floor: builds and
/// dependency installs need more, which agengo cannot know.
pub fn low_disk(root: &Path, jobs: u64) -> Option<String> {
    let base = process::worktree_base().ok()?;
    let free = free_bytes(&base)?;
    let listing = git(root, &["ls-tree", "-r", "-l", "HEAD"])?;
    let tracked: u64 = listing
        .lines()
        .filter_map(|line| line.split_whitespace().nth(3)?.parse::<u64>().ok())
        .sum();
    let needed = tracked.saturating_mul(jobs + 1);
    (free < needed).then(|| {
        format!(
            "only {} MiB are free where agent worktrees go ({}), and {} checkout(s) of the committed files alone take {} MiB; free space or set AGENGO_WORKTREES to a bigger disk, or a run can stop on a full disk",
            free >> 20,
            base.display(),
            jobs + 1,
            needed >> 20
        )
    })
}

/// What a repository keeps outside its commits, which a fresh worktree
/// therefore lacks: `(kind, warning)`. Submodule files are not checked out and
/// Git LFS files stay pointer files, so a `verify` that reads them fails and
/// the Builder is blamed for it.
pub fn worktree_gaps(root: &Path) -> Vec<(&'static str, String)> {
    let mut gaps = Vec::new();
    if root.join(".gitmodules").is_file() {
        gaps.push((
            "submodule",
            "this repository has submodules, and the agents' worktrees do not contain their files; add [\"git\",\"submodule\",\"update\",\"--init\",\"--recursive\"] to the plan's `setup` if a check or the build needs them".to_owned(),
        ));
    }
    let lfs = std::fs::read_to_string(root.join(".gitattributes"))
        .is_ok_and(|text| text.lines().any(|line| line.contains("filter=lfs")));
    if lfs {
        gaps.push((
            "lfs",
            "this repository uses Git LFS, and the agents' worktrees hold pointer files, not the real files; add [\"git\",\"lfs\",\"pull\"] to the plan's `setup` if a check or the build needs them".to_owned(),
        ));
    }
    gaps
}

/// Checks that need only git itself and the folder: no repository yet.
pub fn machine(cwd: &Path, environment: &Environment) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(path) = process::resolve(OsStr::new("git"), cwd) else {
        out.push(finding(
            Severity::Hard,
            "git",
            format!(
                "git is not installed; install it with {}, then run `agengo init` again",
                git_install_hint(environment)
            ),
        ));
        return out;
    };
    match git(cwd, &["--version"]).as_deref().and_then(git_version) {
        Some(found) if found < (2, 31) => out.push(finding(
            Severity::Block,
            "git",
            format!(
                "git {}.{} is too old; agengo needs 2.31 or newer. Upgrade with {}",
                found.0,
                found.1,
                git_upgrade_hint(environment)
            ),
        )),
        _ => {}
    }
    if platform::is_windows_program_in_wsl(environment, &path) {
        out.push(finding(
            Severity::Warn, "git-is-windows-program",
            format!(
                "git: {} is the Windows git, started through WSL interop; it is slow and mishandles Linux paths. Install the Linux one with {} and open a new terminal",
                path.display(),
                git_install_hint(environment)
            ),
        ));
    }
    if environment.tier() == 3 {
        out.push(finding(
            Severity::Warn, "environment",
            format!(
                "{} is experimental: Claude Code has no sandbox here and some tools behave differently. Use WSL2 (`wsl --install -d Ubuntu-24.04` in PowerShell) or a dev container; see docs/platforms.md",
                environment.describe()
            ),
        ));
    } else if *environment == Environment::MacOs {
        out.push(finding(
            Severity::Warn, "environment",
            "macOS is supported, but plan commands are not confined by a sandbox here (docs/platforms.md)",
        ));
    }
    out.extend(python(cwd, environment));
    out
}

pub fn python(cwd: &Path, environment: &Environment) -> Option<Finding> {
    let program = if matches!(environment, Environment::Windows) {
        "python"
    } else {
        "python3"
    };
    match process::resolve(OsStr::new(program), cwd) {
        None if matches!(environment, Environment::Windows) => Some(finding(
            Severity::Warn, "python",
            "python is not installed; plans for Python projects will stop. Install it with `winget install Python.Python.3.12`",
        )),
        None => Some(finding(
            Severity::Warn, "python",
            "python3 is not installed; plans that run Python will stop. Install it with `sudo apt-get install -y python3 python3-venv`",
        )),
        Some(path) if is_store_alias(&path) => Some(finding(
            Severity::Warn, "python",
            format!(
                "python: {} is the Microsoft Store shortcut, not Python. Install Python (`winget install Python.Python.3.12`) or turn off the alias in Settings > Apps > Advanced app settings > App execution aliases",
                path.display()
            ),
        )),
        Some(_) => None,
    }
}

/// The `python.exe` in `WindowsApps` opens the Store instead of running Python.
fn is_store_alias(path: &Path) -> bool {
    let text = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    text.contains("/microsoft/windowsapps/")
}

/// Checks that need the repository (its top folder is `root`).
pub fn repository(root: &Path, environment: &Environment) -> Vec<Finding> {
    let mut out = Vec::new();
    if git(root, &["rev-parse", "--is-bare-repository"]).as_deref() == Some("true") {
        out.push(finding(
            Severity::Block, "repository",
            "this is a bare repository; run `agengo init` inside a working tree (`git clone` it, then `cd` in)",
        ));
    }
    if matches!(environment, Environment::Wsl2(_)) && platform::on_windows_mount(root) {
        out.push(finding(
            Severity::Warn, "repository",
            format!(
                "{} is on a Windows drive; Git and builds are 2 to 7 times slower there. Clone it into your Linux home instead: `git clone <url> ~/code/<name>`",
                root.display()
            ),
        ));
    }
    let named = |key: &str| git(root, &["config", key]).is_some_and(|value| !value.is_empty());
    if !(named("user.name") && named("user.email")) {
        out.push(finding(
            Severity::Warn, "git-identity",
            "git does not know who you are, so the first commit will fail; run `git config --global user.name \"Your Name\"` and `git config --global user.email you@example.com`",
        ));
    }
    if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_none() {
        out.push(finding(
            Severity::Warn, "repository",
            "no commits yet; `agengo run` needs one. After init: `git add -A && git commit -m \"Initial commit\"`",
        ));
    }
    if root.join(".git").is_file() {
        out.push(finding(
            Severity::Warn, "repository",
            "this is a linked worktree or a submodule; agengo keeps its state in the main repository's `.git`, shared with the other checkouts",
        ));
    }
    out
}

/// What the user should do next, in order, from what this machine has now.
pub fn next_steps(root: &Path, environment: &Environment) -> Vec<String> {
    let mut out = Vec::new();
    let installed = driver::installed(root);
    if installed.is_empty() {
        out.push("Install a coding agent, then log in: `npm install -g @anthropic-ai/claude-code` (needs Node.js), or Codex (`npm install -g @openai/codex`). `agengo agent check` confirms it works.".to_owned());
    } else if let Ok(driver::Selection::Several(names)) = driver::selection(None, root) {
        out.push(format!(
            "{} are installed and none is chosen; run `agengo agent use {}` (or another) before a run.",
            names.join(", "),
            names[0]
        ));
    }
    if let Some(step) = crate::credentials::next_step(
        crate::credentials::host(),
        installed.iter().any(|name| name == driver::CLAUDE),
    ) {
        out.push(step);
    }
    if matches!(
        environment,
        Environment::Linux | Environment::Wsl2(_) | Environment::Container
    ) {
        let missing = ["bwrap", "socat"]
            .into_iter()
            .any(|program| process::resolve(OsStr::new(program), root).is_none());
        if missing {
            out.push(
                "Run `agengo setup --apply` to install the sandbox tools (bubblewrap, socat)."
                    .to_owned(),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submodules_and_lfs_are_noticed() {
        let folder = tempfile::tempdir().unwrap();
        assert!(worktree_gaps(folder.path()).is_empty());
        std::fs::write(folder.path().join(".gitmodules"), "[submodule \"x\"]\n").unwrap();
        std::fs::write(
            folder.path().join(".gitattributes"),
            "*.bin filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        let kinds: Vec<_> = worktree_gaps(folder.path())
            .into_iter()
            .map(|(kind, _)| kind)
            .collect();
        assert_eq!(kinds, ["submodule", "lfs"]);
    }

    #[test]
    fn parses_git_versions() {
        assert_eq!(git_version("git version 2.43.0.windows.1"), Some((2, 43)));
        assert_eq!(git_version("nonsense"), None);
    }

    #[test]
    fn store_alias_is_recognised() {
        assert!(is_store_alias(Path::new(
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\python.exe"
        )));
        assert!(!is_store_alias(Path::new("/usr/bin/python3")));
    }

    #[test]
    fn install_hints_follow_the_environment() {
        assert!(git_install_hint(&Environment::Windows).contains("winget"));
        assert!(git_install_hint(&Environment::MacOs).contains("xcode-select"));
        assert!(git_install_hint(&Environment::Linux).contains("apt-get"));
    }

    #[test]
    fn a_fresh_repository_gets_the_commit_warning() {
        let dir = tempfile::tempdir().unwrap();
        std::process::Command::new("git")
            .current_dir(dir.path())
            .args(["init", "-q"])
            .status()
            .unwrap();
        let found = repository(dir.path(), &Environment::Linux);
        assert!(found
            .iter()
            .any(|f| f.severity == Severity::Warn && f.text.contains("no commits yet")));
        assert!(found.iter().all(|f| f.severity != Severity::Block));
    }
}

#[cfg(all(test, unix))]
mod disk_tests {
    use super::*;

    #[test]
    fn free_space_is_read_from_the_nearest_existing_parent() {
        let dir = std::env::temp_dir();
        let here = free_bytes(&dir).expect("temp dir has a disk");
        assert!(here > 0);
        assert!(free_bytes(&dir.join("agengo-no-such").join("deeper")).is_some());
    }
}
