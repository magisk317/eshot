pub mod downloader;

use std::path::Path;

use anyhow::{Context, Result};
use image::{RgbaImage, imageops};
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub archive_url: String,
    pub sha256: String,
}

pub fn default_model() -> ModelInfo {
    ModelInfo {
        id: "ppocr-v6-small".into(),
        archive_url:
            "https://github.com/xushengfeng/eSearch-OCR/releases/download/4.0.0/ppocr_v6_small.zip"
                .into(),
        sha256: "2e36eb4c59f57cd53d2324665887c0b20f08fad7002e6b2237045a55d590fb92".into(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct OcrResult {
    pub text: String,
}

pub struct OcrEngine {
    pub model_dir: std::path::PathBuf,
}

impl OcrEngine {
    pub async fn ensure_model(&self) -> Result<std::path::PathBuf> {
        downloader::ensure_model(&self.model_dir, &default_model()).await
    }

    pub async fn recognize(&self, image: &RgbaImage) -> Result<OcrResult> {
        let model_dir = self.ensure_model().await?;
        let det = find_model(&model_dir, &["ppocr6_small_det.onnx", "det.onnx"])?;
        let rec = find_model(&model_dir, &["ppocr6_small_rec.onnx", "rec.onnx"])?;
        let dictionary = find_model(&model_dir, &["dic.txt", "ppocr_keys_v1.txt"])
            .and_then(|path| std::fs::read_to_string(path).context("read OCR dictionary"))?;
        let env = ort::init()
            .with_name("eshot")
            .with_telemetry(false)
            .build()
            .map_err(ort_error)?;
        let mut det_session = Session::builder(&env)
            .map_err(ort_error)?
            .with_intra_threads(1)
            .map_err(ort_error)?
            .with_inter_threads(1)
            .map_err(ort_error)?
            .commit_from_file(&det)
            .map_err(ort_error)?;
        let mut rec_session = Session::builder(&env)
            .map_err(ort_error)?
            .with_intra_threads(1)
            .map_err(ort_error)?
            .with_inter_threads(1)
            .map_err(ort_error)?
            .commit_from_file(&rec)
            .map_err(ort_error)?;
        let (resized, det_data) = preprocess_det(image);
        let det_h = resized.height() as usize;
        let det_w = resized.width() as usize;
        let det_input =
            Tensor::from_array(([1usize, 3, det_h, det_w], det_data)).map_err(ort_error)?;
        let det_outputs = det_session
            .run(ort::inputs![det_input])
            .map_err(ort_error)?;
        let (_, det_values) = det_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(ort_error)?;
        let boxes = connected_boxes(
            det_values,
            det_h / 4,
            det_w / 4,
            image.width(),
            image.height(),
            resized.width(),
            resized.height(),
        );
        let mut lines = Vec::new();
        for rect in boxes {
            let crop =
                imageops::crop_imm(image, rect.0, rect.1, rect.2.max(1), rect.3.max(1)).to_image();
            let (width, rec_data) = preprocess_rec(&crop);
            let input =
                Tensor::from_array(([1usize, 3, 48usize, width], rec_data)).map_err(ort_error)?;
            let outputs = rec_session.run(ort::inputs![input]).map_err(ort_error)?;
            let (_, values) = outputs[0].try_extract_tensor::<f32>().map_err(ort_error)?;
            lines.push(ctc_decode(values, &dictionary));
        }
        Ok(OcrResult {
            text: lines.join("\n"),
        })
    }
}

fn ort_error<E: std::fmt::Display>(error: E) -> anyhow::Error {
    anyhow::anyhow!(error.to_string())
}

fn preprocess_det(image: &RgbaImage) -> (RgbaImage, Vec<f32>) {
    let max_side = 960u32;
    let scale = (max_side as f32 / image.width().max(image.height()) as f32).min(1.0);
    let mut width = ((image.width() as f32 * scale) as u32).max(32);
    let mut height = ((image.height() as f32 * scale) as u32).max(32);
    width = (width / 32) * 32;
    height = (height / 32) * 32;
    width = width.max(32);
    height = height.max(32);
    let resized = imageops::resize(image, width, height, imageops::FilterType::Lanczos3);
    let mut data = vec![0.0; (width * height * 3) as usize];
    for c in 0..3 {
        for y in 0..height {
            for x in 0..width {
                let p = resized.get_pixel(x, y).0[c];
                data[c * (width * height) as usize + (y * width + x) as usize] =
                    (p as f32 / 255.0 - 0.5) / 0.5;
            }
        }
    }
    (resized, data)
}

fn preprocess_rec(image: &RgbaImage) -> (usize, Vec<f32>) {
    let ratio = image.width() as f32 / image.height().max(1) as f32;
    let width = ((48.0 * ratio).ceil() as usize).clamp(16, 320);
    let resized = imageops::resize(image, width as u32, 48, imageops::FilterType::Lanczos3);
    let mut data = vec![0.0; 3 * 48 * width];
    for c in 0..3 {
        for y in 0..48 {
            for x in 0..width {
                let p = resized.get_pixel(x as u32, y).0[c];
                data[c * 48 * width + y as usize * width + x] = (p as f32 / 255.0 - 0.5) / 0.5;
            }
        }
    }
    (width, data)
}

fn connected_boxes(
    values: &[f32],
    height: usize,
    width: usize,
    source_width: u32,
    source_height: u32,
    resized_width: u32,
    resized_height: u32,
) -> Vec<(u32, u32, u32, u32)> {
    let threshold = 0.3;
    let mut seen = vec![false; width * height];
    let mut boxes = Vec::new();
    for sy in 0..height {
        for sx in 0..width {
            let index = sy * width + sx;
            if seen[index] || values.get(index).copied().unwrap_or(0.0) < threshold {
                continue;
            }
            seen[index] = true;
            let mut queue = vec![(sx, sy)];
            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut count = 0usize;
            while let Some((x, y)) = queue.pop() {
                count += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx >= width || ny >= height {
                        continue;
                    }
                    let ni = ny * width + nx;
                    if !seen[ni] && values.get(ni).copied().unwrap_or(0.0) >= threshold {
                        seen[ni] = true;
                        queue.push((nx, ny));
                    }
                }
            }
            if count < 4 {
                continue;
            }
            let x =
                (min_x as u32 * resized_width / width as u32).min(resized_width.saturating_sub(1));
            let y = (min_y as u32 * resized_height / height as u32)
                .min(resized_height.saturating_sub(1));
            let right =
                (((max_x + 1) as u32 * resized_width / width as u32) + 2).min(resized_width);
            let bottom =
                (((max_y + 1) as u32 * resized_height / height as u32) + 2).min(resized_height);
            let ox = x * source_width / resized_width.max(1);
            let oy = y * source_height / resized_height.max(1);
            let oright = right * source_width / resized_width.max(1);
            let obottom = bottom * source_height / resized_height.max(1);
            boxes.push((
                ox,
                oy,
                oright.saturating_sub(ox),
                obottom.saturating_sub(oy),
            ));
        }
    }
    boxes.sort_by_key(|(_, y, _, _)| *y);
    boxes
}

fn ctc_decode(values: &[f32], dictionary: &str) -> String {
    let chars: Vec<char> = dictionary
        .lines()
        .filter_map(|line| line.chars().next())
        .collect();
    if values.is_empty() {
        return String::new();
    }
    let classes = 18_710usize;
    let steps = values.len() / classes;
    let mut previous = 0usize;
    let mut text = String::new();
    for step in 0..steps {
        let row = &values[step * classes..(step + 1) * classes];
        let (index, probability) = row
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(index, probability)| (index, *probability))
            .unwrap_or((0, 0.0));
        if index != 0
            && index != previous
            && probability >= 0.2
            && let Some(character) = chars.get(index - 1)
        {
            text.push(*character);
        }
        previous = index;
    }
    text
}

fn find_model(root: &Path, names: &[&str]) -> Result<std::path::PathBuf> {
    for name in names {
        if root.join(name).exists() {
            return Ok(root.join(name));
        }
    }
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir()
            && let Ok(found) = find_model(&path, names)
        {
            return Ok(found);
        }
    }
    anyhow::bail!(
        "OCR model files {:?} not found under {}",
        names,
        root.display()
    )
}

pub fn model_manifest(path: &Path) -> Result<ModelInfo> {
    let bytes = std::fs::read(path).context("read OCR model manifest")?;
    serde_json::from_slice(&bytes).context("parse OCR model manifest")
}
