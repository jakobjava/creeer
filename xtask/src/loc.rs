//! Line-count report (LAWS.md law 12): "a branch that grows the line count must say why".
//!
//! `cargo xtask loc` prints the lines of Rust and shader sources per crate. With
//! `--since <ref>` it also shows each crate's count at that git ref and the change, so a
//! reviewer sees at once whether a branch grew the code and where. The diff side comes from
//! `git diff --numstat <ref>` (added minus deleted lines per file, staged and unstaged
//! alike) plus untracked files counted whole; the "now" side is read from the working tree.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Crate name → line count.
type Counts = BTreeMap<String, i64>;

/// `cargo xtask loc [--since <ref>|--since=<ref>]`.
pub fn task(args: &[&str]) -> ExitCode {
    let since = match args {
        [] => None,
        [flag, value] if *flag == "--since" => Some(value.to_string()),
        [arg] if arg.starts_with("--since=") => Some(arg["--since=".len()..].to_string()),
        _ => {
            eprintln!("usage: cargo xtask loc [--since <ref>]");
            return ExitCode::FAILURE;
        }
    };
    let now = current_counts();
    match since {
        None => {
            print_report(&now, None, &Counts::new());
            ExitCode::SUCCESS
        }
        Some(reff) => match delta_since(&reff) {
            Ok(delta) => {
                print_report(&now, Some(&reff), &delta);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("loc: {e}");
                ExitCode::FAILURE
            }
        },
    }
}

fn print_report(now: &Counts, since: Option<&str>, delta: &Counts) {
    let total_now: i64 = now.values().sum();
    if let Some(reff) = since {
        println!("lines of .rs/.wgsl per crate, and the change since {reff}:");
        println!(
            "{:<24} {:>12} {:>12} {:>10}",
            "crate", "now", reff, "change"
        );
        let mut crates: Vec<&String> = now.keys().collect();
        for c in delta.keys() {
            if !crates.contains(&c) {
                crates.push(c);
            }
        }
        crates.sort();
        let mut total_then = 0i64;
        for c in &crates {
            let n = now.get(*c).copied().unwrap_or(0);
            let d = delta.get(*c).copied().unwrap_or(0);
            let then = (n - d).max(0);
            total_then += then;
            println!("{c:<24} {n:>12} {then:>12} {d:>+10}");
        }
        println!(
            "{:<24} {total_now:>12} {total_then:>12} {:>+10}",
            "total",
            total_now - total_then
        );
    } else {
        println!("lines of .rs/.wgsl per crate:");
        println!("{:<24} {:>12}", "crate", "now");
        for (c, n) in now {
            println!("{c:<24} {n:>12}");
        }
        println!("{:<24} {total_now:>12}", "total");
    }
}

/// Lines now, per crate, from the working tree.
fn current_counts() -> Counts {
    let mut counts = Counts::new();
    for root in ["crates", "xtask"] {
        let mut files = Vec::new();
        collect(Path::new(root), &mut files);
        for path in files {
            if let Some(k) = crate_of(&path) {
                let lines = std::fs::read(&path).map_or(0, |bytes| count_lines(&bytes));
                *counts.entry(k).or_insert(0) += lines;
            }
        }
    }
    counts
}

/// Per-crate line change since `reff` (positive = grown), from git.
fn delta_since(reff: &str) -> Result<Counts, String> {
    if !git_ok(&["rev-parse", "--verify", &format!("{reff}^{{commit}}")]) {
        return Err(format!("no such git ref: {reff}"));
    }
    let numstat = git(&["diff", "--numstat", reff, "--", "crates", "xtask"])?;
    let mut delta = parse_numstat(&numstat);
    // Untracked files are invisible to `git diff`: they count whole, as pure growth.
    let untracked = git(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "--",
        "crates",
        "xtask",
    ])?;
    for path in untracked.lines() {
        let path = path.trim();
        if is_source(path)
            && let Some(k) = crate_of(Path::new(path))
        {
            let lines = std::fs::read(path).map_or(0, |bytes| count_lines(&bytes));
            *delta.entry(k).or_insert(0) += lines;
        }
    }
    Ok(delta)
}

