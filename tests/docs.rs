//! Keeps the documentation honest: every command-line option is described in
//! the reference, and every relative link and heading anchor in the Markdown
//! files points at something that exists.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const COMMANDS: [&str; 17] = [
    "spec", "plan", "run", "resume", "status", "inbox", "metrics", "resolve", "respond", "pause",
    "amend", "clean", "init", "roles", "agent", "config", "setup",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn markdown_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if !matches!(name.as_ref(), "target" | ".git" | "node_modules") {
                    walk(&path, out);
                }
            } else if name.ends_with(".md") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root(), &mut out);
    out.sort();
    out
}

/// Lines of a Markdown file outside fenced code blocks.
fn prose(text: &str) -> Vec<&str> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            lines.push(line);
        }
    }
    lines
}

/// The anchor GitHub gives a heading, with `-1`, `-2` for repeated headings.
fn anchors(text: &str) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut set = BTreeSet::new();
    for line in prose(text) {
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if !(1..=6).contains(&hashes) || !line[hashes..].starts_with(' ') {
            continue;
        }
        let slug: String = line[hashes..]
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let count = seen.entry(slug.clone()).or_insert(0);
        set.insert(if *count == 0 {
            slug.clone()
        } else {
            format!("{slug}-{count}")
        });
        *count += 1;
    }
    set
}

/// `(target, fragment)` of every Markdown link `](...)` outside code blocks.
fn links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in prose(text) {
        let mut rest = line;
        while let Some(start) = rest.find("](") {
            rest = &rest[start + 2..];
            let Some(end) = rest.find(')') else { break };
            let target = rest[..end].split_whitespace().next().unwrap_or("");
            let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
            out.push((path.to_owned(), fragment.to_owned()));
            rest = &rest[end..];
        }
    }
    out
}

#[test]
fn every_option_is_in_the_reference() {
    let reference = fs::read_to_string(root().join("docs/reference.md")).unwrap();
    let mut missing = Vec::new();
    for command in COMMANDS {
        let output = Command::new(env!("CARGO_BIN_EXE_agengo"))
            .args([command, "--help"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{command} --help failed");
        let help = String::from_utf8_lossy(&output.stdout);
        for line in help.lines() {
            let line = line.trim_start();
            if !line.starts_with('-') {
                continue;
            }
            let Some(long) = line
                .split(|c: char| c == ',' || c.is_whitespace())
                .find(|word| word.starts_with("--"))
            else {
                continue;
            };
            let long = long.trim_end_matches(',');
            if long == "--help" || long == "--version" {
                continue;
            }
            if !reference.contains(long) {
                missing.push(format!("agengo {command} {long}"));
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "options missing from docs/reference.md: {missing:#?}"
    );
}

#[test]
fn relative_links_and_anchors_resolve() {
    let mut broken = Vec::new();
    for file in markdown_files() {
        let text = fs::read_to_string(&file).unwrap();
        let shown = file.strip_prefix(root()).unwrap().display().to_string();
        for (target, fragment) in links(&text) {
            let scheme = target.contains("://") || target.starts_with("mailto:");
            if scheme || (target.is_empty() && fragment.is_empty()) {
                continue;
            }
            let destination = if target.is_empty() {
                file.clone()
            } else {
                file.parent().unwrap().join(&target)
            };
            if !destination.exists() {
                broken.push(format!("{shown}: no file {target}"));
                continue;
            }
            if !fragment.is_empty() && destination.extension().is_some_and(|e| e == "md") {
                let found = anchors(&fs::read_to_string(&destination).unwrap());
                if !found.contains(&fragment.to_lowercase()) {
                    broken.push(format!("{shown}: no heading #{fragment} in {target}"));
                }
            }
        }
    }
    assert!(broken.is_empty(), "broken links: {broken:#?}");
}

/// Every module under `src/` is named in the module table of
/// `docs/architecture.md`, so the map cannot fall behind the code.
#[test]
fn every_source_module_is_in_the_architecture_map() {
    let text = fs::read_to_string(root().join("docs/architecture.md")).unwrap();
    let mut missing = Vec::new();
    for entry in fs::read_dir(root().join("src")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let module = name.trim_end_matches(".rs");
        let named = if path.is_dir() {
            format!("`{module}/`")
        } else {
            format!("`{module}.rs`")
        };
        if !text.contains(&named) {
            missing.push(named);
        }
    }
    assert!(
        missing.is_empty(),
        "modules missing from docs/architecture.md: {missing:?}"
    );
}
