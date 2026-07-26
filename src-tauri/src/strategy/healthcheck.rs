//! Periodic reachability check on Hydra's active strategy. Three
//! consecutive failed check cycles count as degradation, which triggers a
//! full rescan (`benchmark::run_benchmark`) — the same "kill old + spawn
//! new + record history + emit strategy_switched" flow the benchmark
//! runner already does on any activation, so this loop only adds the two
//! events either side of it: `strategy_degraded` before, and
//! `no_alternative_found` after when the rescan just re-picks the same
//! strategy that was already active.

use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::proc;
use crate::state::AppState;
use crate::strategy::benchmark::{self, BenchTarget, ProbeKind, BENCH_TARGETS, DEFAULT_TARGETS};
use crate::strategy::schema::Strategy;
use crate::strategy::{self};

const CONSECUTIVE_FAILURES_THRESHOLD: u32 = 3;
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

/// What the loop should do next given the current run of failures and this
/// tick's probe outcome. Factored out as a pure state machine so the
/// threshold behavior (3 consecutive failures => degraded, any success
/// resets the count) is testable without a live probe or `AppHandle`.
#[derive(Debug, PartialEq, Eq)]
enum Tick {
    Healthy { failures: u32 },
    StillDegrading { failures: u32 },
    Degraded,
}

fn next_tick(consecutive_failures: u32, probe_succeeded: bool, threshold: u32) -> Tick {
    if probe_succeeded {
        return Tick::Healthy { failures: 0 };
    }
    let failures = consecutive_failures + 1;
    if failures >= threshold {
        Tick::Degraded
    } else {
        Tick::StillDegrading { failures }
    }
}

pub fn spawn(app: AppHandle, interval: Duration) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        let mut consecutive_failures = 0u32;
        loop {
            ticker.tick().await;

            if !has_active_hydra_strategy(&app) {
                consecutive_failures = 0;
                continue; // nothing activated yet (e.g. first-run benchmark hasn't landed)
            }
            if app.state::<AppState>().hydra_mode() != crate::config::Mode::Auto {
                consecutive_failures = 0;
                continue; // Manual mode: don't probe or rescan on Hydra's own initiative
            }

            let probe_succeeded = probe_active_targets().await;
            match next_tick(consecutive_failures, probe_succeeded, CONSECUTIVE_FAILURES_THRESHOLD) {
                Tick::Healthy { failures } => {
                    consecutive_failures = failures;
                }
                Tick::StillDegrading { failures } => {
                    consecutive_failures = failures;
                    proc::log(
                        &app,
                        "zapret",
                        format!(
                            "Hydra: проверка связи не прошла ({consecutive_failures}/{CONSECUTIVE_FAILURES_THRESHOLD})"
                        ),
                    );
                }
                Tick::Degraded => {
                    consecutive_failures = 0;
                    handle_degradation(&app).await;
                }
            }
        }
    });
}

fn has_active_hydra_strategy(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .hydra_active_strategy_id
        .lock()
        .unwrap()
        .is_some()
}

/// One attempt per default target, "healthy" if *any* succeeds — matching
/// the existing `zapret::health_check()`'s own tolerance for one flaky
/// target, rather than requiring all of them (which the benchmark's 3x
/// retries per target already account for during strategy selection).
async fn probe_active_targets() -> bool {
    for target in relevant_targets() {
        let ok = match target.kind {
            ProbeKind::Tls => probe_tls_ok(target).await,
            ProbeKind::UdpStun => probe_udp_ok(target).await,
        };
        if ok {
            return true;
        }
    }
    false
}

fn relevant_targets() -> impl Iterator<Item = &'static BenchTarget> {
    BENCH_TARGETS
        .iter()
        .filter(|t| DEFAULT_TARGETS.contains(&t.protocol))
}

async fn probe_tls_ok(target: &BenchTarget) -> bool {
    benchmark::probe_tls(target.host, target.port, PROBE_TIMEOUT)
        .await
        .is_ok()
}

async fn probe_udp_ok(target: &BenchTarget) -> bool {
    benchmark::probe_udp_relay(target.host, target.port, PROBE_TIMEOUT)
        .await
        .is_ok()
}

async fn handle_degradation(app: &AppHandle) {
    let previous_id = app
        .state::<AppState>()
        .hydra_active_strategy_id
        .lock()
        .unwrap()
        .clone();
    let previous_name = previous_id
        .as_deref()
        .and_then(|id| load_strategy(app, id))
        .map(|s| s.name);

    let _ = app.emit(
        "strategy_degraded",
        json!({ "name": previous_name.unwrap_or_default() }),
    );

    match benchmark::run_default_rescan(app).await {
        Ok(winner) => {
            if Some(winner.id.clone()) == previous_id {
                let _ = app.emit(
                    "no_alternative_found",
                    json!({ "strategy": winner.name }),
                );
            }
        }
        Err(error) => {
            proc::log(
                app,
                "zapret",
                format!("Hydra: пересканирование после деградации не удалось: {error}"),
            );
        }
    }
}

fn load_strategy(app: &AppHandle, id: &str) -> Option<Strategy> {
    let state = app.state::<AppState>();
    let db = state.db.as_ref()?;
    let conn = db.conn.lock().ok()?;
    strategy::get_by_id(&conn, id).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_success_resets_the_failure_count() {
        assert_eq!(next_tick(2, true, 3), Tick::Healthy { failures: 0 });
    }

    #[test]
    fn failures_accumulate_below_threshold() {
        assert_eq!(next_tick(0, false, 3), Tick::StillDegrading { failures: 1 });
        assert_eq!(next_tick(1, false, 3), Tick::StillDegrading { failures: 2 });
    }

    #[test]
    fn third_consecutive_failure_triggers_degraded() {
        assert_eq!(next_tick(2, false, 3), Tick::Degraded);
    }

    #[test]
    fn relevant_targets_only_covers_default_protocols() {
        let targets: Vec<_> = relevant_targets().collect();
        assert!(!targets.is_empty());
        assert!(targets.iter().all(|t| DEFAULT_TARGETS.contains(&t.protocol)));
        // Telegram is a real BENCH_TARGETS entry but not a default rescan
        // target (see DEFAULT_TARGETS' doc comment), so it must be excluded.
        assert!(!targets
            .iter()
            .any(|t| t.protocol == crate::strategy::schema::TargetProtocol::Telegram));
    }
}
