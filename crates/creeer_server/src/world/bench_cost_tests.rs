//! What a tick costs while a board on the bench is worked: at most 5 ms (LAWS).

use super::trees_tests::wait;
use super::*;

/// One tick with the player there, its time (ms) kept in `ticks`.
pub(super) fn timed(w: &mut ServerWorld, ada: EntityId, ticks: &mut Vec<f64>) {
    let began = std::time::Instant::now();
    wait(w, ada, 1);
    ticks.push(began.elapsed().as_secs_f64() * 1e3);
}

/// No tick of these is over the budget (all of them told, to compare).
pub(super) fn within_budget(what: &str, mut ms: Vec<f64>) {
    ms.sort_by(f64::total_cmp);
    let at = |part: usize| ms[(ms.len() - 1) * part / 10];
    let (median, most, worst) = (at(5), at(9), at(10));
    println!("COST {what}: median {median:.2}, 90 % {most:.2}, worst {worst:.2} ms");
    assert!(worst <= 5.0, "{what}: worst tick {worst:.2} ms");
}
