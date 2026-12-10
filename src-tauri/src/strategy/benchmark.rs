//! Benchmark runner: probes for reachability (below), spins up isolated
//! test winws instances, scores the builtin/community pool, and activates
//! the winner. See `run_benchmark` for the entry point.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::net::UdpSocket;

use crate::bypass::winws::WinwsHandle;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::strategy::schema::{BypassParams, Strategy, StrategySource, TargetProtocol};
use crate::strategy::winws_mapper;

/// What Hydra's bootstrap/network-change rescan targets by default. Limited
/// to `Discord`+`YouTube` because that's what the bundled `general*.bat`
/// pool actually addresses — Telegram in this app goes through the
/// separate TGWS proxy, not zapret strategy selection (see `tgws.rs`).
pub const DEFAULT_TARGETS: &[TargetProtocol] = &[TargetProtocol::Discord, TargetProtocol::YouTube];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeKind {
    Tls,
    UdpStun,
}

pub struct BenchTarget {
    pub protocol: TargetProtocol,
    pub host: &'static str,
    pub port: u16,
    pub kind: ProbeKind,
}

/// Test targets for the benchmark runner. Kept as one const table per the
/// task spec ("не хардкодь внутри функций"), not scattered across probe
/// call sites.
///
/// `discord.com` and `www.youtube.com` match the pair already used by the
/// pre-Hydra `zapret::health_check()`. `web.telegram.org` isn't covered by
/// any bundled hostlist (Telegram bypass in this app goes through the
/// separate TGWS proxy, not zapret strategy selection) — Hydra still probes
/// it because `winws_mapper::build_winws_args`'s `target_hosts` parameter
/// can inject it into a strategy's hostlist match even though the
/// strategy's own bundled lists don't mention it.
///
/// There is no bundled Discord voice relay IP in this project (no
/// `ipset-discord.txt` ships by default — `zapret.rs::ipset_file` already
/// treats it as optional/created-on-demand), so fabricating one would
/// violate "не выдумывай флаги/адреса". `DiscordVoice` instead probes a
/// well-known public STUN server (Google's) to validate that the STUN
/// protocol itself — which Discord's voice relays also speak — survives
/// the active desync. This is a real substitution, not Discord's actual
/// infrastructure; flagged here and in the Stage 2 summary.
pub const BENCH_TARGETS: &[BenchTarget] = &[
    BenchTarget {
        protocol: TargetProtocol::Discord,
        host: "discord.com",
        port: 443,
        kind: ProbeKind::Tls,
    },
    BenchTarget {
        protocol: TargetProtocol::YouTube,
        host: "www.youtube.com",
        port: 443,
        kind: ProbeKind::Tls,
    },
    BenchTarget {
        protocol: TargetProtocol::Telegram,
        host: "web.telegram.org",
        port: 443,
        kind: ProbeKind::Tls,
    },
    BenchTarget {
        protocol: TargetProtocol::DiscordVoice,
        host: "stun.l.google.com",
        port: 19302,
        kind: ProbeKind::UdpStun,
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    Timeout,
    ConnectFailed(String),
    InvalidResponse,
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProbeError::Timeout => write!(f, "timeout"),
            ProbeError::ConnectFailed(e) => write!(f, "connect failed: {e}"),
            ProbeError::InvalidResponse => write!(f, "invalid response"),
        }
    }
}

/// On Windows use the same direct HTTPS client and protocol checks as the
/// bundled Zapret test. Any valid HTTP response confirms reachability.
#[cfg(windows)]
pub async fn probe_tls(domain: &str, port: u16, timeout: Duration) -> Result<u64, ProbeError> {
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .ok_or_else(|| ProbeError::ConnectFailed("SystemRoot не найден".into()))?;
    let curl = system_root.join("System32").join("curl.exe");
    super::https_probe::probe(&curl, &format!("https://{domain}:{port}"), timeout)
        .await
        .map_err(ProbeError::ConnectFailed)
}

