use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::bypass::winws;
use crate::error::{AppError, AppResult};
use crate::github;
use crate::proc;
use crate::state::AppState;
use crate::strategies::{self, ZapretPaths};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStatus {
    pub installed: bool,
    pub stage: String,
}

const MODULE: &str = "zapret";
const BUNDLED_VERSION_FILE: &str = ".fn-bundled-version";
const UPDATE_IN_PROGRESS_FILE: &str = ".fn-update-in-progress";
const ACTIVE_PAYLOADS: &[&str] = &["ACTIVE_DISCORD_UDP.bin", "ACTIVE_GAME_UDP.bin"];
const USER_LISTS: &[&str] = &[
    "ipset-exclude-user.txt",
    "list-general-user.txt",
    "list-exclude-user.txt",
];

// ---- Path resolution ----------------------------------------------------

fn candidate_roots(app: &AppHandle) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = configured_root(app) {
        roots.push(root);
    }
    if let Ok(data) = crate::config::data_dir(app) {
        push_unique(&mut roots, data.join("zapret"));
    }
    if let Ok(res) = app.path().resource_dir() {
        push_unique(&mut roots, res.join("resources").join("zapret"));
    }
    roots
}

fn configured_root(app: &AppHandle) -> Option<PathBuf> {
    app.try_state::<AppState>()
        .and_then(|state| state.config.lock().unwrap().zapret.folder_path.clone())
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
}

