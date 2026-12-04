use core_contracts::{CompanionError, NormalizationMode, Result};
use image::{Rgba, RgbaImage};

const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// Encodes a single 8-bit channel value according to the specified tensor normalization mode.
pub fn encode_pixel_channel(val: u8, channel: usize, mode: &NormalizationMode) -> f32 {
    let f = val as f32;
    match mode {
        NormalizationMode::ZeroToOne => f / 255.0,
        NormalizationMode::Centered => f / 255.0 - 0.5,
        NormalizationMode::MinusOneToOne => (f / 255.0) * 2.0 - 1.0,
        NormalizationMode::Raw255 => f,
        NormalizationMode::ImageNet => {
            let idx = channel.min(2);
            (f / 255.0 - IMAGENET_MEAN[idx]) / IMAGENET_STD[idx]
        }
    }
}

/// Decodes a floating-point model output channel value back into 0..=255 u8.
pub fn decode_pixel_channel(val: f32, channel: usize, mode: &NormalizationMode) -> u8 {
    match mode {
        NormalizationMode::ZeroToOne | NormalizationMode::Centered => {
            let clamped = match mode {
                NormalizationMode::Centered => val.clamp(-0.5, 0.5) + 0.5,
                _ => val.clamp(0.0, 1.0),
            };
            (clamped * 255.0).round() as u8
        }
        NormalizationMode::MinusOneToOne => {
            ((val.clamp(-1.0, 1.0) + 1.0) * 0.5 * 255.0).round() as u8
        }
        NormalizationMode::Raw255 => val.clamp(0.0, 255.0).round() as u8,
        NormalizationMode::ImageNet => {
            let idx = channel.min(2);
            let unscaled = val * IMAGENET_STD[idx] + IMAGENET_MEAN[idx];
            (unscaled.clamp(0.0, 1.0) * 255.0).round() as u8
        }
    }
}

/// Converts an RGBA image to a planar NCHW `[1, 3, H, W]` f32 buffer using `mode`.
pub fn rgba_to_nchw_f32(img: &RgbaImage, mode: &NormalizationMode) -> Vec<f32> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let stride = w * h;
    let mut buf = vec![0.0f32; 3 * stride];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let p = img.get_pixel(x as u32, y as u32);
            buf[idx] = encode_pixel_channel(p[0], 0, mode);
            buf[stride + idx] = encode_pixel_channel(p[1], 1, mode);
            buf[2 * stride + idx] = encode_pixel_channel(p[2], 2, mode);
        }
    }
    buf
}

/// Converts a planar NCHW `[1, 3, H, W]` f32 buffer back into an `RgbaImage`.
pub fn nchw_f32_to_rgba(
    data: &[f32],
    w: u32,
    h: u32,
    mode: &NormalizationMode,
    alpha_source: Option<&RgbaImage>,
) -> Result<RgbaImage> {
    let stride = (w as usize)
        .checked_mul(h as usize)
        .ok_or_else(|| CompanionError::AiEngine("Image dimensions overflow".into()))?;
    if data.len() < stride * 3 {
        return Err(CompanionError::AiEngine(format!(
            "NCHW buffer too small: expected {}, got {}",
            stride * 3,
            data.len()
        )));
    }
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let r = decode_pixel_channel(data[idx], 0, mode);
            let g = decode_pixel_channel(data[stride + idx], 1, mode);
            let b = decode_pixel_channel(data[2 * stride + idx], 2, mode);
            let a = alpha_source
                .filter(|src| src.width() == w && src.height() == h)
                .map(|src| src.get_pixel(x, y)[3])
                .unwrap_or(255);
            out.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }
    Ok(out)
}

#[inline]
fn reflect_coord(idx: i64, len: u32) -> u32 {
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len as i64 - 1);
    let mut v = idx.rem_euclid(period);
    if v >= len as i64 {
        v = period - v;
    }
    v as u32
}

/// Symmetrically reflection-pads an image so width and height are multiples of `multiple`.
/// Returns `(padded_image, pad_left, pad_top)`.
pub fn reflect_pad_rgba(img: &RgbaImage, multiple: u32) -> Result<(RgbaImage, u32, u32)> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(CompanionError::AiEngine(
            "Cannot reflect-pad image with zero width or height".into(),
        ));
    }
    if multiple <= 1 {
        return Ok((img.clone(), 0, 0));
    }
    let target_w = w.div_ceil(multiple) * multiple;
    let target_h = h.div_ceil(multiple) * multiple;
    if target_w == w && target_h == h {
        return Ok((img.clone(), 0, 0));
    }

    let pad_left = (target_w - w) / 2;
    let pad_top = (target_h - h) / 2;
    let mut out = RgbaImage::new(target_w, target_h);
    for py in 0..target_h {
        let sy = reflect_coord(py as i64 - pad_top as i64, h);
        for px in 0..target_w {
            let sx = reflect_coord(px as i64 - pad_left as i64, w);
            out.put_pixel(px, py, *img.get_pixel(sx, sy));
        }
    }
    Ok((out, pad_left, pad_top))
}

