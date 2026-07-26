//! Diagnostic checks surfaced through `get_diagnostics`/`run_diagnostic_fix`
//! (see `commands.rs`) and rendered by `DiagnosticsPanel.svelte`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use tauri::AppHandle;

use crate::strategy::benchmark::{self, ProbeKind, BENCH_TARGETS, DEFAULT_TARGETS};
use crate::strategy::schema::DiagnosticStatus;

#[derive(Debug, Clone)]
pub enum DiagnosticResult {
    Ok,
    Warn(String),
    Fail { message: String, auto_fix: bool },
}

pub trait DiagnosticCheck {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    async fn check(&self, app: &AppHandle) -> DiagnosticResult;

    /// Only [`HostsFileFreshnessCheck`] overrides this; every other check's
    /// `Fail` sets `auto_fix: false` and never reaches here.
    async fn auto_fix(&self, _app: &AppHandle) -> Result<(), String> {
        Err(format!("для проверки «{}» нет автофикса", self.label()))
    }
}

fn to_entry(id: &'static str, label: &'static str, result: DiagnosticResult) -> crate::strategy::schema::DiagnosticEntry {
    let (status, message, can_fix) = match result {
        DiagnosticResult::Ok => (DiagnosticStatus::Ok, "Всё в порядке".to_string(), false),
        DiagnosticResult::Warn(message) => (DiagnosticStatus::Warn, message, false),
        DiagnosticResult::Fail { message, auto_fix } => (DiagnosticStatus::Fail, message, auto_fix),
    };
    crate::strategy::schema::DiagnosticEntry {
        id: id.to_string(),
        label: label.to_string(),
        status,
        message,
        can_fix,
    }
}

/// Runs every check in a fixed, documented order. Each check is a plain
/// static type (not `Box<dyn DiagnosticCheck>`) — `async fn` in traits
/// isn't object-safe without extra machinery (e.g. the `async-trait`
/// crate), and with only four fixed checks there's no real need for
/// dynamic dispatch here.
pub async fn run_all(app: &AppHandle) -> Vec<crate::strategy::schema::DiagnosticEntry> {
    vec![
        to_entry(
            WinDivertServiceCheck.id(),
            WinDivertServiceCheck.label(),
            WinDivertServiceCheck.check(app).await,
        ),
        to_entry(
            ActiveStrategyReachabilityCheck.id(),
            ActiveStrategyReachabilityCheck.label(),
            ActiveStrategyReachabilityCheck.check(app).await,
        ),
        to_entry(
            SecureDnsCheck.id(),
            SecureDnsCheck.label(),
            SecureDnsCheck.check(app).await,
        ),
        to_entry(
            HostsFileFreshnessCheck.id(),
            HostsFileFreshnessCheck.label(),
            HostsFileFreshnessCheck.check(app).await,
        ),
    ]
}

pub async fn run_fix(app: &AppHandle, id: &str) -> Result<(), String> {
    match id {
        "hosts_file_freshness" => HostsFileFreshnessCheck.auto_fix(app).await,
        "windivert_service" => WinDivertServiceCheck.auto_fix(app).await,
        "active_strategy_reachability" => ActiveStrategyReachabilityCheck.auto_fix(app).await,
        "secure_dns" => SecureDnsCheck.auto_fix(app).await,
        other => Err(format!("неизвестная проверка: {other}")),
    }
}

/// Runs `program args...` with no visible console window, the same
/// convention `proc::kill_image` already uses for `taskkill.exe`.
fn run_hidden(program: &str, args: &[&str]) -> Result<std::process::Output, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::proc::CREATE_NO_WINDOW);
    }
    cmd.output().map_err(|e| e.to_string())
}

// ---- WinDivertServiceCheck ------------------------------------------------

pub struct WinDivertServiceCheck;

impl DiagnosticCheck for WinDivertServiceCheck {
    fn id(&self) -> &'static str {
        "windivert_service"
    }
    fn label(&self) -> &'static str {
        "Служба WinDivert"
    }

    async fn check(&self, _app: &AppHandle) -> DiagnosticResult {
        match query_windivert_state() {
            Ok(true) => DiagnosticResult::Ok,
            Ok(false) => DiagnosticResult::Warn(
                "Служба WinDivert установлена, но сейчас не запущена — она стартует вместе с winws.exe".into(),
            ),
            Err(ServiceQueryError::NotInstalled) => DiagnosticResult::Fail {
                message: "Служба WinDivert не установлена — обход не сможет перехватывать трафик".into(),
                auto_fix: false,
            },
            Err(ServiceQueryError::Other(detail)) => {
                DiagnosticResult::Warn(format!("Не удалось проверить службу WinDivert: {detail}"))
            }
        }
    }
}

enum ServiceQueryError {
    NotInstalled,
    Other(String),
}

