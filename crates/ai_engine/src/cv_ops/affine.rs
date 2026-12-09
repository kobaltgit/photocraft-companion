use core_contracts::{CompanionError, Result};
use image::{GrayImage, Rgba, RgbaImage};

fn solve_3x3(mut a: [[f64; 4]; 3]) -> Result<[f64; 3]> {
    for col in 0..3 {
        let mut pivot_row = col;
        let mut best = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            if row[col].abs() > best {
                best = row[col].abs();
                pivot_row = r;
            }
        }
        if best < 1e-10 {
            return Err(CompanionError::AiEngine(
                "Singular linear system while solving 2D affine transform".into(),
            ));
        }
        a.swap(col, pivot_row);
        let diag = a[col][col];
        for item in a[col].iter_mut().skip(col) {
            *item /= diag;
        }
        let pivot_row_vals = a[col];
        for (r, row) in a.iter_mut().enumerate() {
            if r == col {
                continue;
            }
            let factor = row[col];
            for (cell, pivot_val) in row.iter_mut().zip(pivot_row_vals.iter()).skip(col) {
                *cell -= factor * *pivot_val;
            }
        }
    }
    Ok([a[0][3], a[1][3], a[2][3]])
}

/// Solves a least-squares 2D affine transform `[a, b, c, d, e, f]` mapping `src_pts` to `dst_pts`.
pub fn solve_affine_2d(src_pts: &[[f32; 2]], dst_pts: &[[f32; 2]]) -> Result<[f32; 6]> {
    if src_pts.len() != dst_pts.len() || src_pts.len() < 3 {
        return Err(CompanionError::AiEngine(
            "solve_affine_2d requires matching point arrays with at least 3 points".into(),
        ));
    }
    let mut ata = [[0.0f64; 3]; 3];
    let mut atbx = [0.0f64; 3];
    let mut atby = [0.0f64; 3];

    for (s, d) in src_pts.iter().zip(dst_pts.iter()) {
        let row = [s[0] as f64, s[1] as f64, 1.0];
        let dx = d[0] as f64;
        let dy = d[1] as f64;
        for i in 0..3 {
            atbx[i] += row[i] * dx;
            atby[i] += row[i] * dy;
            for j in 0..3 {
                ata[i][j] += row[i] * row[j];
            }
        }
    }

    let sol_x = solve_3x3([
        [ata[0][0], ata[0][1], ata[0][2], atbx[0]],
        [ata[1][0], ata[1][1], ata[1][2], atbx[1]],
        [ata[2][0], ata[2][1], ata[2][2], atbx[2]],
    ])?;
    let sol_y = solve_3x3([
        [ata[0][0], ata[0][1], ata[0][2], atby[0]],
        [ata[1][0], ata[1][1], ata[1][2], atby[1]],
        [ata[2][0], ata[2][1], ata[2][2], atby[2]],
    ])?;

    Ok([
        sol_x[0] as f32,
        sol_x[1] as f32,
        sol_x[2] as f32,
        sol_y[0] as f32,
        sol_y[1] as f32,
        sol_y[2] as f32,
    ])
}

/// Inverts a 2D affine matrix `[a, b, c, d, e, f]`.
pub fn invert_affine_2d(m: &[f32; 6]) -> Result<[f32; 6]> {
    let [a, b, c, d, e, f] = [
        m[0] as f64,
        m[1] as f64,
        m[2] as f64,
        m[3] as f64,
        m[4] as f64,
        m[5] as f64,
    ];
    let det = a * e - b * d;
    if det.abs() < 1e-10 {
        return Err(CompanionError::AiEngine(
            "Affine matrix is singular and cannot be inverted".into(),
        ));
    }
    let ia = e / det;
    let ib = -b / det;
    let id = -d / det;
    let ie = a / det;
    let ic = -(ia * c + ib * f);
    let if_ = -(id * c + ie * f);
    Ok([
        ia as f32, ib as f32, ic as f32, id as f32, ie as f32, if_ as f32,
    ])
}

