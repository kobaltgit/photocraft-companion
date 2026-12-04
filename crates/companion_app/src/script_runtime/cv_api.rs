use super::session_store::ScriptSessionStore;
use ai_engine::cv_ops::{
    blend_rgba_affine, crop_rgba, decode_anchor_detections, invert_affine_2d, match_color_stats,
    reflect_pad_rgba, solve_affine_2d, warp_rgba_affine, AnchorGridSpec,
};
use rhai::{Array, Dynamic, Engine, EvalAltResult, Map, FLOAT};
use std::sync::{Arc, Mutex};

pub(crate) fn rt_err(msg: impl Into<String>) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(
        msg.into().into(),
        rhai::Position::NONE,
    ))
}

pub(crate) fn dyn_to_f32(d: &Dynamic) -> Option<f32> {
    if let Ok(v) = d.as_float() {
        Some(v as f32)
    } else if let Ok(v) = d.as_int() {
        Some(v as f32)
    } else {
        None
    }
}

pub(crate) fn dyn_to_u32(d: &Dynamic) -> Option<u32> {
    d.as_int().ok().filter(|&v| v >= 0).map(|v| v as u32)
}

fn parse_points_array(arr: &Array) -> std::result::Result<Vec<[f32; 2]>, Box<EvalAltResult>> {
    let mut pts = Vec::with_capacity(arr.len());
    for item in arr {
        let pair = item
            .clone()
            .into_array()
            .map_err(|_| rt_err("Point must be a 2-element [x, y] array"))?;
        if pair.len() != 2 {
            return Err(rt_err("Point must have exactly 2 coordinates"));
        }
        let x = dyn_to_f32(&pair[0]).ok_or_else(|| rt_err("Invalid point x coordinate"))?;
        let y = dyn_to_f32(&pair[1]).ok_or_else(|| rt_err("Invalid point y coordinate"))?;
        pts.push([x, y]);
    }
    Ok(pts)
}

fn parse_affine_matrix(arr: &Array) -> std::result::Result<[f32; 6], Box<EvalAltResult>> {
    if arr.len() != 6 {
        return Err(rt_err("Affine matrix must contain exactly 6 numbers"));
    }
    let mut out = [0.0f32; 6];
    for (i, item) in arr.iter().enumerate() {
        out[i] = dyn_to_f32(item).ok_or_else(|| rt_err("Invalid affine matrix coefficient"))?;
    }
    Ok(out)
}

fn affine_to_array(m: [f32; 6]) -> Array {
    m.iter().map(|&v| Dynamic::from(v as FLOAT)).collect()
}