/// `sc query`'s `STATE`/`RUNNING` tokens and the numeric `1060` ("service
/// does not exist") error code are stable across Windows display
/// languages — only the field *labels* (e.g. "Состояние" vs "STATE") get
/// localized, confirmed against this machine's actual (Russian-locale)
/// `sc query` output. The exit code (0 vs non-zero) is checked first and
/// is locale-independent by construction.
fn query_windivert_state() -> Result<bool, ServiceQueryError> {
    let output =
        run_hidden("sc", &["query", "WinDivert"]).map_err(ServiceQueryError::Other)?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        if combined.contains("1060") {
            return Err(ServiceQueryError::NotInstalled);
        }
        return Err(ServiceQueryError::Other(combined.trim().to_string()));
    }
    Ok(combined.contains("RUNNING"))
}

// ---- ActiveStrategyReachabilityCheck ---------------------------------------

pub struct ActiveStrategyReachabilityCheck;

const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

impl DiagnosticCheck for ActiveStrategyReachabilityCheck {
    fn id(&self) -> &'static str {
        "active_strategy_reachability"
    }
    fn label(&self) -> &'static str {
        "Доступность целей активной стратегии"
    }

    async fn check(&self, app: &AppHandle) -> DiagnosticResult {
        let info = {
            use tauri::Manager;
            let state = app.state::<crate::state::AppState>();
            let Some(db) = state.db.as_ref() else {
                return DiagnosticResult::Warn("Hydra: БД недоступна".into());
            };
            let Ok(conn) = db.conn.lock() else {
                return DiagnosticResult::Warn("Hydra: БД недоступна".into());
            };
            crate::strategy::get_active_strategy_info(&conn).ok().flatten()
        };
        let Some(info) = info else {
            return DiagnosticResult::Warn("Hydra ещё не выбрала активную стратегию".into());
        };

        let mut unreachable = Vec::new();
        for target in BENCH_TARGETS
            .iter()
            .filter(|t| DEFAULT_TARGETS.contains(&t.protocol))
        {
            let ok = match target.kind {
                ProbeKind::Tls => benchmark::probe_tls(target.host, target.port, PROBE_TIMEOUT)
                    .await
                    .is_ok(),
                ProbeKind::UdpStun => {
                    benchmark::probe_udp_relay(target.host, target.port, PROBE_TIMEOUT)
                        .await
                        .is_ok()
                }
            };
            if !ok {
                unreachable.push(target.host);
            }
        }

        if unreachable.is_empty() {
            DiagnosticResult::Ok
        } else {
            DiagnosticResult::Fail {
                message: format!(
                    "«{}» не открывает: {}",
                    info.name,
                    unreachable.join(", ")
                ),
                auto_fix: false,
            }
        }
    }
}

// ---- SecureDnsCheck ---------------------------------------------------------

pub struct SecureDnsCheck;

/// Public resolvers known to support DNS-over-HTTPS.
const KNOWN_DOH_RESOLVERS: &[&str] = &[
    "1.1.1.1",
    "1.0.0.1", // Cloudflare
    "8.8.8.8",
    "8.8.4.4", // Google
    "9.9.9.9",
    "149.112.112.112", // Quad9
    "94.140.14.14",
    "94.140.15.15", // AdGuard
];

impl DiagnosticCheck for SecureDnsCheck {
    fn id(&self) -> &'static str {
        "secure_dns"
    }
    fn label(&self) -> &'static str {
        "Шифрование DNS"
    }

    /// Deviation from the task spec's literal ask ("listen to outbound
    /// traffic for 5-10s, detect plaintext port-53 queries"): that needs
    /// raw packet capture (WinDivert/npcap), which means either a new FFI
    /// binding or a new crate plus administrator rights this sandbox
    /// doesn't have — the same elevation wall hit throughout Stages 2-4.
    /// Instead this reads the OS's *configured* resolvers via
    /// `Get-DnsClientServerAddress` (locale-independent, unlike parsing
    /// `ipconfig`'s text labels — confirmed those actually differ on this
    /// machine between `cmd` and PowerShell invocations) and checks them
    /// against known DoH-capable public resolvers. An unrecognized
    /// resolver (very often just the home router's LAN address forwarding
    /// upstream) doesn't *prove* plaintext DNS, so this only ever returns
    /// Warn, never Fail.
    async fn check(&self, _app: &AppHandle) -> DiagnosticResult {
        let servers = match configured_dns_servers() {
            Ok(s) => s,
            Err(e) => return DiagnosticResult::Warn(format!("Не удалось прочитать настройки DNS: {e}")),
        };
        if servers.is_empty() {
            return DiagnosticResult::Warn("Не удалось определить DNS-серверы системы".into());
        }

        let unknown = unknown_resolvers(&servers);
        if unknown.is_empty() {
            DiagnosticResult::Ok
        } else {
            DiagnosticResult::Warn(format!(
                "DNS-сервер(ы) {} не входят в список известных защищённых резолверов — возможно, запросы уходят на порт 53 в открытом виде (часто это просто адрес роутера)",
                unknown.join(", ")
            ))
        }
    }
}

