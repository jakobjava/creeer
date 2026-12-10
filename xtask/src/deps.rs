//! Dependency-direction check (LAWS.md law 12: "the simulation crates know nothing of the
//! client or server").
//!
//! The simulation crates — creeer_sim, creeer_physics (the solver crate), creeer_building,
//! creeer_terrain, creeer_materials and creeer_math — must not depend on the client, the
//! server, or their presentation and transport crates (creeer_client, creeer_render,
//! creeer_ui, creeer_audio, creeer_net, creeer_server).
//!
//! The graph comes from `cargo metadata --format-version 1 --no-deps`: cargo's own
//! resolution, so every dependency is seen under its real package name with its kind
//! (normal/dev/build) and target, however the manifest spelled it — renamed tables
//! (`alias = { package = "creeer_net" }`), dotted dep tables, and target-prefixed tables
//! (`[target.'cfg(windows)'.dependencies.creeer_ui]`) all resolve before we look. A
//! hand-rolled manifest-text parser missed the last two shapes (REVIEW.md blockers 1–2);
//! the resolved graph cannot miss a spelling, because cargo itself parsed it.

use serde::Deserialize;
use std::process::{Command, ExitCode};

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

/// The parts of `cargo metadata` output the check reads. `name` on a dependency is always
/// the real package name (a rename is carried separately in `rename`), and `target` holds
/// the cfg expression for target-specific dependencies.
#[derive(Debug, Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Debug, Deserialize)]
struct Package {
    name: String,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Deserialize)]
struct Dependency {
    name: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    rename: Option<String>,
    #[serde(default)]
    target: Option<String>,
}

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
    match metadata() {
        Ok(meta) => report(&violations(&meta.packages)),
        Err(e) => {
            eprintln!("dependency direction: {e}");
            false
        }
    }
}

fn report(problems: &[String]) -> bool {
    for p in problems {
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

/// Runs the same cargo binary that invoked us, so the pinned toolchain resolves the graph.
fn metadata() -> Result<Metadata, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let out = Command::new(&cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| format!("running `{cargo} metadata`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`cargo metadata` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("parsing `cargo metadata` output: {e}"))
}

/// One line per forbidden edge from a simulation crate, with its kind and target.
fn violations(packages: &[Package]) -> Vec<String> {
    let mut out = Vec::new();
    for package in packages {
        if !SIM_CRATES.contains(&package.name.as_str()) {
            continue;
        }
        for dep in &package.dependencies {
            if !FORBIDDEN.contains(&dep.name.as_str()) {
                continue;
            }
            let kind = dep.kind.as_deref().unwrap_or("normal");
            let target = dep
                .target
                .as_deref()
                .map_or_else(String::new, |t| format!(", target {t}"));
            let alias = dep
                .rename
                .as_deref()
                .map_or_else(String::new, |r| format!(" (as {r})"));
            out.push(format!(
                "{} depends on {}{} ({kind}{target})",
                package.name, dep.name, alias
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(name: &str) -> Dependency {
        Dependency {
            name: name.to_owned(),
            kind: None,
            rename: None,
            target: None,
        }
    }

    fn pkg(name: &str, dependencies: Vec<Dependency>) -> Package {
        Package {
            name: name.to_owned(),
            dependencies,
        }
    }

    #[test]
    fn target_prefixed_dependencies_are_flagged() {
        // `[target.'cfg(windows)'.dependencies.creeer_ui]` in a manifest reaches the graph
        // as this entry: real name, kind normal, target set (REVIEW.md blocker 1).
        let ui = Dependency {
            kind: None,
            rename: None,
            target: Some("cfg(windows)".to_owned()),
            ..dep("creeer_ui")
        };
        let packages = vec![pkg("creeer_terrain", vec![ui])];
        assert_eq!(
            violations(&packages),
            ["creeer_terrain depends on creeer_ui (normal, target cfg(windows))"]
        );
    }

    #[test]
    fn renamed_dependencies_are_flagged_by_their_real_name() {
        // `[dependencies.net_alias]` with `package = "creeer_net"` (REVIEW.md blocker 2):
        // cargo reports the real name plus the alias it was declared under.
        let net = Dependency {
            rename: Some("net_alias".to_owned()),
            ..dep("creeer_net")
        };
        let packages = vec![pkg("creeer_math", vec![net])];
        assert_eq!(
            violations(&packages),
            ["creeer_math depends on creeer_net (as net_alias) (normal)"]
        );
    }

    #[test]
    fn dev_and_build_kinds_count_and_other_crates_are_free() {
        let mut dev = dep("creeer_client");
        dev.kind = Some("dev".to_owned());
        let mut build = dep("creeer_server");
        build.kind = Some("build".to_owned());
        let packages = vec![
            pkg("creeer_physics", vec![dev, build, dep("creeer_math")]),
            // The client may depend on the server and the presentation crates: not our law.
            pkg(
                "creeer_client",
                vec![dep("creeer_server"), dep("creeer_render")],
            ),
            pkg("creeer_math", vec![dep("libm")]),
        ];
        assert_eq!(
            violations(&packages),
            [
                "creeer_physics depends on creeer_client (dev)",
                "creeer_physics depends on creeer_server (build)",
            ]
        );
    }

    #[test]
    fn parses_real_cargo_metadata_output() {
        // A trimmed but shape-faithful `cargo metadata --format-version 1 --no-deps`
        // document: a renamed target-specific dev dependency, and a clean crate.
        let json = r#"{
            "packages": [
                {
                    "name": "creeer_sim",
                    "version": "0.0.1",
                    "id": "path+file:///repo/crates/creeer_sim#0.0.1",
                    "dependencies": [
                        {"name": "creeer_math", "source": null, "req": "*", "kind": null,
                         "rename": null, "optional": false, "uses_default_features": true,
                         "features": [], "target": null, "registry": null},
                        {"name": "creeer_net", "source": null, "req": "*", "kind": "dev",
                         "rename": "net_alias", "optional": false, "uses_default_features": true,
                         "features": [], "target": "cfg(windows)", "registry": null}
                    ]
                },
                {
                    "name": "creeer_math",
                    "version": "0.0.1",
                    "id": "path+file:///repo/crates/creeer_math#0.0.1",
                    "dependencies": []
                }
            ],
            "workspace_members": [],
            "resolve": null,
            "target_directory": "/repo/target",
            "workspace_root": "/repo"
        }"#;
        let meta: Metadata = serde_json::from_str(json).unwrap();
        assert_eq!(
            violations(&meta.packages),
            ["creeer_sim depends on creeer_net (as net_alias) (dev, target cfg(windows))"]
        );
    }

    #[test]
    fn a_clean_graph_has_no_violations() {
        let packages = vec![
            pkg("creeer_sim", vec![dep("creeer_physics"), dep("rayon")]),
            pkg("creeer_terrain", vec![dep("creeer_materials")]),
        ];
        assert!(violations(&packages).is_empty());
    }
}
