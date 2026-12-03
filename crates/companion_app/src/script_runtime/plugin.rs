use super::host_api::build_script_engine;
use super::session_store::ScriptSessionStore;
use ai_engine::plugin_adapter::bake_layer_offset_onto_canvas;
use ai_engine::AiEngine;
use core_contracts::{CompanionError, Plugin, PluginContext, PluginManifest, PluginResult, Result};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tracing::info;

/// Universal runtime for `PluginType::Script` executing Rhai orchestrators in background workers.
pub struct GenericScriptPlugin {
    manifest: Arc<PluginManifest>,
    engine: Arc<AiEngine>,
}

impl GenericScriptPlugin {
    pub fn new(manifest: PluginManifest, engine: Arc<AiEngine>) -> Self {
        Self {
            manifest: Arc::new(manifest),
            engine,
        }
    }

    fn resolve_entrypoint(&self, plugin_dir: &Path) -> Result<std::path::PathBuf> {
        let ep = self
            .manifest
            .entrypoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                CompanionError::Plugin(format!(
                    "Script plugin '{}' has no entrypoint configured",
                    self.manifest.id
                ))
            })?;

        if ep.starts_with('/')
            || ep.starts_with('\\')
            || ep.contains("..")
            || Path::new(ep).is_absolute()
        {
            return Err(CompanionError::Plugin(format!(
                "Unsafe script entrypoint path '{}'",
                ep
            )));
        }

        let path = plugin_dir.join(ep);
        if !path.is_file() {
            return Err(CompanionError::Plugin(format!(
                "Script entrypoint '{}' not found in {}",
                ep,
                plugin_dir.display()
            )));
        }
        Ok(path)
    }

    fn verify_required_models(&self) -> Result<()> {
        for model_req in self.manifest.models.iter().filter(|m| m.required) {
            if self
                .engine
                .resolve_model_with_aux(
                    model_req,
                    self.manifest.plugin_dir.as_deref(),
                    Some(&self.manifest.id),
                )
                .is_none()
            {
                return Err(CompanionError::Plugin(format!(
                    "Required model '{}' (with any extra_files) not found for '{}'",
                    model_req.name, self.manifest.name
                )));
            }
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl Plugin for GenericScriptPlugin {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn execute(&self, ctx: &PluginContext) -> Result<PluginResult> {
        info!(
            "Executing Script plugin '{}' [{}]",
            self.manifest.name, self.manifest.id
        );

        let plugin_dir = self
            .manifest
            .plugin_dir
            .as_deref()
            .unwrap_or(&ctx.plugin_dir);
        let script_path = self.resolve_entrypoint(plugin_dir)?;
        self.verify_required_models()?;

        let script_src = std::fs::read_to_string(&script_path).map_err(|e| {
            CompanionError::Plugin(format!(
                "Failed to read script '{}': {e}",
                script_path.display()
            ))
        })?;

        let (input_img, selection_mask) = if ctx.document.has_selection {
            ctx.client.copy_active_layer_and_selection_mask().await?
        } else {
            let img = ctx.client.copy_active_layer_image().await?;
            (img, None)
        };

        let ai_clone = self.engine.clone();
        let manifest_clone = self.manifest.clone();
        let sub_action = ctx.sub_action_id.clone();
        let params = ctx.params.clone();
        let script_name = script_path.display().to_string();

        let processed_img = tokio::task::spawn_blocking(move || -> Result<image::RgbaImage> {
            let store = Arc::new(Mutex::new(ScriptSessionStore::new()));
            let (src_h, mask_h) = {
                let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
                let sh = guard.insert_image(input_img);
                let mh = selection_mask.map(|m| guard.insert_mask(m));
                (sh, mh)
            };

            let engine = build_script_engine(
                store.clone(),
                ai_clone,
                manifest_clone,
                src_h,
                mask_h,
                sub_action,
                params,
            );

            engine.run(&script_src).map_err(|e| {
                CompanionError::Plugin(format!("Script '{}' execution failed: {e}", script_name))
            })?;

            let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
            guard.take_output_image().ok_or_else(|| {
                CompanionError::Plugin(format!(
                    "Script '{}' completed without calling set_output_img(handle)",
                    script_name
                ))
            })
        })
        .await
        .map_err(|e| CompanionError::Plugin(format!("Script worker join error: {e}")))??;

        let source_layer_id = ctx.document.active_layer;
        let paste_target = bake_layer_offset_onto_canvas(
            &processed_img,
            ctx.document.active_layer_bounds,
            ctx.document.width,
            ctx.document.height,
        );

        if ctx.document.has_selection {
            let _ = ctx.client.deselect().await;
        }

        let paste_res = ctx.client.paste_image_in_place(&paste_target).await?;
        let result_layer_id = paste_res
            .get("layer")
            .or_else(|| paste_res.get("layer_id"))
            .or_else(|| paste_res.get("id"))
            .and_then(|l| l.as_u64());

        let source_name = ctx
            .document
            .active_layer_name
            .clone()
            .unwrap_or_else(|| "Layer".to_string());
        let target_name = format!("{source_name} ({})", self.manifest.name);
        if let Some(new_layer_id) = result_layer_id {
            let _ = ctx.client.rename_layer(new_layer_id, &target_name).await;
        }

        Ok(PluginResult::ok_with_data(
            format!("Script plugin '{}' completed", self.manifest.name),
            serde_json::json!({
                "source_layer_id": source_layer_id,
                "result_layer_id": result_layer_id,
            }),
        ))
    }
}