fn unknown_resolvers(servers: &[String]) -> Vec<String> {
    servers
        .iter()
        .filter(|ip| !KNOWN_DOH_RESOLVERS.contains(&ip.as_str()))
        .cloned()
        .collect()
}

fn configured_dns_servers() -> Result<Vec<String>, String> {
    let output = run_hidden(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-DnsClientServerAddress -AddressFamily IPv4 | Select-Object -ExpandProperty ServerAddresses",
        ],
    )?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

// ---- HostsFileFreshnessCheck ------------------------------------------------

pub struct HostsFileFreshnessCheck;

/// The zapret-discord-youtube project's own maintained hosts snippet for
/// domains DNS-based blocking often targets (Telegram, Discord voice
/// relays) — the same file `service.bat`'s "Update Hosts File" menu item
/// already downloads and compares against, confirmed live before writing
/// this (it's real, current content, not a guess).
const HOSTS_REFERENCE_URL: &str =
    "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/refs/heads/main/.service/hosts";

impl DiagnosticCheck for HostsFileFreshnessCheck {
    fn id(&self) -> &'static str {
        "hosts_file_freshness"
    }
    fn label(&self) -> &'static str {
        "Свежесть hosts-файла"
    }

    async fn check(&self, _app: &AppHandle) -> DiagnosticResult {
        let reference = match fetch_reference_hosts().await {
            Ok(text) => text,
            Err(e) => return DiagnosticResult::Warn(format!("Не удалось загрузить эталонный hosts: {e}")),
        };
        let local = std::fs::read_to_string(hosts_path()).unwrap_or_default();
        let missing = missing_entries(&reference, &local);
        if missing.is_empty() {
            DiagnosticResult::Ok
        } else {
            DiagnosticResult::Fail {
                message: format!(
                    "В hosts не хватает {} записей для Telegram/Discord voice",
                    missing.len()
                ),
                auto_fix: true,
            }
        }
    }

    /// Writing `%SystemRoot%\System32\drivers\etc\hosts` needs
    /// administrator rights; FN's own manifest
    /// (`windows/app.manifest`, `requestedExecutionLevel=requireAdministrator`)
    /// already forces every launch to be elevated, so unlike the original
    /// `service.bat` (which just opens Notepad for the user to copy-paste
    /// manually) this can append the missing lines directly.
    async fn auto_fix(&self, _app: &AppHandle) -> Result<(), String> {
        let reference = fetch_reference_hosts().await?;
        let path = hosts_path();
        let local = std::fs::read_to_string(&path).unwrap_or_default();
        let missing = missing_entries(&reference, &local);
        if missing.is_empty() {
            return Ok(());
        }

        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|e| format!("не удалось открыть hosts на запись: {e}"))?;
        if !local.is_empty() && !local.ends_with('\n') {
            writeln!(file).map_err(|e| e.to_string())?;
        }
        writeln!(file, "\n# Добавлено FN Hydra").map_err(|e| e.to_string())?;
        for line in &missing {
            writeln!(file, "{line}").map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

fn hosts_path() -> PathBuf {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(system_root)
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts")
}

async fn fetch_reference_hosts() -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    client
        .get(HOSTS_REFERENCE_URL)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())
}

/// Reference lines (`ip host1 [host2 ...]`) not present verbatim (after
/// trimming) as a line in `local` — mirrors what `service.bat`'s
/// `:hosts_update` does, but checks every entry instead of just the
/// reference file's first and last line.
fn missing_entries(reference: &str, local: &str) -> Vec<String> {
    let local_lines: HashSet<&str> = local.lines().map(str::trim).collect();
    reference
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| !local_lines.contains(line))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_entries_ignores_blank_and_comment_lines() {
        let reference = "# comment\n\n1.2.3.4 example.com\n5.6.7.8 example.org\n";
        let local = "1.2.3.4 example.com\n";
        let missing = missing_entries(reference, local);
        assert_eq!(missing, vec!["5.6.7.8 example.org".to_string()]);
    }

    #[test]
    fn missing_entries_empty_when_all_present() {
        let reference = "1.2.3.4 example.com\n5.6.7.8 example.org\n";
        let local = "# my own entries\n1.2.3.4 example.com\n5.6.7.8 example.org\nextra line\n";
        assert!(missing_entries(reference, local).is_empty());
    }

    #[test]
    fn missing_entries_tolerates_extra_whitespace() {
        let reference = "1.2.3.4 example.com\n";
        let local = "  1.2.3.4 example.com  \n";
        assert!(missing_entries(reference, local).is_empty());
    }

    #[test]
    fn unknown_resolvers_flags_only_unlisted_ips() {
        let servers = vec!["1.1.1.1".to_string(), "192.168.1.1".to_string()];
        assert_eq!(unknown_resolvers(&servers), vec!["192.168.1.1".to_string()]);
    }

    #[test]
    fn unknown_resolvers_empty_when_all_known() {
        let servers = vec!["1.1.1.1".to_string(), "8.8.8.8".to_string()];
        assert!(unknown_resolvers(&servers).is_empty());
    }
}
