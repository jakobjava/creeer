//! Dependency-direction check (LAWS.md law 12: "the simulation crates know nothing of the
//! client or server").
//!
//! The simulation crates — creeer_sim, creeer_physics (the solver crate), creeer_building,
//! creeer_terrain, creeer_materials and creeer_math — must not depend on the client, the
//! server, or their presentation and transport crates (creeer_client, creeer_render,
//! creeer_ui, creeer_audio, creeer_net, creeer_server), in any dependency table of their
//! `Cargo.toml` (normal, dev, build, or target-specific). Reading the manifests directly
//! keeps this independent of cargo's own resolution.
//!
//! The parser is deliberately small: sections are tracked, dependency names (including a
//! renamed `package = "..."`) collected, comments outside strings stripped. It does not
//! evaluate `cfg` expressions — a target-specific dependency on a forbidden crate still
//! counts, which is the safe direction for a law check.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

/// The simulation crates (creeer_physics is the unified solver crate).
const SIM_CRATES: [&str; 6] = [
    "creeer_sim",
    "creeer_physics",
    "creeer_building",
    "creeer_terrain",
    "creeer_materials",
    "creeer_math",
];

/// What no simulation crate may depend on.
const FORBIDDEN: [&str; 6] = [
    "creeer_server",
    "creeer_client",
    "creeer_render",
    "creeer_ui",
    "creeer_audio",
    "creeer_net",
];

/// `cargo xtask deps`: the check itself.
pub fn task(args: &[&str]) -> ExitCode {
    match args {
        [] if check() => ExitCode::SUCCESS,
        [] => ExitCode::FAILURE,
        _ => {
            eprintln!("usage: cargo xtask deps");
            ExitCode::FAILURE
        }
    }
}

/// True if no simulation crate depends on a forbidden crate.
pub fn check() -> bool {
    let mut tables = Vec::new();
    let mut problems = Vec::new();
    for krate in SIM_CRATES {
        let path = Path::new("crates").join(krate).join("Cargo.toml");
        match std::fs::read_to_string(&path) {
            Ok(text) => tables.push((krate.to_owned(), text)),
            Err(e) => problems.push(format!("{}: cannot read: {e}", path.display())),
        }
    }
    problems.extend(violations(&tables));
    for p in &problems {
        eprintln!("dependency direction: {p}");
    }
    if problems.is_empty() {
        println!(
            "dependency direction: ok ({} simulation crates know nothing of the client, \
             server, render, ui, audio or net crates)",
            SIM_CRATES.len()
        );
        true
    } else {
        eprintln!(
            "dependency direction: {} violation(s) (LAWS.md law 12)",
            problems.len()
        );
        false
    }
}

/// One line per forbidden dependency found in the given manifests.
fn violations(tables: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (krate, text) in tables {
        for dep in dependencies(text) {
            if FORBIDDEN.contains(&dep.as_str()) {
                out.push(format!("{krate} depends on {dep}"));
            }
        }
    }
    out
}

/// The dependency names in one `Cargo.toml` text, renamed packages resolved.
fn dependencies(text: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_deps = false;
    // A dependency whose table spans lines (`dep = {\n workspace = true }` split over
    // lines) is collected when its braces balance.
    let mut pending = String::new();
    for raw in text.lines() {
        let line = strip_comment(raw).trim().to_owned();
        if pending.is_empty() && line.starts_with('[') && line.ends_with(']') {
            let header = line.trim_matches(|c| c == '[' || c == ']');
            in_deps = is_dep_section(header);
            // `[dependencies.creeer_net]`: the dep is in the header itself, and its body
            // lines (`path = ...`) are its fields, not further dependencies.
            if let Some(name) = header_dep(header) {
                deps.insert(name);
                in_deps = false;
            }
            continue;
        }
        if !in_deps {
            continue;
        }
        pending.push_str(&line);
        pending.push(' ');
        if brace_depth(&pending) <= 0 {
            if let Some(name) = dep_name(&pending) {
                deps.insert(name);
            }
            pending.clear();
        }
    }
    deps
}

const DEP_KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Is the section header a dependency table (`[dependencies]`, `[target.'cfg(..)'.dev-dependencies]`, ...)?
fn is_dep_section(header: &str) -> bool {
    let segs = segments(header);
    segs.last()
        .is_some_and(|last| DEP_KINDS.contains(&last.as_str()))
        || segs
            .first()
            .is_some_and(|first| DEP_KINDS.contains(&first.as_str()))
}