fn push_unique(roots: &mut Vec<PathBuf>, root: PathBuf) {
    if !roots.iter().any(|existing| existing == &root) {
        roots.push(root);
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = std::fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = std::fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn packaged_root(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resource_dir()
        .ok()
        .map(|root| root.join("resources").join("zapret"))
        .filter(|root| winws_in(root).is_some())
}

fn winws_in(root: &Path) -> Option<PathBuf> {
    for p in [
        root.join("bin").join("winws2.exe"),
        root.join("winws2.exe"),
        root.join("bin").join("winws.exe"),
        root.join("winws.exe"),
    ] {
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn bundle_version(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(BUNDLED_VERSION_FILE))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn service_version(root: &Path) -> Option<String> {
    let contents = std::fs::read_to_string(root.join("service.bat")).ok()?;
    const PREFIX: &str = "set \"local_version=";
    contents.lines().find_map(|line| {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        if !lower.starts_with(PREFIX) || !line.ends_with('"') {
            return None;
        }
        let version = line[PREFIX.len()..line.len() - 1].trim();
        (!version.is_empty()).then(|| version.to_string())
    })
}

fn numeric_version(value: &str) -> Vec<u64> {
    let mut parts = Vec::new();
    let mut digits = String::new();
    for ch in value.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            parts.push(digits.parse().unwrap_or(0));
            digits.clear();
        }
    }
    if !digits.is_empty() {
        parts.push(digits.parse().unwrap_or(0));
    }
    parts
}

fn version_is_newer(candidate: &str, current: &str) -> bool {
    let candidate = numeric_version(candidate);
    let current = numeric_version(current);
    let len = candidate.len().max(current.len());
    for index in 0..len {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn installed_version(root: &Path) -> Option<String> {
    match (bundle_version(root), service_version(root)) {
        (Some(marker), Some(service)) if version_is_newer(&service, &marker) => Some(service),
        (Some(marker), _) => Some(marker),
        (None, service) => service,
    }
}

fn release_refresh_needed(candidate: &str, installed: Option<&str>) -> bool {
    installed
        .map(|current| version_is_newer(candidate, current))
        .unwrap_or(true)
}

fn pending_version(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(UPDATE_IN_PROGRESS_FILE))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn destination_refresh_needed(candidate: &str, destination: &Path) -> bool {
    if winws_in(destination).is_none() {
        return true;
    }
    let installed = installed_version(destination);
    if installed
        .as_deref()
        .is_some_and(|current| version_is_newer(current, candidate))
    {
        return false;
    }
    if let Some(pending) = pending_version(destination) {
        return !version_is_newer(&pending, candidate);
    }
    release_refresh_needed(candidate, installed.as_deref())
}

fn read_optional(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn packaged_refresh_needed(source: &Path, destination: &Path) -> bool {
    let Some(packaged) = bundle_version(source) else {
        return false;
    };
    destination_refresh_needed(&packaged, destination)
}

fn copy_packaged_dir(
    source: &Path,
    destination: &Path,
    relative: &Path,
    preserved_payloads: &[(&str, Vec<u8>)],
) -> AppResult<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let source_path = entry.path();
        let destination_path = destination.join(&name);
        let child_relative = relative.join(&name);
        if source_path.is_dir() {
            copy_packaged_dir(
                &source_path,
                &destination_path,
                &child_relative,
                preserved_payloads,
            )?;
            continue;
        }

        if child_relative == Path::new(BUNDLED_VERSION_FILE) {
            continue;
        }
        if relative == Path::new("lists")
            && USER_LISTS
                .iter()
                .any(|protected| name == std::ffi::OsStr::new(protected))
        {
            continue;
        }
        if relative == Path::new("bin")
            && preserved_payloads
                .iter()
                .any(|(protected, _)| name == std::ffi::OsStr::new(protected))
        {
            continue;
        }
        std::fs::copy(source_path, destination_path)?;
    }
    Ok(())
}

/// The install target when nothing is present yet: `%APPDATA%\FN\zapret`.
pub fn user_root(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(crate::config::data_dir(app)?.join("zapret"))
}

fn install_root(app: &AppHandle) -> AppResult<PathBuf> {
    user_root(app)
}

/// Resolve the active zapret layout, preferring an already-installed copy.
pub fn resolve_paths(app: &AppHandle) -> AppResult<ZapretPaths> {
    for root in candidate_roots(app) {
        if let Some(winws) = winws_in(&root) {
            let bin = winws.parent().unwrap_or(&root).to_path_buf();
            let lists = pick_lists_dir(&root);
            return Ok(ZapretPaths { root, bin, lists });
        }
    }
    let root = install_root(app)?;
    let bin = root.join("bin");
    let lists = root.join("lists");
    Ok(ZapretPaths { root, bin, lists })
}

/// Validate a user-selected Zapret folder and resolve its layout.
pub fn paths_for_root(root: PathBuf) -> AppResult<ZapretPaths> {
    let root = std::fs::canonicalize(root)?;
    let winws = winws_in(&root)
        .ok_or_else(|| AppError::Msg("В выбранной папке не найден bin\\winws.exe".into()))?;
    let bin = winws.parent().unwrap_or(&root).to_path_buf();
    let lists = pick_lists_dir(&root);
    Ok(ZapretPaths { root, bin, lists })
}

fn pick_lists_dir(root: &PathBuf) -> PathBuf {
    let lists = root.join("lists");
    if lists.is_dir() {
        lists
    } else {
        root.to_path_buf()
    }
}

pub fn is_installed(app: &AppHandle) -> bool {
    candidate_roots(app).iter().any(|r| winws_in(r).is_some())
}

fn install_bundle(source: &Path, destination: &Path) -> AppResult<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| AppError::Msg("Нет каталога для обновления".into()))?;
    std::fs::create_dir_all(parent)?;
    let backup = parent.join(".fn-zapret-previous");
    if backup.exists() {
        if destination.exists() {
            return Err(AppError::Msg(format!(
                "Осталась предыдущая копия Zapret: {}",
                backup.display()
            )));
        }
        std::fs::rename(&backup, destination)?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let staged = parent.join(format!(".fn-zapret-stage-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&staged)?;
    let result = (|| {
        let had_installation = destination.is_dir();
        if had_installation {
            crate::config::copy_dir_all(destination, &staged)?;
        }
        merge_packaged_bundle(source, &staged)?;
        if had_installation {
            std::fs::rename(destination, &backup)?;
        }
        if let Err(error) = std::fs::rename(&staged, destination) {
            if had_installation && std::fs::rename(&backup, destination).is_err() {
                return Err(AppError::Msg(format!(
                    "Сбой обновления: прежний Zapret сохранён в {}",
                    backup.display()
                )));
            }
            return Err(error.into());
        }
        if had_installation {
            let _ = std::fs::remove_dir_all(&backup);
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(staged);
    result
}

fn merge_packaged_bundle(source: &Path, destination: &Path) -> AppResult<()> {
    let next_version = bundle_version(source)
        .ok_or_else(|| AppError::Msg("Zapret bundle version marker is missing".into()))?;
    let had_runtime = winws_in(destination).is_some();
    // Reject a malformed upgrade before modifying the working installation.
    let engine = winws_in(source)
        .ok_or_else(|| AppError::Msg("В архиве отсутствует исполняемый файл Zapret".into()))?;
    if next_version.starts_with("2.")
        && (engine.file_name() != Some(std::ffi::OsStr::new("winws2.exe"))
            || !source.join("lua/zapret-lib.lua").is_file()
            || !source.join("lua/zapret-antidpi.lua").is_file()
            || !source.join("lua/blobs.lua").is_file()
            || !source.join("general.bat").is_file())
    {
        return Err(AppError::Msg(
            "Архив Zapret 2.x неполный: нужны winws2, Lua и general.bat".into(),
        ));
    }
    let update_checks_were_disabled = had_runtime
        && !destination
            .join("utils")
            .join("check_updates.enabled")
            .is_file();
    let preserved_payloads: Vec<(&str, Vec<u8>)> = ACTIVE_PAYLOADS
        .iter()
        .map(|name| {
            read_optional(&destination.join("bin").join(name))
                .map(|bytes| bytes.map(|bytes| (*name, bytes)))
        })
        .collect::<AppResult<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();

    if had_runtime && bundle_version(destination).is_none() {
        migrate_legacy_user_domains(source, destination)?;
    }

    let preserved_user_lists: Vec<(&str, Option<Vec<u8>>)> = USER_LISTS
        .iter()
        .map(|name| {
            read_optional(&destination.join("lists").join(name)).map(|bytes| (*name, bytes))
        })
        .collect::<AppResult<Vec<_>>>()?;

    std::fs::create_dir_all(destination)?;
    std::fs::write(destination.join(UPDATE_IN_PROGRESS_FILE), &next_version)?;
    copy_packaged_dir(source, destination, Path::new(""), &preserved_payloads)?;

    for (name, bytes) in preserved_payloads {
        std::fs::write(destination.join("bin").join(name), bytes)?;
    }
    for (name, contents) in preserved_user_lists {
        let path = destination.join("lists").join(name);
        match contents {
            Some(bytes) => std::fs::write(path, bytes)?,
            None if path.is_file() => std::fs::remove_file(path)?,
            None => {}
        }
    }
    if update_checks_were_disabled {
        let flag = destination.join("utils").join("check_updates.enabled");
        if flag.exists() {
            std::fs::remove_file(flag)?;
        }
    }

    let paths = ZapretPaths {
        root: destination.to_path_buf(),
        bin: destination.join("bin"),
        lists: pick_lists_dir(&destination.to_path_buf()),
    };
    ensure_user_lists(&paths)?;
    std::fs::write(destination.join(BUNDLED_VERSION_FILE), next_version)?;
    std::fs::remove_file(destination.join(UPDATE_IN_PROGRESS_FILE))?;
    Ok(())
}

fn migrate_legacy_user_domains(source: &Path, destination: &Path) -> AppResult<()> {
    let legacy_path = destination.join("lists").join("list-general.txt");
    if !legacy_path.is_file() {
        return Ok(());
    }

    let upstream =
        std::fs::read_to_string(source.join("lists").join("list-general.txt")).unwrap_or_default();
    let user_path = destination.join("lists").join("list-general-user.txt");
    let user = std::fs::read_to_string(&user_path).unwrap_or_default();
    let mut known: HashSet<String> = upstream
        .lines()
        .chain(user.lines())
        .map(|line| line.trim().to_ascii_lowercase())
        .collect();
    let legacy = std::fs::read_to_string(legacy_path)?;
    let mut additions = Vec::new();
    for line in legacy.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if known.insert(line.to_ascii_lowercase()) {
            additions.push(line.to_string());
        }
    }
    if additions.is_empty() {
        return Ok(());
    }

    std::fs::create_dir_all(user_path.parent().unwrap_or(destination))?;
    use std::io::Write;
    let mut output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&user_path)?;
    if !user.is_empty() && !user.ends_with('\n') {
        writeln!(output)?;
    }
    for domain in additions {
        writeln!(output, "{domain}")?;
    }
    Ok(())
}

// ---- Install / bootstrap ------------------------------------------------

pub async fn ensure_installed(app: &AppHandle) -> AppResult<InstallStatus> {
    let state = app.state::<AppState>();
    let _update_guard = state.zapret_update.lock().await;
    ensure_installed_locked(app).await
}

async fn ensure_installed_locked(app: &AppHandle) -> AppResult<InstallStatus> {
    let destination = install_root(app)?;
    if configured_root(app)
        .filter(|root| !same_path(root, &destination))
        .is_some_and(|root| winws_in(&root).is_some())
    {
        return Ok(InstallStatus {
            installed: true,
            stage: "выбранная папка готова".into(),
        });
    }

    if let Some(source) = packaged_root(app) {
        let packaged_version = bundle_version(&source);
        if packaged_refresh_needed(&source, &destination) {
            proc::log(app, MODULE, "Обновление встроенного комплекта Запрета…");
            let destination_clone = destination.clone();
            let repaired =
                tokio::task::spawn_blocking(move || install_bundle(&source, &destination_clone))
                    .await
                    .map_err(|e| AppError::Msg(e.to_string()))?;
            if let Err(error) = repaired {
                if winws_in(&destination).is_none() {
                    return Err(error);
                }
                proc::log(
                    app,
                    MODULE,
                    format!("Не удалось обновить Zapret, сохранён предыдущий: {error}"),
                );
            }
        }

        if winws_in(&destination).is_some() {
            if let Some(state) = app.try_state::<AppState>() {
                *state.zapret_tag.lock().unwrap() =
                    installed_version(&destination).or(packaged_version.clone());
            }
            proc::log(app, MODULE, "Встроенный комплект Запрета готов");
            let ready_version = installed_version(&destination).or(packaged_version);
            return Ok(InstallStatus {
                installed: true,
                stage: ready_version
                    .map(|version| format!("встроенный комплект готов ({version})"))
                    .unwrap_or_else(|| "встроенный комплект готов".into()),
            });
        }
    }

    if winws_in(&destination).is_some() {
        return Ok(InstallStatus {
            installed: true,
            stage: "готово".into(),
        });
    }

    proc::log(
        app,
        MODULE,
        "Бинарники не найдены — загрузка из резервного зеркала…",
    );
    let (tag, bytes) = github::download_latest_zapret().await?;
    proc::log(app, MODULE, format!("Загрузка релиза {tag}…"));

    let dest = destination;
    proc::log(app, MODULE, "Распаковка…");
    let dest_clone = dest.clone();
    let tag_for_marker = tag.clone();
    tokio::task::spawn_blocking(move || {
        install_downloaded_bundle(&bytes, &tag_for_marker, &dest_clone)
    })
    .await
    .map_err(|e| AppError::Msg(e.to_string()))??;

    if !is_installed(app) {
        return Err(AppError::BinaryMissing("winws.exe".into()));
    }

    if let Some(state) = app.try_state::<AppState>() {
        *state.zapret_tag.lock().unwrap() = Some(tag.clone());
    }
    proc::log(app, MODULE, format!("Установлен zapret {tag}"));
    Ok(InstallStatus {
        installed: true,
        stage: format!("установлено ({tag})"),
    })
}

// ---- Start / stop -------------------------------------------------------

pub async fn start(app: &AppHandle, strategy_id: &str) -> AppResult<()> {
    start_inner(app, strategy_id, false).await
}

/// Restores the concrete strategy that was running before a failed manual
/// Hydra scan. The scan owns its single-flight flag until restoration is
/// complete, so this is the only start path allowed to bypass that flag.
pub(crate) async fn restore_after_hydra_scan(app: &AppHandle, strategy_id: &str) -> AppResult<()> {
    start_inner(app, strategy_id, true).await
}

async fn start_inner(
    app: &AppHandle,
    strategy_id: &str,
    allow_during_hydra_scan: bool,
) -> AppResult<()> {
    let state = app.state::<AppState>();
    if !allow_during_hydra_scan
        && state
            .hydra_scan_running
            .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err(AppError::Msg(
            "Hydra: дождитесь завершения ручного подбора стратегии".into(),
        ));
    }
    let _update_guard = state.zapret_update.lock().await;
    // Re-check after waiting for the shared runtime lock: Hydra may have
    // started between the first check and lock acquisition.
    if !allow_during_hydra_scan
        && state
            .hydra_scan_running
            .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err(AppError::Msg(
            "Hydra: дождитесь завершения ручного подбора стратегии".into(),
        ));
    }
    ensure_installed_locked(app).await?;
    let paths = resolve_paths(app)?;
    if winws_in(&paths.root).is_none() {
        return Err(AppError::BinaryMissing("winws.exe".into()));
    }
    ensure_user_lists(&paths)?;

    // Stop any previous instance first (restart semantics).
    stop(app);

    let gaming = {
        let state = app.state::<AppState>();
        let cfg = state.config.lock().unwrap();
        cfg.zapret.gaming_mode
    };

    spawn_selected_strategy(app, &paths, strategy_id, gaming)?;
    let generation = state
        .zapret_generation
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
        + 1;
    confirm_started(app).await?;
    proc::emit_status(app, MODULE, true);
    monitor_exit(app.clone(), generation);
    Ok(())
}

pub fn stop(app: &AppHandle) {
    let state = app.state::<AppState>();
    state
        .zapret_generation
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    state
        .hydra_generation
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    state.zapret.lock().unwrap().stop();
    state.hydra.lock().unwrap().stop();
    *state.hydra_active_strategy_id.lock().unwrap() = None;
    state.hydra_active_target_hosts.lock().unwrap().clear();
    *state.active_strategy.lock().unwrap() = None;
    crate::tray::update_tooltip(app, None);
    proc::emit_status(app, MODULE, false);
}

fn spawn_selected_strategy(
    app: &AppHandle,
    paths: &ZapretPaths,
    strategy_id: &str,
    gaming: bool,
) -> AppResult<()> {
    let strategy_id = if paths.uses_v2() && !strategies::is_known_for_root(strategy_id, &paths.root)
    {
        "bat:general.bat"
    } else {
        strategy_id
    };
    let args = if strategies::is_batch(strategy_id) {
        strategies::build_batch_args(strategy_id, paths)?
    } else {
        strategies::build_args(strategy_id, paths, gaming)
    };

    proc::log(app, MODULE, format!("Запуск стратегии «{strategy_id}»"));
    let child = winws::spawn_child(app, MODULE, &paths.winws(), &args, &paths.bin)?;

    let state = app.state::<AppState>();
    state.zapret.lock().unwrap().child = Some(child);
    *state.active_strategy.lock().unwrap() = Some(strategy_id.to_string());
    Ok(())
}

pub(crate) fn ensure_user_lists(paths: &ZapretPaths) -> AppResult<()> {
    std::fs::create_dir_all(&paths.lists)?;
    for (name, contents) in [
        ("ipset-exclude-user.txt", "203.0.113.113/32\n"),
        (
            "list-general-user.txt",
            "# Never leave this file empty\ndomain.example.abc\n",
        ),
        ("list-exclude-user.txt", "domain.example.abc\n"),
    ] {
        let path = paths.lists.join(name);
        if !path.exists() {
            std::fs::write(path, contents)?;
        }
    }
    Ok(())
}

async fn confirm_started(app: &AppHandle) -> AppResult<()> {
    tokio::time::sleep(Duration::from_millis(800)).await;
    if app.state::<AppState>().zapret_running() {
        return Ok(());
    }
    *app.state::<AppState>().active_strategy.lock().unwrap() = None;
    let detail = app
        .state::<AppState>()
        .zapret_log
        .snapshot()
        .last()
        .cloned()
        .unwrap_or_else(|| "winws.exe завершился сразу после запуска".into());
    Err(AppError::Msg(format!("Запрет не запустился: {detail}")))
}

fn monitor_exit(app: AppHandle, generation: u64) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let state = app.state::<AppState>();
            if state
                .zapret_generation
                .load(std::sync::atomic::Ordering::Acquire)
                != generation
            {
                break;
            }
            if state.zapret_running() {
                continue;
            }

            // Claim this exact generation. A concurrent restart invalidates
            // the monitor and prevents it from clearing the new process state.
            if state
                .zapret_generation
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
            *state.active_strategy.lock().unwrap() = None;
            {
                state.config.lock().unwrap().zapret.enabled = false;
                let cfg = state.config.lock().unwrap().clone();
                let _ = crate::config::save(&app, &cfg);
            }
            proc::log(&app, MODULE, "Процесс winws.exe остановлен");
            proc::emit_status(&app, MODULE, false);
            break;
        }
    });
}

