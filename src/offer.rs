//! The yes/no questions `agengo init` asks on a terminal, for the steps that
//! change the machine or the repository and so are never taken silently:
//! the first commit, and installing the sandbox tools. Nothing here runs
//! without a terminal or with `--json`, where `init` only prints the command.

use crate::process;
use anyhow::Result;
use std::path::Path;

/// Ask `question` on stderr and read a line from stdin; only `y` or `yes`
/// means yes.
pub fn confirm(question: &str) -> Result<bool> {
    use std::io::Write;
    eprint!("{question} [y/N] ");
    std::io::stderr().flush().ok();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

/// Ask which of `options` to use, on stderr; Enter (or anything that is not
/// a number or a name in the list) takes `default`.
pub fn choose(question: &str, options: &[String], default: usize) -> Result<usize> {
    use std::io::Write;
    let list: Vec<String> = options
        .iter()
        .enumerate()
        .map(|(i, name)| {
            if i == default {
                format!("{name} (Enter)")
            } else {
                name.clone()
            }
        })
        .collect();
    eprint!("{question} {}: ", list.join(" / "));
    std::io::stderr().flush().ok();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(pick(answer.trim(), options, default))
}

/// The option an answer names, by name or by 1-based number, else `default`.
fn pick(answer: &str, options: &[String], default: usize) -> usize {
    options
        .iter()
        .position(|name| name.eq_ignore_ascii_case(answer))
        .or_else(|| {
            answer
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=options.len()).contains(n))
                .map(|n| n - 1)
        })
        .unwrap_or(default)
}

/// Whether `dir` is the filesystem root or `home`: a folder where creating a
/// repository is almost never what was meant.
pub fn is_home_or_root(dir: &Path, home: Option<&Path>) -> bool {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    dir.parent().is_none()
        || home
            .and_then(|home| home.canonicalize().ok())
            .is_some_and(|home| home == dir)
}

/// Whether a file name looks like a secret that `git add -A` should not
/// sweep into a first commit without the user looking.
pub fn looks_secret(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let env_file =
        name.starts_with(".env") && !name.ends_with(".example") && !name.ends_with(".sample");
    let exact = [
        ".npmrc",
        ".pypirc",
        ".netrc",
        ".git-credentials",
        ".dockercfg",
        ".pgpass",
        "credentials.json",
    ];
    let extensions = [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx"];
    let prefixes = ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"];
    let aws = lower.ends_with(".aws/credentials");
    env_file
        || aws
        || exact.contains(&name)
        || extensions.iter().any(|ext| name.ends_with(ext))
        || prefixes.iter().any(|prefix| name.starts_with(prefix))
}

/// Offer the first commit of a repository that has none, which `agengo run`
/// needs. Skipped, with the reason, when git has no identity or a file that
/// looks like a secret would be included.
pub fn first_commit(root: &Path) -> Result<()> {
    let git = |args: &[&str]| {
        process::run(
            process::git_command().current_dir(root).args(args),
            None,
            None,
        )
        .ok()
    };
    let text = |args: &[&str]| {
        git(args)
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    if !text(&["rev-parse", "--verify", "--quiet", "HEAD"]).is_empty() {
        return Ok(());
    }
    if text(&["config", "user.name"]).is_empty() || text(&["config", "user.email"]).is_empty() {
        return Ok(()); // init already told the user how to set an identity
    }
    let untracked = text(&["ls-files", "--others", "--exclude-standard"]);
    if untracked.is_empty() {
        return Ok(());
    }
    let secrets: Vec<&str> = untracked.lines().filter(|p| looks_secret(p)).collect();
    if !secrets.is_empty() {
        eprintln!(
            "agengo: not offering the first commit: {} would be included and may hold secrets. Add them to .gitignore or commit by hand.",
            secrets.join(", ")
        );
        return Ok(());
    }
    if !confirm(&format!(
        "This repository has no commits, and `agengo run` needs one. Commit the {} files here as \"Initial commit\" (git add -A && git commit)?",
        untracked.lines().count()
    ))? {
        return Ok(());
    }
    let added = git(&["add", "-A"]);
    let committed = git(&["commit", "-q", "-m", "Initial commit"]);
    if added.is_some_and(|o| o.status.success()) && committed.is_some_and(|o| o.status.success()) {
        println!("[INIT] made the first commit");
    } else {
        eprintln!("agengo: the first commit failed; commit by hand with `git add -A && git commit -m \"Initial commit\"`");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_and_root_are_not_places_for_a_new_repository() {
        let home = tempfile::tempdir().unwrap();
        let inside = home.path().join("project");
        std::fs::create_dir(&inside).unwrap();
        assert!(is_home_or_root(home.path(), Some(home.path())));
        assert!(is_home_or_root(Path::new("/"), None));
        assert!(!is_home_or_root(&inside, Some(home.path())));
        assert!(!is_home_or_root(&inside, None));
    }

    #[test]
    fn an_answer_picks_by_name_number_or_falls_back_to_the_default() {
        let options = ["claude".to_owned(), "codex".to_owned()];
        assert_eq!(pick("", &options, 0), 0);
        assert_eq!(pick("codex", &options, 0), 1);
        assert_eq!(pick("CODEX", &options, 0), 1);
        assert_eq!(pick("2", &options, 0), 1);
        assert_eq!(pick("9", &options, 1), 1);
        assert_eq!(pick("nonsense", &options, 1), 1);
    }

    #[test]
    fn secret_looking_files_are_recognised() {
        for secret in [
            ".env",
            "app/.env.local",
            "id_rsa",
            "certs/site.pem",
            ".npmrc",
            "a/credentials.json",
            ".pypirc",
            "certs/client.P12",
            "deploy.pfx",
            "release.jks",
            ".aws/credentials",
            "home/.aws/credentials",
            ".git-credentials",
        ] {
            assert!(looks_secret(secret), "{secret}");
        }
        for fine in [
            ".env.example",
            "src/main.rs",
            "README.md",
            "environment.md",
            "docs/aws/credentials-guide.md",
        ] {
            assert!(!looks_secret(fine), "{fine}");
        }
    }
}
