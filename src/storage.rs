use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::{AppConfig, AppPaths, RetentionMode};

#[derive(Debug, Clone)]
pub struct RecentItem {
    pub path: PathBuf,
    pub pinned: bool,
}

pub struct Storage {
    paths: AppPaths,
    config: AppConfig,
}

impl Storage {
    pub fn new(paths: AppPaths, config: AppConfig) -> Result<Self> {
        std::fs::create_dir_all(&paths.runtime)?;
        if config.retention_mode == RetentionMode::Persistent {
            std::fs::create_dir_all(&paths.state)?;
        }
        Ok(Self { paths, config })
    }

    pub fn image_dir(&self) -> &Path {
        match self.config.retention_mode {
            RetentionMode::Session => &self.paths.runtime,
            RetentionMode::Persistent => &self.paths.state,
        }
    }

    pub fn save_image(&self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        std::fs::create_dir_all(self.image_dir())?;
        let path = self.image_dir().join(name);
        let temp = path.with_extension("tmp");
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, &path)?;
        Ok(path)
    }

    pub fn clear_session(&self) -> Result<()> {
        if self.config.retention_mode == RetentionMode::Session && self.paths.runtime.exists() {
            for entry in std::fs::read_dir(&self.paths.runtime)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_file() {
                    std::fs::remove_file(path)?;
                }
            }
        }
        Ok(())
    }

    pub fn trim_recent(&self) -> Result<()> {
        let mut files: Vec<_> = std::fs::read_dir(self.image_dir())?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
            .collect();
        files.sort_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
        let keep = self.config.recent_limit;
        if files.len() > keep {
            let remove_count = files.len() - keep;
            for entry in files.into_iter().take(remove_count) {
                std::fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn session_images_are_removed_on_clear() {
        let dir = tempdir().unwrap();
        let paths = AppPaths {
            config: dir.path().join("config.toml"),
            state: dir.path().join("state"),
            runtime: dir.path().join("runtime"),
            cache: dir.path().join("cache"),
        };
        let storage = Storage::new(paths, AppConfig::default()).unwrap();
        let image = storage.save_image("one.png", b"image").unwrap();
        assert!(image.exists());
        storage.clear_session().unwrap();
        assert!(!image.exists());
    }
}
