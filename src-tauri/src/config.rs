use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ZapretConfig {
    pub strategy_id: String,
    pub folder_path: Option<String>,
    pub gaming_mode: bool,
    pub auto_update: bool,
    pub auto_ipset: bool,
    pub enabled: bool,
}

impl Default for ZapretConfig {
    fn default() -> Self {
        Self {
            strategy_id: "bat:general.bat".into(),
            folder_path: None,
            gaming_mode: false,
            auto_update: true,
            auto_ipset: true,
            enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TgwsConfig {
    pub host: String,
    pub port: u16,
    pub secret: String,
    pub enabled: bool,
}

impl Default for TgwsConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 2222,
            secret: String::new(),
            enabled: false,
        }
    }
}

/// Kept for backwards-compatible config parsing. FN 0.5.9 always normalizes
/// this value to `Manual`: Hydra is started only by the explicit rescan
/// button and never by a startup, network, health-check, or watchdog loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Auto,
    #[default]
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HydraConfig {
    /// How often the health-check loop probes the active strategy.
    /// Exposed here (rather than a bare constant) because the task spec
    /// calls this out as user-configurable — Stage 4 wires up an actual
    /// setter; until then it's editable by hand in config.json.
    pub healthcheck_interval_secs: u64,
    pub mode: Mode,
}

impl Default for HydraConfig {
    fn default() -> Self {
        Self {
            healthcheck_interval_secs: 180,
            mode: Mode::Manual,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub zapret: ZapretConfig,
    pub tgws: TgwsConfig,
    pub hydra: HydraConfig,
}

/// Root data directory for FN: `%APPDATA%\FN`.
///
/// Note: the spec text mentions `%APPDATA%/NetShield`, but the rename brief
/// says the new name "FN" must be used everywhere including configs, so we
/// keep everything under `FN` for consistency.
pub fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    let base = app
        .path()
        .config_dir()
        .map_err(|e| crate::error::AppError::Msg(e.to_string()))?;
    let dir = base.join("FN");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn config_path(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(data_dir(app)?.join("config.json"))
}

pub fn load(app: &AppHandle) -> AppConfig {
    let config = match config_path(app).and_then(|p| Ok(std::fs::read_to_string(p)?)) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    };
    normalize_runtime_config(config)
}

fn normalize_runtime_config(mut config: AppConfig) -> AppConfig {
    // 0.5.8 exposed two independent automatic selectors. A persisted
    // `strategyId: auto` starts the old blocking probe from the main toggle,
    // while `hydra.mode: auto` enables startup/network/health-check rescans.
    // From 0.5.9 Hydra is deliberately button-only and the regular Zapret
    // switch always launches one concrete BAT strategy.
    if config.zapret.strategy_id == "auto" {
        config.zapret.strategy_id = "bat:general.bat".into();
        // Do not silently launch a newly-migrated strategy at Windows login.
        config.zapret.enabled = false;
    }
    config.hydra.mode = Mode::Manual;
    config
}

pub fn save(app: &AppHandle, cfg: &AppConfig) -> AppResult<()> {
    let path = config_path(app)?;
    let text = serde_json::to_string_pretty(cfg)?;
    std::fs::write(path, text)?;
    Ok(())
}

pub fn copy_dir_all(source: &std::path::Path, destination: &std::path::Path) -> AppResult<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_dir_all(&source_path, &destination_path)?;
        } else {
            std::fs::copy(&source_path, &destination_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_automatic_selectors_to_manual_mode() {
        let mut config = AppConfig::default();
        config.zapret.strategy_id = "auto".into();
        config.zapret.enabled = true;
        config.hydra.mode = Mode::Auto;

        let migrated = normalize_runtime_config(config);

        assert_eq!(migrated.zapret.strategy_id, "bat:general.bat");
        assert!(!migrated.zapret.enabled);
        assert_eq!(migrated.hydra.mode, Mode::Manual);
    }

    #[test]
    fn preserves_selected_strategy_across_config_reload() {
        let mut config = AppConfig::default();
        config.zapret.strategy_id = "bat:general (ALT11).bat".into();

        let json = serde_json::to_string(&config).expect("serialize config");
        let restored: AppConfig = serde_json::from_str(&json).expect("deserialize config");
        let restored = normalize_runtime_config(restored);

        assert_eq!(restored.zapret.strategy_id, "bat:general (ALT11).bat");
    }
}