#[inline]
fn sample_bilinear(img: &RgbaImage, sx: f32, sy: f32) -> [f32; 4] {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let x0 = (sx.floor() as i32).clamp(0, w - 1) as u32;
    let y0 = (sy.floor() as i32).clamp(0, h - 1) as u32;
    let x1 = (x0 + 1).min(img.width() - 1);
    let y1 = (y0 + 1).min(img.height() - 1);
    let fx = (sx - sx.floor()).clamp(0.0, 1.0);
    let fy = (sy - sy.floor()).clamp(0.0, 1.0);

    let p00 = img.get_pixel(x0, y0);
    let p10 = img.get_pixel(x1, y0);
    let p01 = img.get_pixel(x0, y1);
    let p11 = img.get_pixel(x1, y1);

    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
        let bot = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// Warps `src` into an `out_w x out_h` image using inverse affine mapping `dst_to_src`.
pub fn warp_rgba_affine(
    src: &RgbaImage,
    dst_to_src: &[f32; 6],
    out_w: u32,
    out_h: u32,
) -> Result<RgbaImage> {
    if out_w == 0 || out_h == 0 || src.width() == 0 || src.height() == 0 {
        return Err(CompanionError::AiEngine(
            "warp_rgba_affine requires non-zero dimensions".into(),
        ));
    }
    let mut out = RgbaImage::new(out_w, out_h);
    let max_x = src.width() as f32 - 0.5;
    let max_y = src.height() as f32 - 0.5;
    for oy in 0..out_h {
        for ox in 0..out_w {
            let sx = dst_to_src[0] * ox as f32 + dst_to_src[1] * oy as f32 + dst_to_src[2];
            let sy = dst_to_src[3] * ox as f32 + dst_to_src[4] * oy as f32 + dst_to_src[5];
            if sx < -0.5 || sy < -0.5 || sx > max_x || sy > max_y {
                continue;
            }
            let px = sample_bilinear(src, sx, sy);
            out.put_pixel(
                ox,
                oy,
                Rgba([
                    px[0].clamp(0.0, 255.0).round() as u8,
                    px[1].clamp(0.0, 255.0).round() as u8,
                    px[2].clamp(0.0, 255.0).round() as u8,
                    px[3].clamp(0.0, 255.0).round() as u8,
                ]),
            );
        }
    }
    Ok(out)
}

/// Aligns per-channel RGB mean of `target` toward `reference` with gain clamped to `0.85..=1.15`.
pub fn match_color_stats(
    reference: &RgbaImage,
    target: &RgbaImage,
    mask: Option<&GrayImage>,
) -> RgbaImage {
    let channel_means = |img: &RgbaImage, use_mask: bool| -> [f64; 3] {
        let mut sums = [0.0f64; 3];
        let mut count = 0.0f64;
        for y in 0..img.height() {
            for x in 0..img.width() {
                let p = img.get_pixel(x, y);
                if p[3] == 0 {
                    continue;
                }
                if use_mask {
                    if let Some(m) = mask {
                        if x < m.width() && y < m.height() && m.get_pixel(x, y)[0] == 0 {
                            continue;
                        }
                    }
                }
                sums[0] += p[0] as f64;
                sums[1] += p[1] as f64;
                sums[2] += p[2] as f64;
                count += 1.0;
            }
        }
        if count == 0.0 {
            [128.0; 3]
        } else {
            [sums[0] / count, sums[1] / count, sums[2] / count]
        }
    };

    let ref_mean = channel_means(reference, true);
    let tgt_mean = channel_means(target, true);
    let gains = [
        (ref_mean[0] / tgt_mean[0].max(1.0)).clamp(0.85, 1.15) as f32,
        (ref_mean[1] / tgt_mean[1].max(1.0)).clamp(0.85, 1.15) as f32,
        (ref_mean[2] / tgt_mean[2].max(1.0)).clamp(0.85, 1.15) as f32,
    ];

    let mut out = target.clone();
    for p in out.pixels_mut() {
        p[0] = (p[0] as f32 * gains[0]).clamp(0.0, 255.0).round() as u8;
        p[1] = (p[1] as f32 * gains[1]).clamp(0.0, 255.0).round() as u8;
        p[2] = (p[2] as f32 * gains[2]).clamp(0.0, 255.0).round() as u8;
    }
    out
}

/// Blends `patch` back onto `base` via `src_to_dst` affine mapping with feathering and optional mask.
pub fn blend_rgba_affine(
    base: &RgbaImage,
    patch: &RgbaImage,
    src_to_dst: &[f32; 6],
    strength: f32,
    feather: f32,
    selection_mask: Option<&GrayImage>,
) -> Result<RgbaImage> {
    if patch.width() == 0 || patch.height() == 0 {
        return Err(CompanionError::AiEngine(
            "blend_rgba_affine requires non-empty patch".into(),
        ));
    }
    let dst_to_src = invert_affine_2d(src_to_dst)?;
    let s = strength.clamp(0.0, 1.0);
    let mut out = base.clone();
    let pw = patch.width() as f32;
    let ph = patch.height() as f32;

    for dy in 0..base.height() {
        for dx in 0..base.width() {
            let sx = dst_to_src[0] * dx as f32 + dst_to_src[1] * dy as f32 + dst_to_src[2];
            let sy = dst_to_src[3] * dx as f32 + dst_to_src[4] * dy as f32 + dst_to_src[5];
            if sx < 0.0 || sy < 0.0 || sx >= pw || sy >= ph {
                continue;
            }
            let edge_dist = sx.min(pw - 1.0 - sx).min(sy).min(ph - 1.0 - sy);
            let w_feather = if feather > 0.0 {
                ((edge_dist + 0.5) / feather).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let sel_w = selection_mask
                .filter(|m| dx < m.width() && dy < m.height())
                .map(|m| m.get_pixel(dx, dy)[0] as f32 / 255.0)
                .unwrap_or(1.0);

            let sampled = sample_bilinear(patch, sx, sy);
            let alpha_w = s * w_feather * sel_w * (sampled[3] / 255.0);
            if alpha_w <= 0.0 {
                continue;
            }
            let bp = base.get_pixel(dx, dy);
            let nr = (bp[0] as f32 * (1.0 - alpha_w) + sampled[0] * alpha_w)
                .clamp(0.0, 255.0)
                .round() as u8;
            let ng = (bp[1] as f32 * (1.0 - alpha_w) + sampled[1] * alpha_w)
                .clamp(0.0, 255.0)
                .round() as u8;
            let nb = (bp[2] as f32 * (1.0 - alpha_w) + sampled[2] * alpha_w)
                .clamp(0.0, 255.0)
                .round() as u8;
            out.put_pixel(dx, dy, Rgba([nr, ng, nb, bp[3]]));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_solve_invert_warp_and_blend_affine() {
        let src = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [10.0, 10.0]];
        let dst = [[5.0, 7.0], [25.0, 7.0], [5.0, 27.0], [25.0, 27.0]];
        let m = solve_affine_2d(&src, &dst).unwrap();
        let inv = invert_affine_2d(&m).unwrap();
        let x = inv[0] * 25.0 + inv[1] * 27.0 + inv[2];
        let y = inv[3] * 25.0 + inv[4] * 27.0 + inv[5];
        assert!((x - 10.0).abs() < 1e-3);
        assert!((y - 10.0).abs() < 1e-3);

        let base = RgbaImage::from_pixel(32, 32, Rgba([10, 10, 10, 255]));
        let patch = RgbaImage::from_pixel(10, 10, Rgba([210, 110, 60, 255]));
        let warped = warp_rgba_affine(&patch, &inv, 32, 32).unwrap();
        assert_eq!(warped.get_pixel(15, 17)[0], 210);

        let blended = blend_rgba_affine(&base, &patch, &m, 1.0, 0.0, None).unwrap();
        assert_eq!(blended.get_pixel(15, 17)[0], 210);
        assert_eq!(blended.get_pixel(0, 0)[0], 10);
    }
}
