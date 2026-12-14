use anyhow::{Result, bail};
use image::{ImageBuffer, Rgba, RgbaImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawPixelFormat {
    Bgrx8888,
    Rgbx8888,
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub scale: f64,
    pub format: RawPixelFormat,
    pub pixels: Vec<u8>,
}

impl CapturedFrame {
    pub fn to_rgba(&self) -> Result<RgbaImage> {
        let required = self.stride as usize * self.height as usize;
        if self.pixels.len() < required {
            bail!("KWin frame is short: {} < {}", self.pixels.len(), required);
        }
        let mut output = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(self.width, self.height);
        for y in 0..self.height {
            let row = &self.pixels[y as usize * self.stride as usize..];
            for x in 0..self.width {
                let src = &row[x as usize * 4..x as usize * 4 + 4];
                let pixel = match self.format {
                    RawPixelFormat::Bgrx8888 => [src[2], src[1], src[0], 255],
                    RawPixelFormat::Rgbx8888 => [src[0], src[1], src[2], 255],
                };
                output.put_pixel(x, y, Rgba(pixel));
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_bgrx_with_stride() {
        let frame = CapturedFrame {
            width: 1,
            height: 1,
            stride: 8,
            scale: 1.0,
            format: RawPixelFormat::Bgrx8888,
            pixels: vec![3, 2, 1, 0, 0, 0, 0, 0],
        };
        assert_eq!(frame.to_rgba().unwrap().get_pixel(0, 0).0, [1, 2, 3, 255]);
    }
}
