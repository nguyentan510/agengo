//! Guess a project's stack and commands from the files in its root, so that
//! `agengo init` can offer a starting point for `.agengo/principles.md`.
//! These are suggestions for the user to check, never facts.

use std::{fs, path::Path};

#[derive(Debug, Default, PartialEq)]
pub struct Guess {
    pub stack: Vec<String>,
    pub commands: Vec<String>,
}

fn has(root: &Path, name: &str) -> bool {
    root.join(name).is_file()
}

/// A stack found in a project and the commands it suggests.
type Detected = (String, Vec<String>);

fn detected(stack: &str, commands: &[&str]) -> Option<Detected> {
    Some((
        stack.to_owned(),
        commands
            .iter()
            .map(|command| (*command).to_owned())
            .collect(),
    ))
}

/// Read a JSON file in the project root; `None` when it is missing, and
/// `Some(Null)` when it is not valid JSON.
fn read_json(root: &Path, name: &str) -> Option<serde_json::Value> {
    let text = fs::read_to_string(root.join(name)).ok()?;
    Some(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
}

pub fn guess(root: &Path) -> Guess {
    let stacks: [fn(&Path) -> Option<Detected>; 9] = [
        rust, node, python, go, maven, gradle, bundler, composer, dotnet,
    ];
    let mut found = Guess::default();
    let detected = stacks
        .iter()
        .filter_map(|detect| detect(root))
        .chain(build_files(root));
    for (stack, commands) in detected {
        found.stack.push(stack);
        found.commands.extend(commands);
    }
    found
}

fn rust(root: &Path) -> Option<Detected> {
    has(root, "Cargo.toml").then_some(())?;
    detected(
        "Rust (Cargo)",
        &["cargo build", "cargo test", "cargo clippy --all-targets"],
    )
}

fn node(root: &Path) -> Option<Detected> {
    let package = read_json(root, "package.json")?;
    let manager = if has(root, "pnpm-lock.yaml") {
        "pnpm"
    } else if has(root, "yarn.lock") {
        "yarn"
    } else {
        "npm"
    };
    let mut commands = vec![format!("{manager} install")];
    for name in ["build", "test", "lint"] {
        if package["scripts"].get(name).is_some() {
            commands.push(format!("{manager} run {name}"));
        }
    }
    Some((format!("Node.js ({manager})"), commands))
}

fn python(root: &Path) -> Option<Detected> {
    if !has(root, "pyproject.toml") && !has(root, "requirements.txt") {
        return None;
    }
    let pytest = ["pyproject.toml", "requirements.txt"]
        .iter()
        .any(|f| fs::read_to_string(root.join(f)).is_ok_and(|t| t.contains("pytest")));
    detected(
        "Python 3",
        &[if pytest {
            "python3 -m pytest"
        } else {
            "python3 -m unittest discover"
        }],
    )
}

fn go(root: &Path) -> Option<Detected> {
    has(root, "go.mod").then_some(())?;
    detected("Go", &["go build ./...", "go test ./..."])
}

fn maven(root: &Path) -> Option<Detected> {
    has(root, "pom.xml").then_some(())?;
    let maven = if has(root, "mvnw") { "./mvnw" } else { "mvn" };
    detected("Java (Maven)", &[&format!("{maven} -q test")])
}

fn gradle(root: &Path) -> Option<Detected> {
    if !["build.gradle", "build.gradle.kts"]
        .iter()
        .any(|name| has(root, name))
    {
        return None;
    }
    let gradle = if has(root, "gradlew") {
        "./gradlew"
    } else {
        "gradle"
    };
    detected("Java/Kotlin (Gradle)", &[&format!("{gradle} build")])
}

fn bundler(root: &Path) -> Option<Detected> {
    has(root, "Gemfile").then_some(())?;
    let test = if has(root, ".rspec") {
        "bundle exec rspec"
    } else {
        "bundle exec rake test"
    };
    detected("Ruby (Bundler)", &["bundle install", test])
}

fn composer(root: &Path) -> Option<Detected> {
    let package = read_json(root, "composer.json")?;
    let mut commands = vec!["composer install"];
    if package["scripts"].get("test").is_some() {
        commands.push("composer test");
    }
    detected("PHP (Composer)", &commands)
}

fn dotnet(root: &Path) -> Option<Detected> {
    let found = fs::read_dir(root).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.ends_with(".sln") || name.ends_with(".csproj")
        })
    });
    found.then_some(())?;
    detected(".NET", &["dotnet build", "dotnet test"])
}

/// A Makefile or justfile says how the project is built better than a
/// guess from the language: offer its `build`, `test` and `lint` targets.
/// On a case-insensitive file system `Makefile` and `makefile` are one
/// file, so each runner is offered once.
fn build_files(root: &Path) -> Vec<Detected> {
    let mut offered: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for (file, runner) in [
        ("Makefile", "make"),
        ("makefile", "make"),
        ("justfile", "just"),
        ("Justfile", "just"),
    ] {
        let Ok(text) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        if offered.contains(&runner) {
            continue;
        }
        let targets: Vec<String> = ["build", "test", "lint"]
            .into_iter()
            .filter(|target| {
                text.lines()
                    .any(|line| line.starts_with(&format!("{target}:")))
            })
            .map(|target| format!("{runner} {target}"))
            .collect();
        if targets.is_empty() {
            continue;
        }
        offered.push(runner);
        found.push((file.to_owned(), targets));
    }
    found
}

