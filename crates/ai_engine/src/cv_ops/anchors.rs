use core_contracts::{CompanionError, Result};
use std::collections::HashMap;

/// Declarative specification for decoding multi-stride anchor-grid detector outputs.
#[derive(Debug, Clone)]
pub struct AnchorGridSpec {
    pub strides: Vec<u32>,
    pub cls_prefix: String,
    pub obj_prefix: Option<String>,
    pub bbox_prefix: String,
    pub kps_prefix: Option<String>,
    pub score_mode: String,
    pub num_landmarks: usize,
    pub exp_wh: bool,
    pub score_threshold: f32,
    pub nms_threshold: f32,
    pub top_k: usize,
    pub input_width: u32,
    pub input_height: u32,
}

impl Default for AnchorGridSpec {
    fn default() -> Self {
        Self {
            strides: vec![8, 16, 32],
            cls_prefix: "cls".to_string(),
            obj_prefix: Some("obj".to_string()),
            bbox_prefix: "bbox".to_string(),
            kps_prefix: Some("kps".to_string()),
            score_mode: "cls_times_obj".to_string(),
            num_landmarks: 5,
            exp_wh: true,
            score_threshold: 0.6,
            nms_threshold: 0.3,
            top_k: 50,
            input_width: 0,
            input_height: 0,
        }
    }
}

/// Single decoded detection box with optional 2D landmarks.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorDetection {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub score: f32,
    pub landmarks: Vec<[f32; 2]>,
}

fn find_stride_tensor<'a>(
    tensors: &'a HashMap<String, (Vec<usize>, Vec<f32>)>,
    prefix: &str,
    stride: u32,
) -> Option<&'a (Vec<usize>, Vec<f32>)> {
    tensors
        .get(&format!("{prefix}_{stride}"))
        .or_else(|| tensors.get(&format!("{prefix}{stride}")))
}

fn resolve_grid_dims(
    shape: &[usize],
    num_cells: usize,
    stride: u32,
    spec: &AnchorGridSpec,
) -> Result<(usize, usize)> {
    if shape.len() == 4 && shape[2] > 0 && shape[3] > 0 {
        return Ok((shape[3], shape[2]));
    }
    if spec.input_width > 0 && spec.input_height > 0 && stride > 0 {
        let gw = (spec.input_width.div_ceil(stride)) as usize;
        let gh = (spec.input_height.div_ceil(stride)) as usize;
        if gw * gh == num_cells {
            return Ok((gw, gh));
        }
    }
    let side = (num_cells as f64).sqrt().round() as usize;
    if side * side == num_cells && side > 0 {
        return Ok((side, side));
    }
    Err(CompanionError::AiEngine(format!(
        "Cannot infer grid dimensions for {num_cells} cells at stride {stride}"
    )))
}

fn iou(a: &AnchorDetection, b: &AnchorDetection) -> f32 {
    let ix1 = a.x1.max(b.x1);
    let iy1 = a.y1.max(b.y1);
    let ix2 = a.x2.min(b.x2);
    let iy2 = a.y2.min(b.y2);
    let iw = (ix2 - ix1).max(0.0);
    let ih = (iy2 - iy1).max(0.0);
    let inter = iw * ih;
    let area_a = (a.x2 - a.x1).max(0.0) * (a.y2 - a.y1).max(0.0);
    let area_b = (b.x2 - b.x1).max(0.0) * (b.y2 - b.y1).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 1e-6 {
        0.0
    } else {
        inter / union
    }
}

