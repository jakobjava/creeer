//! Banned-words check (LAWS.md law 7): activity words must not appear as code identifiers in
//! the simulation and server crates.
//!
//! The words are names for outcomes ("felling", "limbing", "bucking", "knapping" and their
//! kin: see the list below). A person may say them in comments, strings and data files and
//! those are allowed; an *identifier* (a function, type, field, variant or variable name, in
//! any of its word parts, so `fell_tree` and `Felling` count) would turn an outcome into a
//! mode of the code, which law 7 forbids.
//!
//! Existing debt is listed in `xtask/banned-words-allowlist.txt` (one `path:identifier` per
//! line): every entry there is a name to delete in wave 3, and the check fails on a new
//! identifier or on a stale entry, so the list can only shrink.
//!
//! Matching is by word part, with the ordinary English inflections of each banned verb
//! (doubled consonant: "knapping", "chopped"; dropped 'e': "carving", "riving"). A banned
//! stem of 5+ letters also matches as a prefix (`lumberjack`); shorter stems do not, so
//! innocent words that merely start alike (`fellow`, `bucket`, `river`) are not flagged:
//! `river` is geography, not the verb `rive`, and is excepted by name below.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

mod scan;
use scan::scan_source;

#[cfg(test)]
mod tests;

/// The crates law 7 covers: the simulation and the server (brief: creeer_sim, creeer_server,
/// creeer_physics, creeer_building).
const CRATES: [&str; 4] = [
    "creeer_sim",
    "creeer_server",
    "creeer_physics",
    "creeer_building",
];

/// The allowlist of today's debt, one `path:identifier` per line.
const ALLOWLIST: &str = "xtask/banned-words-allowlist.txt";

/// Activity words banned as identifier parts (LAWS.md law 7's examples, the brief's list).
const BANNED: [&str; 10] = [
    "fell", "buck", "limb", "knap", "lumber", "carve", "chop", "rive", "quarry", "debark",
];

/// Word parts that start with a banned stem but are not the activity: a river is not a riving.
const EXCEPTIONS: [&str; 2] = ["river", "rivers"];

/// One `path:identifier` hit.
type Hit = (String, String);