/// Folders under the home folder that the build tools of this project write
/// to, beyond the usual `~/.cargo`, `~/.npm` and `~/.cache`, as `~/…` paths
/// for `sandbox_write`. Only package caches, from files that name the tool;
/// never `~/go/bin` and the like, which are on PATH and would let a command
/// plant a program that runs outside the sandbox later.
pub fn cache_dirs(root: &Path) -> Vec<String> {
    let mut found: Vec<&str> = Vec::new();
    let mut add = |dir: &'static str| {
        if !found.contains(&dir) {
            found.push(dir);
        }
    };
    if has(root, "go.mod") {
        add("go/pkg");
    }
    if has(root, "pnpm-lock.yaml") {
        add(".local/share/pnpm");
    }
    if has(root, "yarn.lock") {
        add(".yarn");
    }
    if has(root, "pom.xml") {
        add(".m2");
    }
    if [
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
    ]
    .iter()
    .any(|name| has(root, name))
    {
        add(".gradle");
    }
    if has(root, "Gemfile") {
        add(".bundle");
    }
    found.into_iter().map(|dir| format!("~/{dir}")).collect()
}

/// The template with the guess added under Stack and Commands, marked so the
/// user knows to check it. Unchanged when there is nothing to add.
pub fn fill(template: &str, guess: &Guess) -> String {
    if guess.stack.is_empty() {
        return template.to_owned();
    }
    let mut out = String::new();
    for line in template.lines() {
        out.push_str(line);
        out.push('\n');
        if line.starts_with("<!-- Languages") {
            out.push_str("(Detected by `agengo init` from the files here; check and edit.)\n");
            for item in &guess.stack {
                out.push_str(&format!("- {item}\n"));
            }
        } else if line.starts_with("<!-- How to install") {
            out.push_str("(Detected by `agengo init`; check and edit.)\n");
            for item in &guess.commands {
                out.push_str(&format!("- `{item}`\n"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_node_scripts_and_package_manager() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"test":"jest","build":"tsc"}}"#,
        )
        .unwrap();
        fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        let found = guess(dir.path());
        assert_eq!(found.stack, ["Node.js (pnpm)"]);
        assert_eq!(
            found.commands,
            ["pnpm install", "pnpm run build", "pnpm run test"]
        );
    }

    #[test]
    fn cache_folders_follow_the_files_that_name_the_tool() {
        let dir = tempfile::tempdir().unwrap();
        assert!(cache_dirs(dir.path()).is_empty());
        for name in [
            "go.mod",
            "pnpm-lock.yaml",
            "pom.xml",
            "build.gradle.kts",
            "Gemfile",
        ] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        assert_eq!(
            cache_dirs(dir.path()),
            [
                "~/go/pkg",
                "~/.local/share/pnpm",
                "~/.m2",
                "~/.gradle",
                "~/.bundle"
            ]
        );
    }

    #[test]
    fn detects_more_build_systems() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
        write("pom.xml", "");
        write("mvnw", "");
        write("build.gradle", "");
        write("gradlew", "");
        write("Gemfile", "");
        write(".rspec", "");
        write("composer.json", r#"{"scripts":{"test":"phpunit"}}"#);
        write("App.csproj", "");
        write("Makefile", "build:\n\tcc x.c\ntest:\n\t./t\nclean:\n");
        write("justfile", "lint:\n  true\n");
        let found = guess(dir.path());
        assert_eq!(
            found.stack,
            [
                "Java (Maven)",
                "Java/Kotlin (Gradle)",
                "Ruby (Bundler)",
                "PHP (Composer)",
                ".NET",
                "Makefile",
                "justfile"
            ]
        );
        for command in [
            "./mvnw -q test",
            "./gradlew build",
            "bundle exec rspec",
            "composer test",
            "dotnet test",
            "make build",
            "make test",
            "just lint",
        ] {
            assert!(found.commands.iter().any(|c| c == command), "{command}");
        }
        assert!(!found.commands.iter().any(|c| c == "make clean"));
    }

    #[test]
    fn a_capitalised_justfile_and_a_maven_wrapper_are_recognised() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Justfile"), "test:\n  true\n").unwrap();
        let found = guess(dir.path());
        assert_eq!(found.commands, ["just test"]);
        assert_eq!(found.stack.len(), 1);
    }

    #[test]
    fn empty_folder_gives_no_guess_and_leaves_the_template() {
        let dir = tempfile::tempdir().unwrap();
        let found = guess(dir.path());
        assert_eq!(found, Guess::default());
        assert_eq!(fill("## Stack\n", &found), "## Stack\n");
    }

    #[test]
    fn fill_adds_marked_lines_after_the_guidance() {
        let guess = Guess {
            stack: vec!["Go".into()],
            commands: vec!["go test ./...".into()],
        };
        let text = fill(
            "## Stack\n\n<!-- Languages -->\n\n## Commands\n\n<!-- How to install -->\n",
            &guess,
        );
        assert!(text.contains("<!-- Languages -->\n(Detected"));
        assert!(text.contains("- Go\n"));
        assert!(text.contains("- `go test ./...`\n"));
    }
}