/// Crops an `RgbaImage` region with explicit bounds checking.
pub fn crop_rgba(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Result<RgbaImage> {
    let end_x = x
        .checked_add(w)
        .ok_or_else(|| CompanionError::AiEngine("Crop X+W overflow".into()))?;
    let end_y = y
        .checked_add(h)
        .ok_or_else(|| CompanionError::AiEngine("Crop Y+H overflow".into()))?;
    if end_x > img.width() || end_y > img.height() {
        return Err(CompanionError::AiEngine(format!(
            "Crop rect ({x}, {y}, {w}, {h}) exceeds image bounds {}x{}",
            img.width(),
            img.height()
        )));
    }
    Ok(image::imageops::crop_imm(img, x, y, w, h).to_image())
}

/// Blends `processed` RGB onto `orig` by `strength` (`0.0..=1.0`) while preserving `orig` alpha.
pub fn blend_rgb_preserving_alpha(
    orig: &RgbaImage,
    processed: &RgbaImage,
    strength: f32,
) -> RgbaImage {
    let s = strength.clamp(0.0, 1.0);
    let mut blended = orig.clone();
    let w = orig.width().min(processed.width());
    let h = orig.height().min(processed.height());
    for y in 0..h {
        for x in 0..w {
            let op = orig.get_pixel(x, y);
            let pp = processed.get_pixel(x, y);
            let r = (op[0] as f32 * (1.0 - s) + pp[0] as f32 * s)
                .clamp(0.0, 255.0)
                .round() as u8;
            let g = (op[1] as f32 * (1.0 - s) + pp[1] as f32 * s)
                .clamp(0.0, 255.0)
                .round() as u8;
            let b = (op[2] as f32 * (1.0 - s) + pp[2] as f32 * s)
                .clamp(0.0, 255.0)
                .round() as u8;
            blended.put_pixel(x, y, Rgba([r, g, b, op[3]]));
        }
    }
    blended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_minus_one_to_one_encode_decode_roundtrip() {
        for v in [0u8, 64, 128, 192, 255] {
            let enc = encode_pixel_channel(v, 0, &NormalizationMode::MinusOneToOne);
            assert!((-1.0..=1.0).contains(&enc));
            let dec = decode_pixel_channel(enc, 0, &NormalizationMode::MinusOneToOne);
            assert!((dec as i16 - v as i16).abs() <= 1);
        }
        assert_eq!(
            encode_pixel_channel(0, 0, &NormalizationMode::MinusOneToOne),
            -1.0
        );
        assert_eq!(
            encode_pixel_channel(255, 0, &NormalizationMode::MinusOneToOne),
            1.0
        );
        assert_eq!(
            decode_pixel_channel(-1.0, 0, &NormalizationMode::MinusOneToOne),
            0
        );
        assert_eq!(
            decode_pixel_channel(1.0, 0, &NormalizationMode::MinusOneToOne),
            255
        );
    }

    #[test]
    fn test_reflect_pad_handles_zero_and_small_images() {
        let empty = RgbaImage::new(0, 10);
        assert!(reflect_pad_rgba(&empty, 64).is_err());

        let one_by_one = RgbaImage::from_pixel(1, 1, Rgba([42, 84, 126, 255]));
        let (padded, px, py) = reflect_pad_rgba(&one_by_one, 8).unwrap();
        assert_eq!(padded.width(), 8);
        assert_eq!(padded.height(), 8);
        assert_eq!(px, 3);
        assert_eq!(py, 3);
        assert_eq!(padded.get_pixel(0, 0), &Rgba([42, 84, 126, 255]));

        let rect = RgbaImage::from_pixel(5, 3, Rgba([10, 20, 30, 255]));
        let (padded_r, pl, pt) = reflect_pad_rgba(&rect, 8).unwrap();
        assert_eq!(padded_r.width(), 8);
        assert_eq!(padded_r.height(), 8);
        let cropped = crop_rgba(&padded_r, pl, pt, 5, 3).unwrap();
        assert_eq!(cropped, rect);
    }
}
