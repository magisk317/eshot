use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::ModelInfo;

pub async fn ensure_model(root: &Path, model: &ModelInfo) -> Result<PathBuf> {
    let target = root.join(&model.id);
    let archive = root.join(format!("{}.zip", model.id));
    let manifest = root.join(format!("{}.json", model.id));
    if target.is_dir() && manifest_matches(&manifest, model)? {
        return Ok(target);
    }
    tokio::fs::create_dir_all(root).await?;
    let response = reqwest::get(&model.archive_url)
        .await
        .context("download OCR model")?
        .error_for_status()?;
    let mut stream = response.bytes_stream();
    let mut file = tokio::fs::File::create(&archive).await?;
    while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
        file.write_all(&chunk?).await?;
    }
    file.flush().await?;
    let digest = sha256_file(&archive).await?;
    if digest != model.sha256 {
        bail!(
            "OCR model checksum mismatch: expected {}, got {}",
            model.sha256,
            digest
        );
    }
    let temp = root.join(format!("{}.partial", model.id));
    if temp.exists() {
        tokio::fs::remove_dir_all(&temp).await?;
    }
    tokio::fs::create_dir_all(&temp).await?;
    unpack_zip(&archive, &temp).await?;
    if target.exists() {
        tokio::fs::remove_dir_all(&target).await?;
    }
    tokio::fs::rename(&temp, &target).await?;
    tokio::fs::write(&manifest, serde_json::to_vec_pretty(model)?).await?;
    Ok(target)
}

fn manifest_matches(path: &Path, model: &ModelInfo) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice::<ModelInfo>(&bytes)
        .ok()
        .is_some_and(|found| {
            found.sha256 == model.sha256 && found.archive_url == model.archive_url
        }))
}

async fn sha256_file(path: &Path) -> Result<String> {
    let bytes = tokio::fs::read(path).await?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

async fn unpack_zip(archive: &Path, destination: &Path) -> Result<()> {
    let archive = archive.to_owned();
    let destination = destination.to_owned();
    tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(archive)?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let Some(name) = entry.enclosed_name() else {
                continue;
            };
            let output = destination.join(name);
            if entry.is_dir() {
                std::fs::create_dir_all(&output)?;
                continue;
            }
            if let Some(parent) = output.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(output)?;
            std::io::copy(&mut entry, &mut out)?;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(())
}
