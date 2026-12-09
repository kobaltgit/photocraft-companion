use super::cv_api::{dyn_to_f32, dyn_to_u32, register_cv_fns, rt_err};
use super::session_store::ScriptSessionStore;
use ai_engine::cv_ops::rgba_to_nchw_f32;
use ai_engine::AiEngine;
use core_contracts::{
    AiPipelineConfig, AiTask, ExecutionProviderPreference, NormalizationMode, PluginManifest,
};
use rhai::{Dynamic, Engine, EvalAltResult, Map};
use std::sync::{Arc, Mutex};

fn parse_norm_mode(opts: &Map) -> NormalizationMode {
    let val = opts
        .get("normalize")
        .and_then(|d| d.clone().into_string().ok());
    match val.as_deref() {
        Some("centered") => NormalizationMode::Centered,
        Some("minus_one_to_one") => NormalizationMode::MinusOneToOne,
        Some("raw_255") => NormalizationMode::Raw255,
        Some("image_net") => NormalizationMode::ImageNet,
        _ => NormalizationMode::ZeroToOne,
    }
}

fn parse_exec_provider(opts: &Map) -> ExecutionProviderPreference {
    let val = opts
        .get("execution_provider")
        .and_then(|d| d.clone().into_string().ok());
    match val.as_deref() {
        Some("cpu") => ExecutionProviderPreference::Cpu,
        Some("direct_ml") => ExecutionProviderPreference::DirectMl,
        _ => ExecutionProviderPreference::Auto,
    }
}

/// Builds a sandboxed Rhai engine wired with native Rust image, mask, CV, and AI handles.
pub fn build_script_engine(
    store: Arc<Mutex<ScriptSessionStore>>,
    ai_engine: Arc<AiEngine>,
    manifest: Arc<PluginManifest>,
    src_img_handle: i64,
    mask_handle: Option<i64>,
    sub_action_id: Option<String>,
    params: Option<serde_json::Value>,
) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_expr_depths(64, 64);
    engine.set_max_operations(500_000);

    register_context_fns(
        &mut engine,
        &store,
        src_img_handle,
        mask_handle,
        sub_action_id,
        params,
    );
    register_ai_fns(&mut engine, &store, ai_engine, manifest);
    register_cv_fns(&mut engine, &store);

    engine
}

fn register_context_fns(
    engine: &mut Engine,
    store: &Arc<Mutex<ScriptSessionStore>>,
    src_img_handle: i64,
    mask_handle: Option<i64>,
    sub_action_id: Option<String>,
    params: Option<serde_json::Value>,
) {
    engine.register_fn("source_img", move || -> i64 { src_img_handle });
    let mask_h_val = mask_handle.unwrap_or(-1);
    engine.register_fn("selection_mask", move || -> i64 { mask_h_val });
    let has_sel = mask_handle.is_some();
    engine.register_fn("has_selection", move || -> bool { has_sel });

    let store_mask = store.clone();
    engine.register_fn("mask_value_at", move |mask_h: i64, x: i64, y: i64| -> i64 {
        if mask_h < 0 || x < 0 || y < 0 {
            return 0;
        }
        let guard = store_mask.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mask) = guard.get_mask(mask_h) else {
            return 0;
        };
        if (x as u32) < mask.width() && (y as u32) < mask.height() {
            mask.get_pixel(x as u32, y as u32)[0] as i64
        } else {
            0
        }
    });

    let sub_str = sub_action_id.unwrap_or_default();
    engine.register_fn("sub_action", move || -> String { sub_str.clone() });

    let params_val = params.unwrap_or_else(|| serde_json::Value::Object(Default::default()));
    engine.register_fn("params", move || -> Dynamic {
        rhai::serde::to_dynamic(&params_val).unwrap_or_else(|_| Dynamic::from(Map::new()))
    });

    let store_w = store.clone();
    engine.register_fn("img_width", move |h: i64| -> i64 {
        let guard = store_w.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_image(h).map(|i| i.width() as i64).unwrap_or(0)
    });
    let store_h = store.clone();
    engine.register_fn("img_height", move |h: i64| -> i64 {
        let guard = store_h.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_image(h).map(|i| i.height() as i64).unwrap_or(0)
    });

    let store_clone = store.clone();
    engine.register_fn(
        "clone_img",
        move |h: i64| -> std::result::Result<i64, Box<EvalAltResult>> {
            let mut guard = store_clone.lock().unwrap_or_else(|e| e.into_inner());
            let img = guard
                .get_image(h)
                .cloned()
                .ok_or_else(|| rt_err(format!("Unknown image handle {h}")))?;
            Ok(guard.insert_image(img))
        },
    );

    let store_out = store.clone();
    engine.register_fn(
        "set_output_img",
        move |h: i64| -> std::result::Result<(), Box<EvalAltResult>> {
            let mut guard = store_out.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.set_output_handle(h) {
                return Err(rt_err(format!(
                    "Cannot set unknown image handle {h} as output"
                )));
            }
            Ok(())
        },
    );
}