// ---- IPset --------------------------------------------------------------

fn ipset_file(paths: &ZapretPaths) -> PathBuf {
    let candidate = paths.lists.join("ipset-discord.txt");
    if candidate.exists() {
        candidate
    } else {
        // Create it under lists/ so future starts pick it up.
        candidate
    }
}

/// Append an IP/CIDR to the active ipset file and hot-restart zapret so the
/// new range takes effect. The entry is assumed pre-validated by the frontend.
pub async fn add_ipset_entry(app: &AppHandle, entry: &str) -> AppResult<()> {
    let paths = resolve_paths(app)?;
    std::fs::create_dir_all(&paths.lists)?;
    let file = ipset_file(&paths);

    // Skip duplicates.
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == entry) {
        proc::log(app, MODULE, format!("{entry} уже в IPset"));
        return Ok(());
    }

    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    if !existing.is_empty() && !existing.ends_with('\n') {
        writeln!(f)?;
    }
    writeln!(f, "{entry}")?;
    proc::log(app, MODULE, format!("IPset += {entry}"));

    // Soft restart so winws re-reads the ipset (it loads the file at startup).
    if app.state::<AppState>().zapret_running() {
        let active = app
            .state::<AppState>()
            .active_strategy
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| strategies::PROBE_ORDER[0].to_string());
        let gaming = app
            .state::<AppState>()
            .config
            .lock()
            .unwrap()
            .zapret
            .gaming_mode;
        stop(app);
        spawn_selected_strategy(app, &paths, &active, gaming)?;
        proc::emit_status(app, MODULE, true);
        proc::log(app, MODULE, "IPset перезагружен");
    }
    Ok(())
}