/// `cargo xtask banned-words [--list]`: `--list` prints every hit in allowlist format (how
/// the allowlist was generated and audited); without it, the check itself.
pub fn task(args: &[&str]) -> ExitCode {
    match args {
        [] => {
            if check() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        [arg] if *arg == "--list" => match scan_repo() {
            Ok(hits) => {
                for (path, ident) in &hits {
                    println!("{path}:{ident}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("banned-words: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: cargo xtask banned-words [--list]");
            ExitCode::FAILURE
        }
    }
}

/// The check wired into `fast` and `ci`: true if no new identifier and no stale debt.
pub fn check() -> bool {
    let hits = match scan_repo() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("banned words: {e}");
            return false;
        }
    };
    let allowlist = match read_allowlist(Path::new(ALLOWLIST)) {
        Ok(a) => a,
        Err(errors) => {
            for e in &errors {
                eprintln!("banned words: {ALLOWLIST}: {e}");
            }
            return false;
        }
    };
    let new: Vec<&Hit> = hits.difference(&allowlist).collect();
    let stale: Vec<&Hit> = allowlist.difference(&hits).collect();
    for (path, ident) in &new {
        println!("{path}:{ident}");
    }
    if !new.is_empty() {
        eprintln!(
            "banned words: {} new banned identifier(s) above (LAWS.md law 7): rename the \
             code to what it touches, in physical words; only pre-existing debt may sit in \
             {ALLOWLIST}",
            new.len()
        );
    }
    for (path, ident) in &stale {
        println!("{path}:{ident}");
    }
    if !stale.is_empty() {
        eprintln!(
            "banned words: {} stale allowlist entr(ies) above: the name is gone, delete \
             its line from {ALLOWLIST}",
            stale.len()
        );
    }
    if new.is_empty() && stale.is_empty() {
        println!(
            "banned words: ok ({} pre-existing entr(ies) allowlisted as wave-3 debt)",
            allowlist.len()
        );
        true
    } else {
        false
    }
}

/// Every banned identifier in the covered crates: `(repo-relative path, identifier)`.
fn scan_repo() -> Result<BTreeSet<Hit>, String> {
    let mut hits = BTreeSet::new();
    for krate in CRATES {
        let root = Path::new("crates").join(krate);
        let mut files = Vec::new();
        collect(&root, &mut files);
        files.sort();
        for path in files {
            let rel = format!("crates/{krate}/{}", rel_under(&root, &path));
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            for (ident, banned) in scan_source(&text) {
                if banned {
                    hits.insert((rel.clone(), ident));
                }
            }
        }
    }
    Ok(hits)
}

/// `path` under `root`, with forward slashes on every platform.
fn rel_under(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Parses the allowlist: blank lines and `#` comments are skipped, every other line is
/// `path:identifier`. Returns one error per malformed or duplicated line.
fn read_allowlist(path: &Path) -> Result<BTreeSet<Hit>, Vec<String>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| vec![format!("cannot read {}: {e}", path.display())])?;
    parse_allowlist(&text)
}

fn parse_allowlist(text: &str) -> Result<BTreeSet<Hit>, Vec<String>> {
    let mut out = BTreeSet::new();
    let mut errors = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.rsplit_once(':') {
            Some((p, ident)) if !p.is_empty() && !ident.is_empty() && !ident.contains('/') => {
                if !out.insert((p.to_owned(), ident.to_owned())) {
                    errors.push(format!("line {}: duplicate entry {line:?}", n + 1));
                }
            }
            _ => errors.push(format!(
                "line {}: expected `path:identifier`, got {line:?}",
                n + 1
            )),
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// Splits an identifier into lower-case word parts: on `_` and digit boundaries, and on
/// camel-case humps (`FellingTree` → `felling`, `tree`; `URLValue` → `url`, `value`).
/// Pure-digit parts are dropped.
fn split_parts(ident: &str) -> Vec<String> {
    let chars: Vec<char> = ident.chars().collect();
    let mut parts = Vec::new();
    let mut cur = String::new();
    let boundary = |i: usize| {
        let (prev, at) = (chars[i - 1], chars[i]);
        let next = chars.get(i + 1).copied();
        (prev.is_lowercase() || prev.is_ascii_digit()) && at.is_uppercase()
            || prev.is_uppercase() && at.is_uppercase() && next.is_some_and(char::is_lowercase)
            || prev.is_alphabetic() && at.is_ascii_digit()
            || prev.is_ascii_digit() && at.is_alphabetic()
    };
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || !c.is_alphanumeric() {
            if !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if !cur.is_empty() && boundary(i) {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
        .into_iter()
        .map(|p| p.to_lowercase())
        .filter(|p| p.chars().all(|c| c.is_alphabetic()))
        .collect()
}

/// Is this lower-case word part a banned activity word, inflected or compounded?
fn word_is_banned(part: &str) -> bool {
    if EXCEPTIONS.contains(&part) {
        return false;
    }
    if BANNED.contains(&part) {
        return true;
    }
    // Longer stems as a prefix of a compound (`lumberjack`): `fell` in `fellow` must not count.
    if BANNED.iter().any(|b| b.len() >= 5 && part.starts_with(b)) {
        return true;
    }
    // Ordinary inflections: -ing/-ed (with doubled consonant or dropped 'e'), -s/-es, -er(s),
    // and the old past participle -en of `rive`.
    let mut stems: Vec<String> = Vec::new();
    for suf in ["ing", "edly", "ed", "ies", "es", "ers", "er", "en", "s"] {
        let Some(stem) = part.strip_suffix(suf) else {
            continue;
        };
        if stem.len() < 2 {
            continue;
        }
        stems.push(stem.to_owned());
        if let Some(without_i) = stem.strip_suffix('i') {
            // quarried → quarri → quarry; quarries → quarr(y) by the ies rule below.
            stems.push(format!("{without_i}y"));
        }
        if suf == "ies" {
            stems.push(format!("{stem}y"));
        }
        if matches!(suf, "ing" | "ed" | "es" | "en") {
            stems.push(format!("{stem}e")); // carving → carve, riven → rive
        }
        // Doubled consonant before the suffix: knapping → knapp → knap, chopped → chop.
        let mut cs: Vec<char> = stem.chars().collect();
        if cs.len() >= 3
            && cs[cs.len() - 1] == cs[cs.len() - 2]
            && !matches!(cs[cs.len() - 1], 'a' | 'e' | 'i' | 'o' | 'u')
        {
            cs.pop();
            let dropped: String = cs.into_iter().collect();
            stems.push(dropped.clone());
            stems.push(format!("{dropped}e"));
        }
    }
    stems.iter().any(|s| BANNED.contains(&s.as_str()))
}