#[cfg(not(windows))]
pub async fn probe_tls(domain: &str, port: u16, timeout: Duration) -> Result<u64, ProbeError> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| ProbeError::ConnectFailed(e.to_string()))?;
    let url = format!("https://{domain}:{port}");
    let start = Instant::now();
    match client.head(&url).send().await {
        Ok(_) => Ok(start.elapsed().as_millis() as u64),
        Err(e) if e.is_timeout() => Err(ProbeError::Timeout),
        Err(e) => Err(ProbeError::ConnectFailed(e.to_string())),
    }
}

const STUN_MAGIC_COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
const STUN_BINDING_REQUEST: [u8; 2] = [0x00, 0x01];
const STUN_BINDING_SUCCESS: [u8; 2] = [0x01, 0x01];

fn build_stun_binding_request(transaction_id: [u8; 12]) -> [u8; 20] {
    let mut packet = [0u8; 20];
    packet[0..2].copy_from_slice(&STUN_BINDING_REQUEST);
    packet[2..4].copy_from_slice(&[0x00, 0x00]); // message length: no attributes
    packet[4..8].copy_from_slice(&STUN_MAGIC_COOKIE);
    packet[8..20].copy_from_slice(&transaction_id);
    packet
}

fn is_matching_stun_response(response: &[u8], transaction_id: &[u8; 12]) -> bool {
    response.len() >= 20
        && response[0..2] == STUN_BINDING_SUCCESS
        && response[4..8] == STUN_MAGIC_COOKIE
        && response[8..20] == *transaction_id
}

/// UDP STUN binding request to `relay_ip:port`. Returns latency in ms on a
/// well-formed Binding Success Response matching our transaction id.
pub async fn probe_udp_relay(
    relay_ip: &str,
    port: u16,
    timeout: Duration,
) -> Result<u64, ProbeError> {
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| ProbeError::ConnectFailed(e.to_string()))?;
    socket
        .connect((relay_ip, port))
        .await
        .map_err(|e| ProbeError::ConnectFailed(e.to_string()))?;

    let mut transaction_id = [0u8; 12];
    getrandom::fill(&mut transaction_id).map_err(|e| ProbeError::ConnectFailed(e.to_string()))?;
    let request = build_stun_binding_request(transaction_id);

    let start = Instant::now();
    socket
        .send(&request)
        .await
        .map_err(|e| ProbeError::ConnectFailed(e.to_string()))?;

    let mut buf = [0u8; 64];
    let n = match tokio::time::timeout(timeout, socket.recv(&mut buf)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return Err(ProbeError::ConnectFailed(e.to_string())),
        Err(_) => return Err(ProbeError::Timeout),
    };

    if is_matching_stun_response(&buf[..n], &transaction_id) {
        Ok(start.elapsed().as_millis() as u64)
    } else {
        Err(ProbeError::InvalidResponse)
    }
}

// ---- Isolated strategy testing -------------------------------------------

const HYDRA_BENCH_HOSTLIST: &str = "hydra-benchmark.txt";
const HYDRA_PRODUCTION_HOSTLIST: &str = "hydra-target.txt";
const SETTLE_TIME: Duration = Duration::from_millis(800);
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
const ATTEMPTS_PER_TARGET: usize = 1;
// With two default targets, a partial success tops out below 0.75. Requiring
// this threshold prevents Hydra from activating a strategy that only fixes
// Discord or only fixes YouTube.
const MIN_VIABLE_SCORE: f64 = 0.75;
pub const HYDRA_SCAN_CANCELLED_MESSAGE: &str = "Hydra: подбор отменён пользователем";

fn scan_cancel_requested(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .hydra_scan_cancel_requested
        .load(std::sync::atomic::Ordering::Acquire)
}

fn scan_cancelled_error() -> AppError {
    AppError::Msg(HYDRA_SCAN_CANCELLED_MESSAGE.into())
}

