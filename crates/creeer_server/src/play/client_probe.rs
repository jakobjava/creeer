//! Probes of the clients' own work in the play scenes (2026-10-28, the user's "30 ms frames"
//! knapping): where it goes, tick by tick (`cargo test --release -p creeer_server --lib
//! client_work -- --ignored --nocapture`; `--features creeer_physics/profile` for the phases).

use crate::play::Play;
use crate::play::scenes::{scene, terrain};
use std::time::Duration;

/// A scene's slow ticks of the clients' own work (`SCENE`, *toolmaking* if unset; `TICKS`): the
/// physics' phases in the clients' predictions and in the server's tick, and each client's time
/// setting back and replaying, the bodies it predicts and the inputs it replays.
#[test]
#[ignore = "slow: prints each slow tick of the clients' own work"]
fn client_work() {
    let name = std::env::var("SCENE").unwrap_or_else(|_| "toolmaking".into());
    let s = scene(&name).unwrap();
    let mut play = Play::new((s.build)(terrain()), s.name, s.players, &terrain());
    let ticks: u32 = (std::env::var("TICKS").ok())
        .and_then(|t| t.parse().ok())
        .unwrap_or(s.ticks.0);
    let phases = |spent: &[u64; creeer_physics::profile::SLOTS]| {
        (creeer_physics::profile::NAMES.iter())
            .filter(|(s, _)| spent[*s as usize] > 0)
            .map(|(s, n)| format!("{n} {}", spent[*s as usize]))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut replayed = vec![Duration::ZERO; play.players()];
    let mut most = (0.0, 0.0, 0);
    for t in 0..ticks {
        let acts = (s.script)(t, &play);
        let c = play.tick(&acts);
        most = (
            c.ms.max(most.0),
            c.client_ms.max(most.1),
            c.client_work.max(most.2),
        );
        if t + 1 == ticks {
            println!(
                "{ticks} ticks: the server's worst {:.2} ms; a client's worst {:.2} ms, its most work {}",
                most.0, most.1, most.2
            );
        }
        if c.client_ms > 2.0 {
            println!("tick {t}: clients' phases {}", phases(&c.client_phases));
            println!("tick {t}: server's phases {}", phases(&c.phases));
        }
        for (k, was) in replayed.iter_mut().enumerate() {
            let client = play.client(k);
            let r = client.corrections().replaying;
            let spent = r - *was;
            *was = r;
            let p = client.predicted.as_ref().expect("predicted");
            if spent.as_secs_f64() > 2e-3 {
                println!(
                    "tick {t} player {k}: a client {:.2} ms at most, this one's reconciliation {:.2} ms; {} bodies, {} inputs pending; server {:.2} ms",
                    c.client_ms,
                    spent.as_secs_f64() * 1e3,
                    p.nearby_count(),
                    p.pending(),
                    c.ms
                );
            }
        }
    }
}