/// Append a user domain to the dedicated user host list.
pub async fn add_general_domain(app: &AppHandle, domain: &str) -> AppResult<()> {
    let paths = resolve_paths(app)?;
    ensure_user_lists(&paths)?;
    let file = paths.lists.join("list-general-user.txt");

    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    if existing
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case(domain))
    {
        proc::log(app, MODULE, format!("{domain} уже в list-general-user.txt"));
        return Ok(());
    }

    use std::io::Write;
    let mut output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    if !existing.is_empty() && !existing.ends_with('\n') {
        writeln!(output)?;
    }
    writeln!(output, "{domain}")?;
    proc::log(app, MODULE, format!("list-general-user.txt += {domain}"));

    if app.state::<AppState>().zapret_running() {
        let active = app
            .state::<AppState>()
            .active_strategy
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| strategies::PROBE_ORDER[0].to_string());
        let gaming = app
            .state::<AppState>()
            .config
            .lock()
            .unwrap()
            .zapret
            .gaming_mode;
        stop(app);
        spawn_selected_strategy(app, &paths, &active, gaming)?;
        confirm_started(app).await?;
        proc::emit_status(app, MODULE, true);
        proc::log(app, MODULE, "list-general-user.txt применён");
    }
    Ok(())
}

fn install_downloaded_bundle(bytes: &[u8], tag: &str, destination: &Path) -> AppResult<()> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let extracted =
        std::env::temp_dir().join(format!("fn-zapret-stage-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&extracted)?;
    let result = (|| {
        github::extract_zip(bytes, &extracted)?;
        std::fs::write(extracted.join(BUNDLED_VERSION_FILE), tag)?;
        install_bundle(&extracted, destination)
    })();
    let _ = std::fs::remove_dir_all(&extracted);
    result
}

// ---- Auto-update of strategy lists / ipsets -----------------------------

/// Re-download the release if a newer tag is available. Returns true if updated.
pub async fn update_lists(app: &AppHandle) -> AppResult<bool> {
    let (latest, bytes) = github::download_latest_zapret().await?;
    let state = app.state::<AppState>();
    let _update_guard = state.zapret_update.lock().await;
    let dest = install_root(app)?;
    if configured_root(app).is_some_and(|root| !same_path(&root, &dest)) {
        return Ok(false);
    }
    if state.zapret_running() || state.hydra_running() {
        return Ok(false);
    }
    let current = installed_version(&dest).or_else(|| state.zapret_tag.lock().unwrap().clone());

    if !destination_refresh_needed(&latest, &dest) {
        *state.zapret_tag.lock().unwrap() = current;
        return Ok(false);
    }

    proc::log(
        app,
        MODULE,
        format!("Доступно обновление списков: {latest}"),
    );
    let tag = latest;
    let tag_for_bundle = tag.clone();
    tokio::task::spawn_blocking(move || install_downloaded_bundle(&bytes, &tag_for_bundle, &dest))
        .await
        .map_err(|e| AppError::Msg(e.to_string()))??;

    if let Some(state) = app.try_state::<AppState>() {
        *state.zapret_tag.lock().unwrap() = Some(tag);
    }
    proc::log(app, MODULE, "Списки обновлены");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "fn-zapret-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn missing_user_lists_are_created_before_launch() {
        let root = temp_root("user-lists");
        let paths = ZapretPaths {
            bin: root.join("bin"),
            lists: root.join("lists"),
            root: root.clone(),
        };

        ensure_user_lists(&paths).expect("create user lists");

        for name in [
            "ipset-exclude-user.txt",
            "list-general-user.txt",
            "list-exclude-user.txt",
        ] {
            assert!(paths.lists.join(name).is_file(), "missing {name}");
        }
        std::fs::remove_dir_all(root).expect("cleanup test directory");
    }

    #[test]
    fn numeric_release_comparison_handles_the_legacy_suffix() {
        assert!(version_is_newer("1.10.0", "1.9.9d"));
        assert!(version_is_newer("v1.10.1", "1.10.0"));
        assert!(!version_is_newer("1.10.0", "1.10.0"));
        assert!(!version_is_newer("1.9.9d", "1.10.0"));
        assert!(release_refresh_needed("1.10.0", None));
        assert!(release_refresh_needed("1.10.0", Some("1.9.9d")));
        assert!(!release_refresh_needed("1.10.0", Some("1.10.0")));
        assert!(!release_refresh_needed("1.10.0", Some("1.11.0")));
    }

    #[test]
    fn markerless_newer_runtime_is_not_downgraded() {
        let root = temp_root("no-downgrade");
        let source = root.join("source");
        let destination = root.join("destination");
        std::fs::create_dir_all(source.join("bin")).unwrap();
        std::fs::create_dir_all(destination.join("bin")).unwrap();
        std::fs::write(source.join(BUNDLED_VERSION_FILE), "1.10.0").unwrap();
        std::fs::write(source.join("bin").join("winws.exe"), b"packaged").unwrap();
        std::fs::write(destination.join("bin").join("winws.exe"), b"newer").unwrap();
        std::fs::write(
            destination.join("service.bat"),
            "set \"LOCAL_VERSION=1.11.0\"\r\n",
        )
        .unwrap();

        assert_eq!(installed_version(&destination).as_deref(), Some("1.11.0"));
        assert!(!packaged_refresh_needed(&source, &destination));

        std::fs::write(
            destination.join("service.bat"),
            "set \"LOCAL_VERSION=1.9.9d\"\r\n",
        )
        .unwrap();
        assert!(packaged_refresh_needed(&source, &destination));

        std::fs::write(destination.join(BUNDLED_VERSION_FILE), "1.10.0").unwrap();
        std::fs::write(destination.join(UPDATE_IN_PROGRESS_FILE), "1.10.0").unwrap();
        assert!(packaged_refresh_needed(&source, &destination));

        std::fs::write(
            destination.join("service.bat"),
            "set \"LOCAL_VERSION=1.11.0\"\r\n",
        )
        .unwrap();
        assert!(!packaged_refresh_needed(&source, &destination));

        std::fs::write(destination.join(UPDATE_IN_PROGRESS_FILE), "1.11.0").unwrap();
        assert!(!destination_refresh_needed("1.10.0", &destination));
        assert!(destination_refresh_needed("1.11.0", &destination));

        std::fs::remove_dir_all(root).expect("cleanup test directory");
    }

    #[test]
    fn clean_install_ignores_bundled_user_list_placeholders() {
        let root = temp_root("clean-user-lists");
        let source = root.join("source");
        let destination = root.join("destination");
        std::fs::create_dir_all(source.join("bin")).unwrap();
        std::fs::create_dir_all(source.join("lists")).unwrap();
        std::fs::write(source.join(BUNDLED_VERSION_FILE), "1.10.0").unwrap();
        std::fs::write(source.join("bin").join("winws.exe"), b"packaged").unwrap();
        for name in USER_LISTS {
            std::fs::write(source.join("lists").join(name), b"bundled placeholder\n").unwrap();
        }

        merge_packaged_bundle(&source, &destination).unwrap();

        for name in USER_LISTS {
            let contents = std::fs::read_to_string(destination.join("lists").join(name)).unwrap();
            assert_ne!(contents, "bundled placeholder\n", "{name} was copied");
        }

        std::fs::remove_dir_all(root).expect("cleanup test directory");
    }

    #[test]
    fn packaged_upgrade_preserves_user_state_and_migrates_legacy_domains() {
        let root = temp_root("merge");
        let source = root.join("source");
        let destination = root.join("destination");
        for directory in [
            source.join("bin"),
            source.join("lists"),
            source.join("utils"),
            destination.join("bin"),
            destination.join("lists"),
            destination.join("utils"),
        ] {
            std::fs::create_dir_all(directory).unwrap();
        }

        std::fs::write(source.join(BUNDLED_VERSION_FILE), "1.10.0").unwrap();
        std::fs::write(source.join("bin").join("winws.exe"), b"new winws").unwrap();
        std::fs::write(
            source.join("bin").join("ACTIVE_DISCORD_UDP.bin"),
            b"new discord",
        )
        .unwrap();
        std::fs::write(source.join("bin").join("ACTIVE_GAME_UDP.bin"), b"new game").unwrap();
        std::fs::write(
            source.join("lists").join("list-general.txt"),
            "official.example\n",
        )
        .unwrap();
        std::fs::write(
            source.join("lists").join("ipset-exclude-user.txt"),
            "bundled ipset placeholder\n",
        )
        .unwrap();
        std::fs::write(
            source.join("lists").join("list-general-user.txt"),
            "bundled general placeholder\n",
        )
        .unwrap();
        std::fs::write(
            source.join("lists").join("list-exclude-user.txt"),
            "bundled exclude placeholder\n",
        )
        .unwrap();
        std::fs::write(
            source.join("utils").join("check_updates.enabled"),
            "enabled",
        )
        .unwrap();

        std::fs::write(destination.join("bin").join("winws.exe"), b"old winws").unwrap();
        std::fs::write(
            destination.join("bin").join("ACTIVE_DISCORD_UDP.bin"),
            b"custom discord",
        )
        .unwrap();
        std::fs::write(
            destination.join("lists").join("list-general.txt"),
            "official.example\nuser-added.example\n",
        )
        .unwrap();
        std::fs::write(
            destination.join("lists").join("list-general-user.txt"),
            "existing-user.example\n",
        )
        .unwrap();
        std::fs::write(
            destination.join("lists").join("ipset-exclude-user.txt"),
            "198.51.100.42/32\n",
        )
        .unwrap();
        std::fs::write(
            destination.join("lists").join("list-exclude-user.txt"),
            "excluded-user.example\n",
        )
        .unwrap();

        merge_packaged_bundle(&source, &destination).unwrap();

        assert_eq!(
            std::fs::read_to_string(destination.join(BUNDLED_VERSION_FILE)).unwrap(),
            "1.10.0"
        );
        assert_eq!(
            std::fs::read(destination.join("bin").join("winws.exe")).unwrap(),
            b"new winws"
        );
        assert_eq!(
            std::fs::read(destination.join("bin").join("ACTIVE_DISCORD_UDP.bin")).unwrap(),
            b"custom discord"
        );
        assert_eq!(
            std::fs::read(destination.join("bin").join("ACTIVE_GAME_UDP.bin")).unwrap(),
            b"new game"
        );
        assert!(!destination
            .join("utils")
            .join("check_updates.enabled")
            .exists());

        let user = std::fs::read_to_string(destination.join("lists").join("list-general-user.txt"))
            .unwrap();
        assert!(user.lines().any(|line| line == "existing-user.example"));
        assert!(user.lines().any(|line| line == "user-added.example"));
        assert!(!user.lines().any(|line| line == "official.example"));
        assert!(!user
            .lines()
            .any(|line| line == "bundled general placeholder"));
        assert_eq!(
            std::fs::read_to_string(destination.join("lists").join("ipset-exclude-user.txt"),)
                .unwrap(),
            "198.51.100.42/32\n"
        );
        assert_eq!(
            std::fs::read_to_string(destination.join("lists").join("list-exclude-user.txt"))
                .unwrap(),
            "excluded-user.example\n"
        );

        std::fs::remove_dir_all(root).expect("cleanup test directory");
    }
}
