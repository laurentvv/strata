//! Audit of the repository: the rules the project lives by, checked with the tests so that none is
//! forgotten. Every test only reads the files of the working tree: nothing is built, run or written,
//! and a finding never quotes a secret, only where it is.

use std::path::Path;
use std::sync::OnceLock;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The text files of the working tree, as `(relative path, text)`, without the build output and the
/// local state of the agents.
fn text_files() -> &'static Vec<(String, String)> {
    static FILES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut out = Vec::new();
        let mut stack = vec![repo().to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if !matches!(name.as_str(), ".git" | "target" | ".agent" | ".agents" | ".zcode" | "scratch" | "node_modules") {
                        stack.push(p);
                    }
                } else if e.metadata().is_ok_and(|m| m.len() < 4 << 20) {
                    // A binary file (an icon, a screenshot) is not valid UTF-8 and is skipped.
                    if let Ok(text) = String::from_utf8(std::fs::read(&p).unwrap()) {
                        let rel = p.strip_prefix(repo()).unwrap().display().to_string().replace('\\', "/");
                        out.push((rel, text.replace("\r\n", "\n")));
                    }
                }
            }
        }
        out.sort();
        out
    })
}

/// `file:line: why`, for every line of every text file where `faulty` holds.
fn findings(faulty: impl Fn(&str, &str) -> Option<String>) -> Vec<String> {
    let faulty = &faulty;
    text_files()
        .iter()
        .flat_map(|(file, text)| text.lines().enumerate().filter_map(move |(i, line)| faulty(line, file).map(|why| format!("{}:{}: {why}", file, i + 1))))
        .collect()
}

/// The lines of a source file before its test module (tests may break the rules on purpose).
fn production(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let is_test_attr = |l: &str| l.trim_start().starts_with("#[cfg(") && l.contains("test");
    let cut = lines
        .windows(2)
        .position(|w| is_test_attr(w[0]) && (w[0].contains("mod ") && w[0].contains('{') || w[1].trim_start().starts_with("mod ")))
        .unwrap_or(lines.len());
    lines[..cut].to_vec()
}

fn source(path: &str) -> String {
    text_files().iter().find(|(f, _)| f == path).unwrap_or_else(|| panic!("{path} is missing")).1.clone()
}