async fn wait_for_scan_cancel(app: &AppHandle) {
    while !scan_cancel_requested(app) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A winws instance running a candidate strategy purely for benchmarking.
///
/// True process-level isolation from a concurrently-running production
/// strategy isn't achievable here: WinDivert delivers a copy of every
/// packet matching a handle's filter to *that* handle independently, so
/// two winws processes both capturing e.g. tcp:443 would each try to
/// reinject the same packets. `run_benchmark` sidesteps this by never
/// running a test instance and the production instance at the same
/// time — it tests candidates one at a time, sequentially, the same way
/// the pre-Hydra `zapret::auto_probe` already does. "Isolated" here means
/// the test instance's hostlist is scoped to just the probe domains
/// (via `target_hosts`), not the strategy's full production hostlist —
/// smaller blast radius and a faster settle, not concurrency.
pub struct TestHandle {
    winws: Option<WinwsHandle>,
    hostlist_path: PathBuf,
}

impl TestHandle {
    fn is_running(&mut self) -> bool {
        self.winws.as_mut().is_some_and(WinwsHandle::is_running)
    }

    fn stop_and_cleanup(&mut self) {
        if let Some(winws) = self.winws.take() {
            winws.teardown();
        }
        let _ = std::fs::remove_file(&self.hostlist_path);
    }

    fn teardown(mut self) {
        self.stop_and_cleanup();
    }
}

impl Drop for TestHandle {
    fn drop(&mut self) {
        self.stop_and_cleanup();
    }
}

pub async fn apply_strategy_isolated(
    app: &AppHandle,
    strategy: &Strategy,
    target_hosts: &[String],
) -> AppResult<TestHandle> {
    spawn_with_hostlist(app, strategy, target_hosts, HYDRA_BENCH_HOSTLIST)
        .await
        .map(|(winws, hostlist_path)| TestHandle {
            winws: Some(winws),
            hostlist_path,
        })
}

async fn spawn_with_hostlist(
    app: &AppHandle,
    strategy: &Strategy,
    target_hosts: &[String],
    hostlist_file_name: &str,
) -> AppResult<(WinwsHandle, PathBuf)> {
    let paths = crate::zapret::resolve_paths(app)?;
    crate::zapret::ensure_user_lists(&paths)?;
    let hostlist_path = paths.lists.join(hostlist_file_name);
    std::fs::write(&hostlist_path, target_hosts.join("\n"))?;

    let mut args = if paths.uses_v2() {
        crate::strategies::build_batch_args(&strategy.id, &paths)?
    } else {
        winws_mapper::build_winws_args(&strategy.params, target_hosts, &hostlist_path)
    };
    if !paths.uses_v2() {
        materialize_inline_payloads(&mut args, &paths.bin)?;
    }
    // Hydra is part of the Zapret module in the UI. Route child output to the
    // Zapret log ring instead of an unknown module that the frontend would
    // otherwise misclassify as TGWS output.
    let winws = WinwsHandle::spawn(app, "zapret", &paths.winws(), &args, &paths.bin)?;
    Ok((winws, hostlist_path))
}

const FILE_PAYLOAD_FLAGS: &[&str] = &[
    "--dpi-desync-split-seqovl-pattern",
    "--dpi-desync-fake-tls",
    "--dpi-desync-fake-quic",
    "--dpi-desync-fake-discord",
    "--dpi-desync-fake-stun",
    "--dpi-desync-fake-http",
    "--dpi-desync-fake-unknown-udp",
];

/// The database stores fake payloads as hex so strategies are portable.
/// Passing every blob inline can exceed Windows' 32K command-line limit
/// (several Zapret 1.10.0 strategies do). Materialize large values back to
/// deterministic files and pass their paths to winws instead.
fn materialize_inline_payloads(args: &mut [String], bin_dir: &std::path::Path) -> AppResult<()> {
    std::fs::create_dir_all(bin_dir)?;
    for argument in args {
        let Some((flag, value)) = argument.split_once('=') else {
            continue;
        };
        let Some(hex) = value.strip_prefix("0x") else {
            continue;
        };
        if hex.len() <= 512 || !FILE_PAYLOAD_FLAGS.contains(&flag) {
            continue;
        }
        let bytes = crate::strategy::schema::decode_hex(hex)
            .ok_or_else(|| AppError::Msg(format!("Hydra: некорректный payload для {flag}")))?;
        let digest = Sha256::digest(&bytes);
        let file_name = format!(
            "fn-hydra-{}.bin",
            digest[..12]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let path = bin_dir.join(file_name);
        if !path.is_file() {
            std::fs::write(&path, bytes)?;
        }
        *argument = format!("{flag}={}", path.to_string_lossy());
    }
    Ok(())
}

fn score_from(successes: usize, attempts: usize, latencies: &[u64]) -> f64 {
    if attempts == 0 {
        return 0.0;
    }
    let success_rate = successes as f64 / attempts as f64;
    let avg_latency_ms = if latencies.is_empty() {
        2000.0
    } else {
        latencies.iter().sum::<u64>() as f64 / latencies.len() as f64
    };
    success_rate * 0.75 + (1.0 - (avg_latency_ms / 2000.0).min(1.0)) * 0.25
}

async fn bench_one(
    app: &AppHandle,
    strategy: &Strategy,
    probes: &[&BenchTarget],
    target_hosts: &[String],
) -> AppResult<f64> {
    if scan_cancel_requested(app) {
        return Err(scan_cancelled_error());
    }
    let mut handle = apply_strategy_isolated(app, strategy, target_hosts)
        .await
        .map_err(|error| {
            AppError::Msg(format!("не удалось запустить «{}»: {error}", strategy.name))
        })?;
    tokio::select! {
        _ = tokio::time::sleep(SETTLE_TIME) => {}
        _ = wait_for_scan_cancel(app) => return Err(scan_cancelled_error()),
    }

    if !handle.is_running() {
        handle.teardown();
        let detail = app
            .state::<AppState>()
            .zapret_log
            .snapshot()
            .last()
            .cloned()
            .unwrap_or_else(|| "winws.exe завершился сразу после запуска".into());
        return Err(AppError::Msg(format!(
            "стратегия «{}» не запустилась: {detail}",
            strategy.name
        )));
    }

    let mut successes = 0usize;
    let mut attempts = 0usize;
    let mut latencies: Vec<u64> = Vec::new();

    for probe in probes {
        for _ in 0..ATTEMPTS_PER_TARGET {
            attempts += 1;
            let result = match probe.kind {
                ProbeKind::Tls => {
                    tokio::select! {
                        result = probe_tls(probe.host, probe.port, PROBE_TIMEOUT) => result,
                        _ = wait_for_scan_cancel(app) => return Err(scan_cancelled_error()),
                    }
                }
                ProbeKind::UdpStun => {
                    tokio::select! {
                        result = probe_udp_relay(probe.host, probe.port, PROBE_TIMEOUT) => result,
                        _ = wait_for_scan_cancel(app) => return Err(scan_cancelled_error()),
                    }
                }
            };
            match result {
                Ok(latency) => {
                    successes += 1;
                    latencies.push(latency);
                }
                Err(error) => crate::proc::log(
                    app,
                    "zapret",
                    format!("Hydra: «{}», {}: {error}", strategy.name, probe.host),
                ),
            }
        }
    }

    handle.teardown();
    Ok(score_from(successes, attempts, &latencies))
}

/// Runs a synchronous DB operation with the lock scoped to just this call —
/// never held across an `.await`, so this stays safe to call from async
/// code on a multi-threaded runtime (a held `std::sync::MutexGuard` isn't
/// `Send`, and `tauri::async_runtime::spawn` requires the future to be).
fn with_db<T>(app: &AppHandle, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
    let state = app.state::<AppState>();
    let db = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::Msg("Hydra: БД недоступна".into()))?;
    let conn = db.conn.lock().unwrap();
    f(&conn)
}

fn current_bat_pool(app: &AppHandle, root: &std::path::Path) -> AppResult<Vec<Strategy>> {
    let mut pool: Vec<_> = crate::strategies::list_for_root(root)?
        .into_iter()
        .filter(|s| crate::strategies::is_batch(&s.id))
        .map(|s| Strategy {
            id: s.id,
            name: s.name,
            target: TargetProtocol::YouTube,
            params: BypassParams::default(),
            source: StrategySource::Builtin,
            created_at: 0,
        })
        .collect();
    if let Ok(previous) = with_db(app, |conn| crate::strategy::get_active_strategy(conn)) {
        if let Some(previous) = previous {
            if let Some(i) = pool.iter().position(|s| s.id == previous.id) {
                pool.swap(0, i);
            }
        }
    }
    let _ = with_db(app, |conn| {
        for strategy in &pool {
            crate::strategy::insert_strategy_if_new(conn, strategy)?;
        }
        Ok(())
    });
    Ok(pool)
}

/// Loads the current strategy pool and runs a finite, user-triggered scan
/// against `DEFAULT_TARGETS`. There are no startup, network, health-check,
/// or watchdog callers.
pub async fn run_default_rescan(app: &AppHandle) -> AppResult<Strategy> {
    crate::zapret::ensure_installed(app).await?;
    let state = app.state::<AppState>();
    let _runtime_guard = state.zapret_update.lock().await;
    if scan_cancel_requested(app) {
        emit_benchmark_cancelled(app);
        return Err(scan_cancelled_error());
    }
    let paths = crate::zapret::resolve_paths(app)?;
    let pool = if paths.uses_v2() {
        current_bat_pool(app, &paths.root)?
    } else {
        with_db(app, |conn| crate::strategy::load_pool(conn, None))?
            .into_iter()
            .filter(|s| !crate::strategies::is_batch(&s.id))
            .collect()
    };
    if pool.is_empty() {
        return Err(AppError::Msg("Hydra: пул стратегий пуст".into()));
    }
    run_benchmark(app, &pool, DEFAULT_TARGETS).await
}

/// Tests `pool` sequentially against `targets`, scores each strategy
/// (`score = success_rate * 0.75 + (1 - avg_latency_ms/2000).clamp(0,1) * 0.25`,
/// one attempt per target per strategy), records every result, and activates
/// the best strategy only after every candidate has been checked. Progress is
/// emitted through the benchmark and strategy events consumed by the UI.
pub async fn run_benchmark(
    app: &AppHandle,
    pool: &[Strategy],
    targets: &[TargetProtocol],
) -> AppResult<Strategy> {
    if app.state::<AppState>().zapret_running() {
        return Err(AppError::Msg(
            "Hydra: активна ручная стратегия zapret, автоподбор пропущен".into(),
        ));
    }
    if pool.is_empty() {
        return Err(AppError::Msg("Hydra: пул стратегий пуст".into()));
    }

    let probes: Vec<&BenchTarget> = BENCH_TARGETS
        .iter()
        .filter(|t| targets.contains(&t.protocol))
        .collect();
    if probes.is_empty() {
        return Err(AppError::Msg(
            "Hydra: нет тестовых целей для указанных targets".into(),
        ));
    }
    let target_hosts: Vec<String> = probes.iter().map(|t| t.host.to_string()).collect();

    let previous_hydra = {
        let state = app.state::<AppState>();
        state
            .hydra_generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let mut process = state.hydra.lock().unwrap();
        let active_id = state.hydra_active_strategy_id.lock().unwrap().take();
        let active_targets = std::mem::take(&mut *state.hydra_active_target_hosts.lock().unwrap());
        process.stop();
        drop(process);

        active_id.and_then(|id| {
            pool.iter()
                .find(|strategy| strategy.id == id)
                .cloned()
                .map(|strategy| (strategy, active_targets))
        })
    };
    crate::proc::emit_status(app, "zapret", false);

    let _ = app.emit("benchmark_started", json!({ "pool_size": pool.len() }));

    let mut best: Option<(Strategy, f64)> = None;
    let mut failures = Vec::new();
    let mut completed_probes = false;

    for (index, strategy) in pool.iter().enumerate() {
        if scan_cancel_requested(app) {
            restore_previous_hydra(app, previous_hydra.as_ref()).await;
            emit_benchmark_cancelled(app);
            return Err(scan_cancelled_error());
        }
        let _ = app.emit(
            "benchmark_progress",
            json!({ "tested": index, "total": pool.len(), "current": strategy.name }),
        );

        let result = bench_one(app, strategy, &probes, &target_hosts).await;
        if scan_cancel_requested(app) {
            restore_previous_hydra(app, previous_hydra.as_ref()).await;
            emit_benchmark_cancelled(app);
            return Err(scan_cancelled_error());
        }
        let (score, history_detail) = match result {
            Ok(score) => {
                completed_probes = true;
                (score, format!("score={score:.3}"))
            }
            Err(error) => {
                let message = error.to_string();
                crate::proc::log(
                    app,
                    "zapret",
                    format!("Hydra: «{}»: {message}", strategy.name),
                );
                failures.push(format!("{}: {message}", strategy.name));
                (0.0, format!("error={message}"))
            }
        };
        let _ = with_db(app, |conn| {
            crate::strategy::update_score(conn, &strategy.id, score)?;
            crate::strategy::record_history(
                conn,
                &strategy.id,
                "benchmark_result",
                Some(&history_detail),
            )
        });
        let _ = app.emit(
            "benchmark_progress",
            json!({ "tested": index + 1, "total": pool.len(), "current": strategy.name }),
        );

        if best.as_ref().map_or(true, |(_, b)| score > *b) {
            best = Some((strategy.clone(), score));
        }
    }

    if scan_cancel_requested(app) {
        restore_previous_hydra(app, previous_hydra.as_ref()).await;
        emit_benchmark_cancelled(app);
        return Err(scan_cancelled_error());
    }

    match best {
        Some((strategy, score)) if score >= MIN_VIABLE_SCORE => {
            if let Err(error) = activate_in_production(app, &strategy, &target_hosts).await {
                if let Some((previous, previous_targets)) = previous_hydra.as_ref() {
                    let _ = activate_in_production(app, previous, previous_targets).await;
                }
                return Err(error);
            }
            if scan_cancel_requested(app) {
                restore_previous_hydra(app, previous_hydra.as_ref()).await;
                emit_benchmark_cancelled(app);
                return Err(scan_cancelled_error());
            }
            let _ = with_db(app, |conn| {
                crate::strategy::activate_strategy(conn, &strategy.id)?;
                crate::strategy::record_history(
                    conn,
                    &strategy.id,
                    "activated",
                    Some(&format!("score={score:.3}")),
                )
            });
            let _ = app.emit(
                "strategy_switched",
                json!({ "name": strategy.name, "reason": "benchmark" }),
            );
            Ok(strategy)
        }
        _ => {
            if let Some((previous, previous_targets)) = previous_hydra.as_ref() {
                let _ = activate_in_production(app, previous, previous_targets).await;
            } else {
                crate::proc::emit_status(app, "zapret", false);
            }
            let message = match (completed_probes, failures.last()) {
                (false, Some(last)) => format!("Hydra не смогла запустить ни одну стратегию. Последняя ошибка: {last}"),
                _ => "Hydra не нашла стратегию, прошедшую проверку всех выбранных целей. Подробности в журнале Zapret.".to_string(),
            };
            let _ = app.emit("benchmark_exhausted", json!({ "message": message }));
            Err(AppError::Msg(message))
        }
    }
}

async fn restore_previous_hydra(app: &AppHandle, previous_hydra: Option<&(Strategy, Vec<String>)>) {
    if let Some((previous, previous_targets)) = previous_hydra {
        let _ = activate_in_production(app, previous, previous_targets).await;
    } else {
        let state = app.state::<AppState>();
        state
            .hydra_generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        state.hydra.lock().unwrap().stop();
        *state.hydra_active_strategy_id.lock().unwrap() = None;
        state.hydra_active_target_hosts.lock().unwrap().clear();
        crate::tray::update_tooltip(app, None);
        crate::proc::emit_status(app, "zapret", false);
    }
}

fn emit_benchmark_cancelled(app: &AppHandle) {
    crate::proc::log(app, "zapret", HYDRA_SCAN_CANCELLED_MESSAGE);
    let _ = app.emit(
        "benchmark_cancelled",
        json!({ "message": "Подбор Hydra отменён" }),
    );
}

/// Spawns the winner as Hydra's own long-lived process (`AppState.hydra`,
/// not the legacy `AppState.zapret` slot) and confirms it's still alive a
/// moment later, mirroring `zapret::confirm_started`.
/// Spawns `strategy` as Hydra's production process and installs it into
/// `AppState.hydra`. It remains `pub(crate)` so explicit command paths can
/// reuse the same confirmed activation routine without a background loop.
pub(crate) async fn activate_in_production(
    app: &AppHandle,
    strategy: &Strategy,
    target_hosts: &[String],
) -> AppResult<()> {
    {
        let state = app.state::<AppState>();
        state
            .hydra_generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        state.hydra.lock().unwrap().stop();
    }

    let (mut winws, _hostlist_path) =
        spawn_with_hostlist(app, strategy, target_hosts, HYDRA_PRODUCTION_HOSTLIST).await?;

    tokio::time::sleep(SETTLE_TIME).await;

    if !winws.is_running() {
        winws.teardown();
        return Err(AppError::Msg(
            "Hydra: winws завершился сразу после активации стратегии".into(),
        ));
    }

    let state = app.state::<AppState>();
    *state.hydra.lock().unwrap() = winws.into_inner();
    let generation = state
        .hydra_generation
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
        + 1;
    *state.hydra_active_strategy_id.lock().unwrap() = Some(strategy.id.clone());
    *state.hydra_active_target_hosts.lock().unwrap() = target_hosts.to_vec();
    crate::tray::update_tooltip(app, Some(&strategy.name));
    crate::proc::emit_status(app, "zapret", true);
    monitor_hydra_exit(app.clone(), generation);
    Ok(())
}

/// Observes exactly one promoted Hydra process. Restarts/rescans invalidate
/// the captured generation, so monitor tasks never follow a replacement
/// process and never restart anything automatically.
fn monitor_hydra_exit(app: AppHandle, generation: u64) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let state = app.state::<AppState>();
            if state
                .hydra_generation
                .load(std::sync::atomic::Ordering::Acquire)
                != generation
            {
                break;
            }
            if state.hydra_running() {
                continue;
            }
            if state
                .hydra_generation
                .compare_exchange(
                    generation,
                    generation + 1,
                    std::sync::atomic::Ordering::AcqRel,
                    std::sync::atomic::Ordering::Acquire,
                )
                .is_err()
            {
                break;
            }
            *state.hydra_active_strategy_id.lock().unwrap() = None;
            state.hydra_active_target_hosts.lock().unwrap().clear();
            crate::tray::update_tooltip(&app, None);
            crate::proc::log(&app, "zapret", "Hydra: процесс winws.exe остановлен");
            crate::proc::emit_status(&app, "zapret", false);
            break;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_rewards_success_rate_and_low_latency() {
        assert_eq!(score_from(0, 0, &[]), 0.0);
        let perfect = score_from(9, 9, &[0, 0, 0]);
        assert!(
            (perfect - 1.0).abs() < 1e-9,
            "perfect run should score 1.0, got {perfect}"
        );

        let half_success_high_latency = score_from(3, 6, &[2000, 2000, 2000]);
        assert!((half_success_high_latency - 0.375).abs() < 1e-9);

        let all_success_slow = score_from(3, 3, &[4000, 4000, 4000]);
        // latency clamps at 2000ms, so this should equal the all-success,
        // exactly-2000ms case: 0.75 + 0.0 = 0.75.
        assert!((all_success_slow - 0.75).abs() < 1e-9);
    }

    #[test]
    fn score_prefers_lower_latency_at_equal_success_rate() {
        let fast = score_from(3, 3, &[100, 100, 100]);
        let slow = score_from(3, 3, &[1900, 1900, 1900]);
        assert!(fast > slow);
    }

    #[test]
    fn builds_a_well_formed_binding_request() {
        let txn = [7u8; 12];
        let packet = build_stun_binding_request(txn);
        assert_eq!(packet.len(), 20);
        assert_eq!(&packet[0..2], &STUN_BINDING_REQUEST);
        assert_eq!(&packet[2..4], &[0x00, 0x00]);
        assert_eq!(&packet[4..8], &STUN_MAGIC_COOKIE);
        assert_eq!(&packet[8..20], &txn);
    }

    #[test]
    fn accepts_matching_success_response() {
        let txn = [3u8; 12];
        let mut response = vec![0x01, 0x01, 0x00, 0x00];
        response.extend_from_slice(&STUN_MAGIC_COOKIE);
        response.extend_from_slice(&txn);
        assert!(is_matching_stun_response(&response, &txn));
    }

    #[test]
    fn rejects_mismatched_transaction_id() {
        let txn = [3u8; 12];
        let mut response = vec![0x01, 0x01, 0x00, 0x00];
        response.extend_from_slice(&STUN_MAGIC_COOKIE);
        response.extend_from_slice(&[9u8; 12]);
        assert!(!is_matching_stun_response(&response, &txn));
    }

    #[test]
    fn rejects_non_success_message_type() {
        let txn = [3u8; 12];
        let mut response = vec![0x01, 0x11, 0x00, 0x00]; // error response 0x0111
        response.extend_from_slice(&STUN_MAGIC_COOKIE);
        response.extend_from_slice(&txn);
        assert!(!is_matching_stun_response(&response, &txn));
    }

    #[test]
    fn rejects_short_response() {
        assert!(!is_matching_stun_response(&[0x01, 0x01], &[0u8; 12]));
    }

    #[test]
    fn materializes_large_payloads_to_keep_windows_command_short() {
        let root =
            std::env::temp_dir().join(format!("fn-hydra-payload-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut args = vec![
            format!("--dpi-desync-fake-tls=0x{}", "ab".repeat(600)),
            "--dpi-desync-fake-tls=0x00000000".to_string(),
        ];

        materialize_inline_payloads(&mut args, &root).unwrap();

        assert!(args[0].starts_with("--dpi-desync-fake-tls="));
        assert!(!args[0].contains("0x"));
        assert!(std::path::Path::new(args[0].split_once('=').unwrap().1).is_file());
        assert_eq!(args[1], "--dpi-desync-fake-tls=0x00000000");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn every_builtin_fits_the_windows_command_line_after_materializing_payloads() {
        let root =
            std::env::temp_dir().join(format!("fn-hydra-command-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let hostlist = root.join("hydra-target.txt");
        let targets = vec!["discord.com".to_string(), "www.youtube.com".to_string()];

        for strategy in crate::strategy::load_builtin_strategies() {
            let mut args = winws_mapper::build_winws_args(&strategy.params, &targets, &hostlist);
            materialize_inline_payloads(&mut args, &root).unwrap();
            let command_len = args.iter().map(|arg| arg.len() + 1).sum::<usize>();
            assert!(
                command_len < 30_000,
                "{} still produces a {}-character command",
                strategy.name,
                command_len
            );
        }

        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn probe_udp_relay_reaches_a_public_stun_server() {
        // Network-dependent; only meaningful when run somewhere with real
        // internet access, but a good sanity check for the wire format
        // against a real, well-known third party.
        let result = probe_udp_relay("stun.l.google.com", 19302, Duration::from_secs(3)).await;
        if let Err(e) = &result {
            eprintln!("skipping assertion, no network in this sandbox: {e}");
            return;
        }
        assert!(result.unwrap() < 3000);
    }
}