/// The dependency named by a dotted header (`[dependencies.creeer_net]`), if any.
fn header_dep(header: &str) -> Option<String> {
    let segs = segments(header);
    if segs.len() >= 2 && DEP_KINDS.contains(&segs[0].as_str()) {
        Some(segs[1].to_owned())
    } else {
        None
    }
}

/// Dotted-header segments, quotes stripped (`target.'cfg(unix)'.dependencies` → 3 segments;
/// the cfg segment keeps its parentheses, which no rule below mistakes for a dep kind).
fn segments(header: &str) -> Vec<String> {
    header
        .split('.')
        .map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The crate name of one dependency entry (`name = ...`, honouring `package = "real"`).
fn dep_name(entry: &str) -> Option<String> {
    let (key, value) = entry.split_once('=')?;
    // `creeer_math.workspace = true` names the dependency in the key's first segment.
    let key = key
        .trim()
        .split('.')
        .next()?
        .trim()
        .trim_matches(|c| c == '"' || c == '\'');
    if key.is_empty() {
        return None;
    }
    // A renamed dependency: `alias = { package = "creeer_net", ... }`.
    let mut rest = value;
    while let Some((_, after)) = rest.split_once("package") {
        let after = after.trim_start();
        if let Some(v) = after.strip_prefix('=') {
            let v = v.trim_start();
            if let Some(name) = quoted(v) {
                return Some(name);
            }
        }
        rest = after;
    }
    Some(key.to_owned())
}

/// The string at the start of `s` (`"..."` or `'...'`), without quotes.
fn quoted(s: &str) -> Option<String> {
    let q = s.chars().next()?;
    if q != '"' && q != '\'' {
        return None;
    }
    let end = s[1..].find(q)?;
    Some(s[1..1 + end].to_owned())
}

/// Net `{` minus `}` outside strings; multiline tables complete at zero.
fn brace_depth(s: &str) -> i32 {
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut prev = '\0';
    for c in s.chars() {
        match quote {
            Some(q) => {
                if c == q && prev != '\\' {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            },
        }
        prev = c;
    }
    depth
}

/// The line up to a `#` comment outside any string.
fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '#' => return &line[..i],
                _ => {}
            },
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_dependency_table_kind() {
        let text = r#"
[package]
name = "demo"

[dependencies]
creeer_math.workspace = true
creeer_sim = { path = "../creeer_sim" }
serde = { version = "1", features = ["derive"] }

[dev-dependencies]
proptest.workspace = true

[target.'cfg(windows)'.dependencies]
creeer_net = { workspace = true }

[build-dependencies]
"creeer_physics" = { workspace = true }

[dependencies.creeer_server]
path = "../creeer_server"

[features]
default = []
"#;
        let deps = dependencies(text);
        for want in [
            "creeer_math",
            "creeer_sim",
            "serde",
            "creeer_net",
            "creeer_physics",
            "creeer_server",
        ] {
            assert!(deps.contains(want), "missing {want}: {deps:?}");
        }
        assert_eq!(deps.len(), 7, "{deps:?}"); // the six above plus proptest
    }

    #[test]
    fn renamed_packages_resolve_to_the_real_crate() {
        let text =
            "[dependencies]\nnet_alias = { package = \"creeer_net\", path = \"../creeer_net\" }\n";
        assert!(dependencies(text).contains("creeer_net"));
    }

    #[test]
    fn multiline_tables_and_comments_do_not_leak() {
        let text = "# creeer_client = { workspace = true }\n[dependencies]\ncreeer_math = {\n    workspace = true, # trailing\n}\n";
        let deps = dependencies(text);
        assert_eq!(deps, BTreeSet::from(["creeer_math".to_owned()]));
    }

    #[test]
    fn violations_name_the_forbidden_edges() {
        let tables = vec![
            (
                "creeer_sim".to_owned(),
                "[dependencies]\ncreeer_math.workspace = true\ncreeer_client.workspace = true\n"
                    .to_owned(),
            ),
            ("creeer_math".to_owned(), "[dependencies]\n".to_owned()),
            (
                "creeer_physics".to_owned(),
                "[dev-dependencies]\ncreeer_net.workspace = true\n".to_owned(),
            ),
        ];
        assert_eq!(
            violations(&tables),
            [
                "creeer_sim depends on creeer_client",
                "creeer_physics depends on creeer_net"
            ]
        );
        // A clean set has none.
        let clean = vec![(
            "creeer_math".to_owned(),
            "[dependencies]\nlibm.workspace = true\n".to_owned(),
        )];
        assert!(violations(&clean).is_empty());
    }
}
