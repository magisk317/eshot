use image::{RgbaImage, imageops};

pub fn crop_rgba(image: &RgbaImage, x: u32, y: u32, width: u32, height: u32) -> RgbaImage {
    let x = x.min(image.width());
    let y = y.min(image.height());
    let right = x.saturating_add(width).min(image.width());
    let bottom = y.saturating_add(height).min(image.height());
    imageops::crop_imm(
        image,
        x,
        y,
        right.saturating_sub(x),
        bottom.saturating_sub(y),
    )
    .to_image()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn clamps_crop_to_image() {
        let image = RgbaImage::from_pixel(4, 3, Rgba([1, 2, 3, 4]));
        assert_eq!(crop_rgba(&image, 3, 2, 9, 9).dimensions(), (1, 1));
    }
}
