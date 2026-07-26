//! Restarts Hydra's own winws process (`AppState.hydra`) if it crashes,
//! reusing the last-activated strategy's own params and target hosts via
//! `benchmark::activate_in_production` — the same path the benchmark
//! runner itself uses, so this isn't a second, divergent spawn mechanism.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::proc;
use crate::state::AppState;
use crate::strategy::schema::Strategy;
use crate::strategy::{self, benchmark};

const WATCHDOG_INTERVAL: Duration = Duration::from_secs(10);

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(WATCHDOG_INTERVAL);
        loop {
            interval.tick().await;
            check_and_restart(&app).await;
        }
    });
}

/// Pure trigger condition, factored out so it's testable without a live
/// `AppHandle`/process: restart only when something was activated and it's
/// not currently running (never when nothing has been activated yet).
fn should_restart(active_strategy_id: &Option<String>, is_running: bool) -> bool {
    active_strategy_id.is_some() && !is_running
}

async fn check_and_restart(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _runtime_guard = state.zapret_update.lock().await;
    let strategy_id = app
        .state::<AppState>()
        .hydra_active_strategy_id
        .lock()
        .unwrap()
        .clone();
    let is_running = app.state::<AppState>().hydra_running();
    if !should_restart(&strategy_id, is_running) {
        return;
    }
    let strategy_id = strategy_id.expect("should_restart guarantees Some");

    proc::log(
        app,
        "zapret",
        "Hydra: процесс winws неожиданно завершился, перезапуск…",
    );

    let Some(strategy) = load_strategy(app, &strategy_id) else {
        proc::log(
            app,
            "zapret",
            format!("Hydra: не удалось найти стратегию {strategy_id} для перезапуска"),
        );
        return;
    };
    let target_hosts = app
        .state::<AppState>()
        .hydra_active_target_hosts
        .lock()
        .unwrap()
        .clone();

    match benchmark::activate_in_production(app, &strategy, &target_hosts).await {
        Ok(()) => {
            record_history(app, &strategy.id, "process_restarted", None);
            proc::log(
                app,
                "zapret",
                format!("Hydra: «{}» перезапущена после сбоя", strategy.name),
            );
        }
        Err(error) => {
            proc::log(
                app,
                "zapret",
                format!("Hydra: перезапуск не удался: {error}"),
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

fn record_history(app: &AppHandle, strategy_id: &str, event: &str, detail: Option<&str>) {
    let state = app.state::<AppState>();
    if let Some(db) = state.db.as_ref() {
        if let Ok(conn) = db.conn.lock() {
            let _ = strategy::record_history(&conn, strategy_id, event, detail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_restarts_when_nothing_was_activated() {
        assert!(!should_restart(&None, true));
        assert!(!should_restart(&None, false));
    }

    #[test]
    fn restarts_only_when_activated_and_not_running() {
        let active = Some("some-id".to_string());
        assert!(
            should_restart(&active, false),
            "activated + dead => restart"
        );
        assert!(
            !should_restart(&active, true),
            "activated + alive => leave it"
        );
    }
}