/// Decodes multi-stride anchor-grid detections and applies non-maximum suppression.
pub fn decode_anchor_detections(
    tensors: &HashMap<String, (Vec<usize>, Vec<f32>)>,
    spec: &AnchorGridSpec,
) -> Result<Vec<AnchorDetection>> {
    let mut candidates = Vec::new();

    for &stride in &spec.strides {
        let (cls_shape, cls_data) = find_stride_tensor(tensors, &spec.cls_prefix, stride)
            .ok_or_else(|| {
                CompanionError::AiEngine(format!(
                    "Missing classification tensor for prefix '{}' stride {}",
                    spec.cls_prefix, stride
                ))
            })?;
        let (_, bbox_data) =
            find_stride_tensor(tensors, &spec.bbox_prefix, stride).ok_or_else(|| {
                CompanionError::AiEngine(format!(
                    "Missing bbox tensor for prefix '{}' stride {}",
                    spec.bbox_prefix, stride
                ))
            })?;
        let obj_data = spec
            .obj_prefix
            .as_deref()
            .and_then(|p| find_stride_tensor(tensors, p, stride))
            .map(|(_, d)| d.as_slice());
        let kps_data = spec
            .kps_prefix
            .as_deref()
            .and_then(|p| find_stride_tensor(tensors, p, stride))
            .map(|(_, d)| d.as_slice());

        let num_cells = bbox_data.len() / 4;
        if num_cells == 0 {
            continue;
        }
        let (gw, gh) = resolve_grid_dims(cls_shape, num_cells, stride, spec)?;
        let cls_channels = (cls_data.len() / num_cells).max(1);
        let kps_stride = spec.num_landmarks * 2;
        let stride_f = stride as f32;

        for idx in 0..num_cells.min(gw * gh) {
            let cls_score = cls_data[idx * cls_channels].clamp(0.0, 1.0);
            let obj_score = obj_data
                .and_then(|d| d.get(idx))
                .copied()
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);

            let score = match spec.score_mode.as_str() {
                "cls_only" => cls_score,
                "sqrt_cls_times_obj" => (cls_score * obj_score).sqrt(),
                _ => cls_score * obj_score,
            };
            if score < spec.score_threshold {
                continue;
            }

            let gx = (idx % gw) as f32;
            let gy = (idx / gw) as f32;
            let b_off = idx * 4;
            let cx = (gx + bbox_data[b_off]) * stride_f;
            let cy = (gy + bbox_data[b_off + 1]) * stride_f;
            let bw = if spec.exp_wh {
                bbox_data[b_off + 2].min(10.0).exp() * stride_f
            } else {
                bbox_data[b_off + 2].max(0.0) * stride_f
            };
            let bh = if spec.exp_wh {
                bbox_data[b_off + 3].min(10.0).exp() * stride_f
            } else {
                bbox_data[b_off + 3].max(0.0) * stride_f
            };

            let mut landmarks = Vec::with_capacity(spec.num_landmarks);
            if let Some(kd) = kps_data {
                let k_off = idx * kps_stride;
                if k_off + kps_stride <= kd.len() {
                    for k in 0..spec.num_landmarks {
                        let lx = (gx + kd[k_off + k * 2]) * stride_f;
                        let ly = (gy + kd[k_off + k * 2 + 1]) * stride_f;
                        landmarks.push([lx, ly]);
                    }
                }
            }

            candidates.push(AnchorDetection {
                x1: cx - bw * 0.5,
                y1: cy - bh * 0.5,
                x2: cx + bw * 0.5,
                y2: cy + bh * 0.5,
                score,
                landmarks,
            });
        }
    }

    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut kept = Vec::new();
    for det in candidates {
        if kept.iter().all(|k| iou(k, &det) <= spec.nms_threshold) {
            kept.push(det);
            if spec.top_k > 0 && kept.len() >= spec.top_k {
                break;
            }
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_anchor_detections_and_nms() {
        let mut tensors = HashMap::new();
        tensors.insert(
            "cls_8".to_string(),
            (vec![1, 4, 1], vec![0.9, 0.85, 0.1, 0.2]),
        );
        tensors.insert(
            "obj_8".to_string(),
            (vec![1, 4, 1], vec![1.0, 1.0, 1.0, 1.0]),
        );
        tensors.insert(
            "bbox_8".to_string(),
            (
                vec![1, 4, 4],
                vec![
                    0.5, 0.5, 1.0, 1.0, -0.45, 0.5, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                    0.0,
                ],
            ),
        );
        let spec = AnchorGridSpec {
            strides: vec![8],
            kps_prefix: None,
            num_landmarks: 0,
            exp_wh: false,
            score_threshold: 0.5,
            nms_threshold: 0.4,
            ..Default::default()
        };
        let dets = decode_anchor_detections(&tensors, &spec).unwrap();
        assert_eq!(dets.len(), 1);
        assert!((dets[0].score - 0.9).abs() < 1e-5);
    }
}
