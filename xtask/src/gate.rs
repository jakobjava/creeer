//! The tests of `cargo xtask fast`: built once in release, then run crate beside crate.
//!
//! `cargo test --workspace` runs one crate's tests after another's and stops at the first crate
//! with a failure, so the crates after it are never tested and their failures go unseen. Here
//! every test runs whatever fails, and every failure is named at the end. The server's tests
//! take longer than all the others' together: they run beside them.
//!
//! The wall-clock tests (`tick_budget` in their names) are left out of that, and run after it
//! one at a time with nothing beside them: a busy machine must not decide their verdict.

use std::env;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

/// In the name of every test that asserts wall-clock time against the tick's budget.
const TIMED: &str = "tick_budget";

/// One crate's built tests.
struct Tests {
    /// The crate, and `(bin)` for a program's own tests.
    name: String,
    exe: PathBuf,
    /// The crate's directory: `cargo test` runs its tests in it.
    dir: PathBuf,
}

/// Builds and runs every unit test, the libraries' and the programs'. Whether all passed.
pub fn tests() -> bool {
    let start = Instant::now();
    println!("==> tests: building (release)");
    let Some(built) = build() else {
        eprintln!("the tests do not build");
        return false;
    };
    println!("    built in {:.0} s", start.elapsed().as_secs_f64());

    println!("==> tests: all but {TIMED}, crate beside crate");
    let start = Instant::now();
    let (server, others): (Vec<_>, Vec<_>) =
        (built.iter()).partition(|t| t.name.starts_with("creeer_server"));
    let args = ["--skip", TIMED];
    let mut failed = std::thread::scope(|scope| {
        let server = scope.spawn(|| run_each(&server, &args));
        let mut failed = run_each(&others, &args);
        failed.extend(server.join().expect("the server's tests' thread"));
        failed
    });
    println!("    ran in {:.0} s", start.elapsed().as_secs_f64());

    println!("==> tests: {TIMED}, one at a time");
    let start = Instant::now();
    failed.extend(run_each(
        &built.iter().collect::<Vec<_>>(),
        &[TIMED, "--test-threads=1"],
    ));
    println!("    ran in {:.0} s", start.elapsed().as_secs_f64());

    if !failed.is_empty() {
        eprintln!("\nfailed ({}):", failed.len());
        for test in &failed {
            eprintln!("    {test}");
        }
    }
    failed.is_empty()
}

/// Builds the tests and asks cargo where they are. `None` when they do not build.
fn build() -> Option<Vec<Tests>> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let out = Command::new(cargo)
        .args(["test", "--workspace", "--release", "--lib", "--bins"])
        .args(["--no-run", "--message-format=json-render-diagnostics"])
        .stderr(Stdio::inherit())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let tests: Vec<Tests> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(built_tests)
        .collect();
    // None found is a change in cargo's messages, never a pass.
    (!tests.is_empty()).then_some(tests)
}

/// The tests one of cargo's JSON messages tells of, if it is about a test program.
fn built_tests(line: &str) -> Option<Tests> {
    let message: serde_json::Value = serde_json::from_str(line).ok()?;
    if message["reason"] != "compiler-artifact" || message["profile"]["test"] != true {
        return None;
    }
    let exe = PathBuf::from(message["executable"].as_str()?);
    let manifest = PathBuf::from(message["manifest_path"].as_str()?);
    let mut name = message["target"]["name"].as_str()?.to_owned();
    if message["target"]["kind"][0] == "bin" {
        name.push_str(" (bin)");
    }
    Some(Tests {
        name,
        exe,
        dir: manifest.parent()?.to_owned(),
    })
}

/// Runs these crates' tests one crate after another; returns the failures' names.
fn run_each(tests: &[&Tests], args: &[&str]) -> Vec<String> {
    tests.iter().flat_map(|t| run(t, args)).collect()
}

/// Runs one crate's tests, prints their result (and all they said, if any failed), and returns
/// the failures' names.
fn run(tests: &Tests, args: &[&str]) -> Vec<String> {
    let start = Instant::now();
    let out = Command::new(&tests.exe)
        .args(args)
        .current_dir(&tests.dir)
        .env("CARGO_MANIFEST_DIR", &tests.dir)
        .output();
    let out = match out {
        Ok(out) => out,
        Err(err) => return vec![format!("{}: did not start: {err}", tests.name)],
    };
    let said = String::from_utf8_lossy(&out.stdout);
    let result = said.lines().rfind(|l| l.starts_with("test result:"));
    println!(
        "    {:<24} {:>6.1} s  {}",
        tests.name,
        start.elapsed().as_secs_f64(),
        result.unwrap_or("no result")
    );
    if out.status.success() && result.is_some() {
        return Vec::new();
    }
    print!("{said}");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    let named = failures(&said);
    if named.is_empty() {
        // Ended without a verdict: a crash, an abort, a stack overflow.
        return vec![format!("{}: ended with {}", tests.name, out.status)];
    }
    named
        .into_iter()
        .map(|test| format!("{}::{test}", tests.name))
        .collect()
}

/// The tests that failed, by their lines `test <name> ... FAILED`.
fn failures(said: &str) -> Vec<&str> {
    said.lines()
        .filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
        .map(|name| name.trim_end_matches(" - should panic"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_program_is_told_from_cargos_other_messages() {
        let test = r#"{"reason":"compiler-artifact","manifest_path":"/w/crates/a/Cargo.toml",
            "target":{"kind":["bin"],"name":"a"},"profile":{"test":true},"executable":"/w/t/a-1"}"#;
        let found = built_tests(test).expect("a test program");
        assert_eq!(found.name, "a (bin)");
        assert_eq!(found.dir, PathBuf::from("/w/crates/a"));
        assert!(built_tests(&test.replace("true", "false")).is_none());
        assert!(built_tests(r#"{"reason":"build-finished","success":true}"#).is_none());
    }

    #[test]
    fn failures_are_named() {
        let said = "test a::b ... ok\ntest a::c ... FAILED\ntest a::d - should panic ... FAILED\n\
                    test e ... ignored\ntest result: FAILED. 1 passed; 2 failed";
        assert_eq!(failures(said), ["a::c", "a::d"]);
    }
}