pub(crate) fn register_cv_fns(engine: &mut Engine, store: &Arc<Mutex<ScriptSessionStore>>) {
    let s_pad = store.clone();
    engine.register_fn(
        "reflect_pad",
        move |img_h: i64, multiple: i64| -> std::result::Result<Map, Box<EvalAltResult>> {
            let mut guard = s_pad.lock().unwrap_or_else(|e| e.into_inner());
            let img = guard
                .get_image(img_h)
                .ok_or_else(|| rt_err(format!("Unknown image handle {img_h}")))?;
            let mult = u32::try_from(multiple).unwrap_or(1);
            let (padded, pl, pt) =
                reflect_pad_rgba(img, mult).map_err(|e| rt_err(e.to_string()))?;
            let out_h = guard.insert_image(padded);
            let mut map = Map::new();
            map.insert("img".into(), Dynamic::from(out_h));
            map.insert("pad_left".into(), Dynamic::from(pl as i64));
            map.insert("pad_top".into(), Dynamic::from(pt as i64));
            Ok(map)
        },
    );

    let s_crop = store.clone();
    engine.register_fn(
        "crop_img",
        move |img_h: i64,
              x: i64,
              y: i64,
              w: i64,
              h: i64|
              -> std::result::Result<i64, Box<EvalAltResult>> {
            if x < 0 || y < 0 || w < 0 || h < 0 {
                return Err(rt_err("crop_img coordinates and size must be non-negative"));
            }
            let mut guard = s_crop.lock().unwrap_or_else(|e| e.into_inner());
            let img = guard
                .get_image(img_h)
                .ok_or_else(|| rt_err(format!("Unknown image handle {img_h}")))?;
            let cropped = crop_rgba(img, x as u32, y as u32, w as u32, h as u32)
                .map_err(|e| rt_err(e.to_string()))?;
            Ok(guard.insert_image(cropped))
        },
    );

    let s_dec = store.clone();
    engine.register_fn(
        "decode_anchors",
        move |tensor_h: i64, cfg: Map| -> std::result::Result<Array, Box<EvalAltResult>> {
            let mut spec = AnchorGridSpec::default();
            if let Some(arr) = cfg.get("strides").and_then(|d| d.clone().into_array().ok()) {
                spec.strides = arr.iter().filter_map(dyn_to_u32).collect();
            }
            if let Some(v) = cfg
                .get("cls_prefix")
                .and_then(|d| d.clone().into_string().ok())
            {
                spec.cls_prefix = v;
            }
            if let Some(v) = cfg.get("obj_prefix") {
                spec.obj_prefix = if v.is_unit() {
                    None
                } else {
                    v.clone().into_string().ok()
                };
            }
            if let Some(v) = cfg
                .get("bbox_prefix")
                .and_then(|d| d.clone().into_string().ok())
            {
                spec.bbox_prefix = v;
            }
            if let Some(v) = cfg.get("kps_prefix") {
                spec.kps_prefix = if v.is_unit() {
                    None
                } else {
                    v.clone().into_string().ok()
                };
            }
            if let Some(v) = cfg
                .get("score_mode")
                .and_then(|d| d.clone().into_string().ok())
            {
                spec.score_mode = v;
            }
            if let Some(v) = cfg.get("num_landmarks").and_then(dyn_to_u32) {
                spec.num_landmarks = v as usize;
            }
            if let Some(v) = cfg.get("exp_wh").and_then(|d| d.as_bool().ok()) {
                spec.exp_wh = v;
            }
            if let Some(v) = cfg.get("score_threshold").and_then(dyn_to_f32) {
                spec.score_threshold = v;
            }
            if let Some(v) = cfg.get("nms_threshold").and_then(dyn_to_f32) {
                spec.nms_threshold = v;
            }
            if let Some(v) = cfg.get("top_k").and_then(dyn_to_u32) {
                spec.top_k = v as usize;
            }
            if let Some(v) = cfg.get("input_width").and_then(dyn_to_u32) {
                spec.input_width = v;
            }
            if let Some(v) = cfg.get("input_height").and_then(dyn_to_u32) {
                spec.input_height = v;
            }

            let dets = {
                let guard = s_dec.lock().unwrap_or_else(|e| e.into_inner());
                let tensors = guard
                    .get_tensors(tensor_h)
                    .ok_or_else(|| rt_err(format!("Unknown tensor handle {tensor_h}")))?;
                decode_anchor_detections(tensors, &spec).map_err(|e| rt_err(e.to_string()))?
            };

            let out = dets
                .into_iter()
                .map(|d| {
                    let mut m = Map::new();
                    m.insert("x1".into(), Dynamic::from(d.x1 as FLOAT));
                    m.insert("y1".into(), Dynamic::from(d.y1 as FLOAT));
                    m.insert("x2".into(), Dynamic::from(d.x2 as FLOAT));
                    m.insert("y2".into(), Dynamic::from(d.y2 as FLOAT));
                    m.insert("score".into(), Dynamic::from(d.score as FLOAT));
                    let kps: Array = d
                        .landmarks
                        .into_iter()
                        .map(|[lx, ly]| {
                            Dynamic::from_array(vec![
                                Dynamic::from(lx as FLOAT),
                                Dynamic::from(ly as FLOAT),
                            ])
                        })
                        .collect();
                    m.insert("landmarks".into(), Dynamic::from_array(kps));
                    Dynamic::from_map(m)
                })
                .collect();
            Ok(out)
        },
    );

    engine.register_fn(
        "solve_affine",
        move |src_pts: Array, dst_pts: Array| -> std::result::Result<Array, Box<EvalAltResult>> {
            let s = parse_points_array(&src_pts)?;
            let d = parse_points_array(&dst_pts)?;
            let m = solve_affine_2d(&s, &d).map_err(|e| rt_err(e.to_string()))?;
            Ok(affine_to_array(m))
        },
    );

    engine.register_fn(
        "invert_affine",
        move |m: Array| -> std::result::Result<Array, Box<EvalAltResult>> {
            let mat = parse_affine_matrix(&m)?;
            let inv = invert_affine_2d(&mat).map_err(|e| rt_err(e.to_string()))?;
            Ok(affine_to_array(inv))
        },
    );

    let s_warp = store.clone();
    engine.register_fn(
        "warp_affine",
        move |img_h: i64,
              inv_m: Array,
              w: i64,
              h: i64|
              -> std::result::Result<i64, Box<EvalAltResult>> {
            if w <= 0 || h <= 0 {
                return Err(rt_err("warp_affine requires positive output dimensions"));
            }
            let mat = parse_affine_matrix(&inv_m)?;
            let mut guard = s_warp.lock().unwrap_or_else(|e| e.into_inner());
            let img = guard
                .get_image(img_h)
                .ok_or_else(|| rt_err(format!("Unknown image handle {img_h}")))?;
            let warped = warp_rgba_affine(img, &mat, w as u32, h as u32)
                .map_err(|e| rt_err(e.to_string()))?;
            Ok(guard.insert_image(warped))
        },
    );

    let s_color = store.clone();
    engine.register_fn(
        "match_color",
        move |ref_h: i64, target_h: i64| -> std::result::Result<i64, Box<EvalAltResult>> {
            let mut guard = s_color.lock().unwrap_or_else(|e| e.into_inner());
            let ref_img = guard
                .get_image(ref_h)
                .ok_or_else(|| rt_err(format!("Unknown reference image handle {ref_h}")))?;
            let tgt_img = guard
                .get_image(target_h)
                .ok_or_else(|| rt_err(format!("Unknown target image handle {target_h}")))?;
            let matched = match_color_stats(ref_img, tgt_img, None);
            Ok(guard.insert_image(matched))
        },
    );

    let s_blend = store.clone();
    engine.register_fn(
        "blend_affine",
        move |base_h: i64,
              patch_h: i64,
              m: Array,
              strength: FLOAT,
              feather: FLOAT,
              mask_h: i64|
              -> std::result::Result<i64, Box<EvalAltResult>> {
            let mat = parse_affine_matrix(&m)?;
            let mut guard = s_blend.lock().unwrap_or_else(|e| e.into_inner());
            let base = guard
                .get_image(base_h)
                .ok_or_else(|| rt_err(format!("Unknown base image handle {base_h}")))?;
            let patch = guard
                .get_image(patch_h)
                .ok_or_else(|| rt_err(format!("Unknown patch image handle {patch_h}")))?;
            let mask = if mask_h >= 0 {
                guard.get_mask(mask_h)
            } else {
                None
            };
            let blended =
                blend_rgba_affine(base, patch, &mat, strength as f32, feather as f32, mask)
                    .map_err(|e| rt_err(e.to_string()))?;
            Ok(guard.insert_image(blended))
        },
    );
}