/// Lines in a file's bytes: newlines, plus one for a final unterminated line.
fn count_lines(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    // A trailing newline terminates the last line rather than starting a new one.
    i64::try_from(newlines + usize::from(bytes.last() != Some(&b'\n'))).unwrap_or(0)
}

fn is_source(path: &str) -> bool {
    path.ends_with(".rs") || path.ends_with(".wgsl")
}

/// The crate a repo-relative path belongs to (`crates/<name>/...`, or `xtask` itself).
fn crate_of(path: &Path) -> Option<String> {
    let mut segs = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    match segs.next()?.as_str() {
        "crates" => segs.next(),
        "xtask" => Some("xtask".to_owned()),
        _ => None,
    }
}

/// Sums `git diff --numstat` output (added, deleted, path per line) into per-crate deltas.
/// Binary rows (`-`), paths outside the crates, and non-source files under them contribute
/// nothing: only `.rs`/`.wgsl` lines count, exactly as on the working-tree side.
fn parse_numstat(text: &str) -> Counts {
    let mut delta = Counts::new();
    for line in text.lines() {
        let mut cols = line.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) = (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let (Ok(added), Ok(deleted)) = (added.parse::<i64>(), deleted.parse::<i64>()) else {
            continue; // binary file: `- - path`
        };
        let path = rename_target(path.trim());
        if is_source(&path)
            && let Some(k) = crate_of(Path::new(&path))
        {
            *delta.entry(k).or_insert(0) += added - deleted;
        }
    }
    delta
}

/// The new path of a numstat rename (`a/{old.rs => new.rs}`, or `old => new`).
fn rename_target(path: &str) -> String {
    if !path.contains(" => ") {
        return path.to_owned();
    }
    if let (Some(open), Some(arrow)) = (path.find('{'), path.find(" => ")) {
        let head = &path[..open];
        let rest = &path[arrow + 4..];
        let tail = rest.rsplit('}').next().unwrap_or("");
        let new = rest.split('}').next().unwrap_or(rest);
        return format!("{head}{new}{tail}");
    }
    path.rsplit(" => ").next().unwrap_or(path).to_owned()
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs" || e == "wgsl") {
            out.push(path);
        }
    }
}

fn git_ok(args: &[&str]) -> bool {
    Command::new("git")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| format!("running git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_counting_handles_terminators() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"one\n"), 1);
        assert_eq!(count_lines(b"one\ntwo"), 2);
        assert_eq!(count_lines(b"one\ntwo\n"), 2);
        assert_eq!(count_lines(b"\n\n"), 2);
    }

    #[test]
    fn crates_are_named_from_paths() {
        assert_eq!(
            crate_of(Path::new("crates/creeer_sim/src/lib.rs")).as_deref(),
            Some("creeer_sim")
        );
        assert_eq!(
            crate_of(Path::new("xtask/src/main.rs")).as_deref(),
            Some("xtask")
        );
        assert_eq!(crate_of(Path::new("data/pack.ron")), None);
        assert_eq!(
            crate_of(Path::new("crates/creeer_sim")),
            Some("creeer_sim".to_owned())
        );
    }

    #[test]
    fn numstat_sums_per_crate_and_skips_binaries_and_non_sources() {
        let text = "\
10\t3\tcrates/creeer_sim/src/lib.rs\n\
-\t-\tcrates/creeer_sim/assets/model.glb\n\
4\t9\tcrates/creeer_physics/src/lib.rs\n\
2\t0\txtask/src/main.rs\n\
3\t0\tcrates/creeer_art/src/notes.txt\n\
7\t7\tdata/materials/engineering.ron\n";
        let delta = parse_numstat(text);
        assert_eq!(delta.get("creeer_sim"), Some(&7));
        assert_eq!(delta.get("creeer_physics"), Some(&-5));
        assert_eq!(delta.get("xtask"), Some(&2));
        assert_eq!(delta.len(), 3);
    }

    #[test]
    fn rename_targets_resolve_to_the_new_path() {
        assert_eq!(rename_target("crates/a/old.rs"), "crates/a/old.rs");
        assert_eq!(
            rename_target("crates/a/{old.rs => new.rs}"),
            "crates/a/new.rs"
        );
        assert_eq!(
            rename_target("crates/a/dir/{x => y}/f.rs"),
            "crates/a/dir/y/f.rs"
        );
    }
}