/// A secret gives itself away by its shape: a private key header, or a known prefix followed by a long
/// enough run of token characters (GitHub, AWS, Slack, Stripe, Google).
#[test]
fn no_secret_is_in_the_repository() {
    const TOKENS: &[(&str, usize)] = &[("ghp_", 36), ("gho_", 36), ("ghu_", 36), ("ghs_", 36), ("ghr_", 36), ("github_pat_", 22), ("AKIA", 16), ("xoxb-", 20), ("xoxp-", 20), ("xoxa-", 20), ("sk_live_", 24), ("AIza", 35)];
    let found = findings(|line, file| {
        if file == "tests/audit.rs" {
            return None; // the shapes this rule searches for
        }
        if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY") {
            return Some("a private key header".to_string());
        }
        TOKENS.iter().find_map(|(prefix, least)| {
            let mut hit = None;
            let mut rest = line;
            while let Some(i) = rest.find(prefix) {
                let run = rest[i + prefix.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/')).count();
                if run >= *least {
                    hit = Some(format!("a token that starts with {prefix}"));
                }
                rest = &rest[i + prefix.len()..];
            }
            hit
        })
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// Neither a path that names a user nor an e-mail address: bug reports, examples and fixtures use
/// placeholders. A new placeholder is added here on purpose.
#[test]
fn no_personal_path_or_e_mail_is_in_the_repository() {
    /// Fake user names the tests and the documentation are allowed to use.
    const PLACEHOLDERS: &[&str] = &["me", "<name>", "old.txt", "f.bin"];
    let personal_path = |line: &str| {
        let hits: Vec<(&str, usize)> = [r"\Users\", "/Users/", "/home/"].iter().filter_map(|root| line.find(root).map(|i| (*root, i))).collect();
        hits.into_iter().find_map(|(root, i)| {
            let name: String = line[i + root.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '<' | '>')).collect();
            (!name.is_empty() && !PLACEHOLDERS.contains(&name.as_str())).then(|| format!("a user folder after {root}"))
        })
    };
    let e_mail = |line: &str| {
        let at = |i: usize| line[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c)) && line[i + 1..].starts_with(|c: char| c.is_ascii_alphanumeric());
        let domain = |i: usize| line[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).collect::<String>();
        (0..line.len()).filter(|&i| line.as_bytes().get(i) == Some(&b'@') && at(i)).any(|i| domain(i + 1).contains('.')).then(|| "an e-mail address".to_string())
    };
    let found = findings(|line, file| {
        if file == "tests/audit.rs" {
            return None; // the patterns of this rule
        }
        personal_path(line).or_else(|| e_mail(line))
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// The owner's rule: no CI on GitHub's infrastructure (billing); checks and builds run locally.
#[test]
fn no_github_actions_workflow() {
    let workflows = repo().join(".github").join("workflows");
    assert!(!workflows.exists(), ".github/workflows must not come back: {}", std::fs::read_dir(&workflows).map(|d| d.count()).unwrap_or(0));
}

/// Everything Strata depends on is a release of crates.io, and the lock file knows the version of the
/// program (a bump of `Cargo.toml` without `Cargo.lock` would ship a wrong version number).
#[test]
fn the_lockfile_agrees_with_the_manifest_and_crates_io() {
    let manifest = source("Cargo.toml");
    let (name, version) = package_version(&manifest);
    assert_eq!(name, "strata");
    let lock = source("Cargo.lock");
    let own = lock.split("[[package]]").find(|b| b.contains(&format!("\nname = \"{name}\"\n"))).expect("the program is in its own lock file");
    assert!(own.contains(&format!("version = \"{version}\"\n")), "Cargo.lock does not hold {name} {version}");
    assert!(!own.contains("source ="), "the program is not fetched from anywhere");
    let sources: Vec<&str> = lock.lines().map(str::trim).filter(|l| l.starts_with("source = ")).collect();
    assert!(sources.len() > 100, "the dependencies are locked ({})", sources.len());
    let elsewhere: Vec<&str> = sources.iter().copied().filter(|s| *s != "source = \"registry+https://github.com/rust-lang/crates.io-index\"").collect();
    assert!(elsewhere.is_empty(), "dependencies from somewhere else than crates.io: {elsewhere:?}");
    for key in ["git = ", "path = "] {
        assert!(!manifest.contains(key), "Cargo.toml declares a {key}dependency");
    }
}

/// `name` and `version` of the `[package]` section of a manifest.
fn package_version(manifest: &str) -> (String, String) {
    let section = manifest.split("[package]").nth(1).unwrap();
    let field = |key: &str| section.lines().map(str::trim).find_map(|l| l.strip_prefix(key).and_then(|v| v.trim().strip_prefix('"').and_then(|v| v.strip_suffix('"')))).unwrap().to_string();
    (field("name ="), field("version ="))
}

/// What the program does to memory stays reviewable at a glance: no mutable statics, no transmutes,
/// nothing forgotten or read uninitialised, and no cleartext address.
#[test]
fn the_program_holds_no_memory_hazard_and_no_cleartext_address() {
    const HAZARDS: &[&str] = &["static mut", "transmute", "mem::forget", "Box::leak", "mem::uninitialized", ".assume_init(", "\"http://"];
    let sources: Vec<(String, String)> = text_files().iter().filter(|(f, _)| f.starts_with("src/") && f.ends_with(".rs")).cloned().collect();
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(file, text)| production(text).into_iter().filter(|l| !l.trim_start().starts_with("//")).filter_map(move |l| HAZARDS.iter().find(|h| l.contains(*h)).map(|h| format!("{file}: {h}"))))
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

/// The installer, the winget manifests and the update check name the same program on GitHub, and the
/// README installs it by the identifier winget knows.
#[test]
fn the_release_artifacts_agree() {
    let update = source("src/update.rs");
    let repo_name = update.split("pub const REPO: &str = \"").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert!(repo_name.contains('/') && !repo_name.contains(' '), "{repo_name}");
    let (owner, _) = repo_name.split_once('/').unwrap();
    let manifests = ["installer/winget/LaurentVolff.Strata.yaml", "installer/winget/LaurentVolff.Strata.installer.yaml", "installer/winget/LaurentVolff.Strata.locale.en-US.yaml"];
    let msi = format!("https://github.com/{repo_name}/releases/download/v<VERSION>/strata-v<VERSION>-windows-x64.msi");
    let mut found = Vec::new();
    for m in manifests {
        let text = source(m);
        for (what, expected) in [("PackageIdentifier: ", "LaurentVolff.Strata"), ("PackageVersion: ", "<VERSION>"), ("ManifestVersion: ", "1.6.0")] {
            if !text.lines().any(|l| l.trim() == format!("{what}{expected}")) {
                found.push(format!("{m}: no `{what}{expected}`"));
            }
        }
        if m.ends_with(".installer.yaml") && !text.contains(&msi) {
            found.push(format!("{m}: the installer address is not `{msi}`"));
        }
        // The winget-pkgs validator refuses an update that drops a property the published version
        // carried: wingetcreate lost the ReleaseNotes of 0.2.0 that way, so the template carries it.
        if m.ends_with(".locale.en-US.yaml") {
            if !text.lines().any(|l| l.trim_start().starts_with("ReleaseNotes:")) {
                found.push(format!("{m}: no `ReleaseNotes`"));
            }
            if !text.contains(&format!("ReleaseNotesUrl: https://github.com/{repo_name}/releases/tag/v<VERSION>")) {
                found.push(format!("{m}: no `ReleaseNotesUrl` at the tag of the version"));
            }
        }
        for line in text.lines().filter(|l| l.contains("github.com/")) {
            // What follows the host: the owner alone (the publisher page) or the repository.
            let address = line.split("github.com/").nth(1).unwrap_or("").trim_end();
            let named = address == owner || address.starts_with(&repo_name);
            if !named {
                found.push(format!("{m}: another repository: {line}"));
            }
        }
    }
    let wxs = source("installer/strata.wxs");
    for expected in [format!("Manufacturer=\"{owner}\""), format!("Value=\"https://github.com/{repo_name}\""), "Name=\"Strata\"".to_string(), "Version=\"$(Version)\"".to_string()] {
        if !wxs.contains(&expected) {
            found.push(format!("installer/strata.wxs: no {expected}"));
        }
    }
    if !source("README.md").contains("winget install --id LaurentVolff.Strata") {
        found.push("README.md: the winget identifier is not the one of the manifests".into());
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Every keyboard shortcut of `spec.rs` is in the README table (a range "Ctrl+1 to Ctrl+4" covers digits).
#[test]
fn the_readme_lists_every_keyboard_shortcut() {
    let spec = source("src/spec.rs");
    let table = spec.split("pub fn shortcuts()").nth(1).unwrap().split("\n    ]").next().unwrap();
    let readme = source("README.md");
    let mut missing = Vec::new();
    for line in table.lines().filter(|l| l.contains("(sc(")) {
        let (mods, key) = line.split_once("(sc(").unwrap().1.split_once(", Key::").unwrap();
        let key = key.split(')').next().unwrap();
        let key = key.strip_prefix("Num").unwrap_or(key);
        let key = key.strip_prefix("Arrow").unwrap_or(key);
        let mut text: Vec<&str> = Vec::new();
        if mods.contains("CTRL") {
            text.push("Ctrl");
        }
        if mods.contains("SHIFT") {
            text.push("Shift");
        }
        if mods.contains("ALT") {
            text.push("Alt");
        }
        text.push(key);
        let shortcut = text.join("+");
        let listed = readme.contains(&shortcut) || (mods == "CTRL" && key.len() == 1 && key.as_bytes()[0].is_ascii_digit() && readme.contains("Ctrl+1 to Ctrl+4"));
        if !listed {
            missing.push(shortcut);
        }
    }
    assert!(missing.is_empty(), "shortcuts of src/spec.rs the README does not list: {missing:#?}");
}
