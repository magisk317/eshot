use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RetentionMode {
    #[default]
    Session,
    Persistent,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AfterCaptureAction {
    #[default]
    ActionBar,
    Save,
    Copy,
    Pin,
    Ocr,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub hotkey_enabled: bool,
    pub retention_mode: RetentionMode,
    pub recent_limit: usize,
    pub model_dir: Option<PathBuf>,
    pub default_after_capture: AfterCaptureAction,
    pub pin_opacity: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "ALT+C".into(),
            hotkey_enabled: true,
            retention_mode: RetentionMode::Session,
            recent_limit: 20,
            model_dir: None,
            default_after_capture: AfterCaptureAction::ActionBar,
            pin_opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config: PathBuf,
    pub state: PathBuf,
    pub runtime: PathBuf,
    pub cache: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let dirs = ProjectDirs::from("io", "magisk317", "eshot")
            .context("cannot determine XDG project directories")?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("eshot");
        Ok(Self {
            config: dirs.config_dir().join("config.toml"),
            state: dirs.data_local_dir().to_path_buf(),
            runtime,
            cache: dirs.cache_dir().to_path_buf(),
        })
    }
}

pub fn load(paths: &AppPaths) -> Result<AppConfig> {
    if !paths.config.exists() {
        return Ok(AppConfig::default());
    }
    let bytes =
        std::fs::read(&paths.config).with_context(|| format!("read {}", paths.config.display()))?;
    toml::from_slice(&bytes).context("parse config.toml")
}

pub fn save(paths: &AppPaths, config: &AppConfig) -> Result<()> {
    if let Some(parent) = paths.config.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = toml::to_string_pretty(config)?;
    let temp = paths.config.with_extension("toml.tmp");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(temp, &paths.config)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_mvp_contract() {
        let config = AppConfig::default();
        assert_eq!(config.hotkey, "ALT+C");
        assert_eq!(config.retention_mode, RetentionMode::Session);
        assert_eq!(config.recent_limit, 20);
    }
}