fn register_ai_fns(
    engine: &mut Engine,
    store: &Arc<Mutex<ScriptSessionStore>>,
    ai_engine: Arc<AiEngine>,
    manifest: Arc<PluginManifest>,
) {
    let ai_has = ai_engine.clone();
    let man_has = manifest.clone();
    engine.register_fn("has_model", move |role: &str| -> bool {
        let Some(req) = man_has.model_by_role(role) else {
            return false;
        };
        ai_has
            .resolve_model_with_aux(req, man_has.plugin_dir.as_deref(), Some(&man_has.id))
            .is_some()
    });

    let store_t = store.clone();
    let ai_t = ai_engine.clone();
    let man_t = manifest.clone();
    engine.register_fn(
        "ai_run_tensors",
        move |role: &str, img_h: i64, opts: Map| -> std::result::Result<i64, Box<EvalAltResult>> {
            let req = man_t
                .model_by_role(role)
                .ok_or_else(|| rt_err(format!("Model role '{role}' not declared in manifest")))?;
            let model_path = ai_t
                .resolve_model_with_aux(req, man_t.plugin_dir.as_deref(), Some(&man_t.id))
                .ok_or_else(|| {
                    rt_err(format!(
                        "Model '{}' for role '{role}' not installed",
                        req.name
                    ))
                })?;

            let img = {
                let guard = store_t.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .get_image(img_h)
                    .cloned()
                    .ok_or_else(|| rt_err(format!("Unknown image handle {img_h}")))?
            };

            let norm = parse_norm_mode(&opts);
            let force_cpu = parse_exec_provider(&opts) == ExecutionProviderPreference::Cpu;
            let input_data = rgba_to_nchw_f32(&img, &norm);
            let shape = [1usize, 3, img.height() as usize, img.width() as usize];
            let outputs = ai_t
                .run_named_tensors(&model_path, input_data, shape, force_cpu)
                .map_err(|e| rt_err(format!("ai_run_tensors failed: {e}")))?;

            let mut guard = store_t.lock().unwrap_or_else(|e| e.into_inner());
            Ok(guard.insert_tensors(outputs))
        },
    );

    let store_i = store.clone();
    let ai_i = ai_engine;
    let man_i = manifest;
    engine.register_fn(
        "ai_run_image",
        move |role: &str, img_h: i64, opts: Map| -> std::result::Result<i64, Box<EvalAltResult>> {
            let req = man_i
                .model_by_role(role)
                .ok_or_else(|| rt_err(format!("Model role '{role}' not declared in manifest")))?;
            let model_path = ai_i
                .resolve_model_with_aux(req, man_i.plugin_dir.as_deref(), Some(&man_i.id))
                .ok_or_else(|| {
                    rt_err(format!(
                        "Model '{}' for role '{role}' not installed",
                        req.name
                    ))
                })?;

            let img = {
                let guard = store_i.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .get_image(img_h)
                    .cloned()
                    .ok_or_else(|| rt_err(format!("Unknown image handle {img_h}")))?
            };

            let task_str = opts.get("task").and_then(|d| d.clone().into_string().ok());
            let task = match task_str.as_deref() {
                Some("super_resolution") => AiTask::SuperResolution,
                _ => AiTask::ImageToImage,
            };
            let cfg = AiPipelineConfig {
                task: task.clone(),
                scale: opts.get("scale").and_then(dyn_to_u32),
                tile_size: opts.get("tile_size").and_then(dyn_to_u32),
                tile_pad: opts.get("tile_pad").and_then(dyn_to_u32),
                normalize: Some(parse_norm_mode(&opts)),
                input_size: None,
                output_type: None,
                execution_provider: Some(parse_exec_provider(&opts)),
                pad_multiple: opts.get("pad_multiple").and_then(dyn_to_u32),
                blend_strength: opts.get("blend_strength").and_then(dyn_to_f32),
            };

            let result_img = match task {
                AiTask::SuperResolution => ai_i.execute_super_resolution(&model_path, &img, &cfg),
                _ => ai_i.execute_image_to_image(&model_path, &img, &cfg),
            }
            .map_err(|e| rt_err(format!("ai_run_image failed: {e}")))?;

            let mut guard = store_i.lock().unwrap_or_else(|e| e.into_inner());
            Ok(guard.insert_image(result_img))
        },
    );
}
