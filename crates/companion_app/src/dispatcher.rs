use crate::cloud_engine;
use crate::raster::execute_raster_process_action;
use crate::script_runtime::ipc::execute_script_ipc_action;
use crate::workflow_engine;
use core_contracts::{
    BridgeOperations, DocumentInfo, ExecutionState, Plugin, PluginContext, PluginType,
    SharedExecutionStatus,
};
use overlay_ui::DynamicToolEngine;
use photocraft_bridge::PhotoCraftClient;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tracing::info;

pub(crate) fn set_dynamic_busy(
    dynamic_engine: Option<&Arc<std::sync::Mutex<DynamicToolEngine>>>,
    egui_ctx_holder: Option<&Arc<std::sync::Mutex<Option<overlay_ui::egui::Context>>>>,
    plugin_id: &str,
    busy: bool,
) {
    if let Some(eng) = dynamic_engine {
        if let Ok(mut guard) = eng.lock() {
            guard.set_busy(plugin_id, busy);
        }
    }
    if let Some(holder) = egui_ctx_holder {
        if let Ok(guard) = holder.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_plugin_lifecycle(
    client: Arc<dyn BridgeOperations + Send + Sync>,
    plugin: Arc<dyn Plugin>,
    doc: DocumentInfo,
    sub_action_id: Option<String>,
    params: Option<serde_json::Value>,
    data_dir: &Path,
    plugins_dir: &Path,
    config_path: &Path,
    prefs_path: &Path,
    exec_status: &SharedExecutionStatus,
    dynamic_engine: Option<&Arc<std::sync::Mutex<DynamicToolEngine>>>,
    egui_ctx_holder: Option<&Arc<std::sync::Mutex<Option<overlay_ui::egui::Context>>>>,
    persist_sub_action: bool,
    t_start: Instant,
) {
    let manifest = plugin.manifest().clone();
    let action_name = manifest.name.clone();
    let plugin_id = manifest.id.clone();
    let plugin_dir = manifest
        .plugin_dir
        .clone()
        .unwrap_or_else(|| plugins_dir.join(&plugin_id));

    let current_host_lang = core_contracts::Language::Auto
        .resolve(Some(prefs_path))
        .code()
        .to_string();

    let mut exec_ctx = workflow_engine::ExecutionContext {
        source_layer_id: doc.active_layer,
        result_layer_id: None,
        active_layer_id: doc.active_layer,
        document_id: None,
        document_width: doc.width,
        document_height: doc.height,
        has_selection: doc.has_selection,
        fg_color: None,
        bg_color: None,
        custom_vars: std::collections::HashMap::new(),
        host_language: Some(current_host_lang),
    };

    let outcome: std::result::Result<String, String> = async {
        // 1. Pre-commands (only for non-NoCode plugins, as NoCode commands ARE the plugin body)
        if manifest.plugin_type != PluginType::NoCode && !manifest.commands.is_empty() {
            workflow_engine::execute_steps(&manifest.commands, &mut exec_ctx, client.as_ref())
                .await
                .map_err(|e| format!("Pre-commands failed: {e}"))?;
        }

        // 2. Main plugin execution
        let plugin_ctx = PluginContext {
            document: doc,
            models_dir: data_dir.join("models"),
            plugin_dir,
            client: client.clone(),
            sub_action_id: sub_action_id.clone(),
            params,
        };

        let res = plugin
            .execute(&plugin_ctx)
            .await
            .map_err(|e| e.to_string())?;

        if let Some(ref data) = res.data {
            if let Some(src) = data.get("source_layer_id").and_then(|v| v.as_u64()) {
                exec_ctx.source_layer_id = Some(src);
            }
            if let Some(out_id) = data.get("result_layer_id").and_then(|v| v.as_u64()) {
                exec_ctx.result_layer_id = Some(out_id);
            }
        }

        // 3. Post-commands (sub_action variant or manifest fallback)
        let chosen_sub = sub_action_id
            .as_ref()
            .and_then(|sub_id| manifest.sub_actions.iter().find(|s| &s.id == sub_id));
        let post_steps = if let Some(sub) = chosen_sub {
            &sub.post_commands
        } else {
            &manifest.post_commands
        };

        if !post_steps.is_empty() {
            workflow_engine::execute_steps(post_steps, &mut exec_ctx, client.as_ref())
                .await
                .map_err(|e| format!("Post-commands failed: {e}"))?;
        }

        // 4. Persist active sub-action to config (only for toolstrip actions)
        if persist_sub_action {
            if let Some(ref sub_id) = sub_action_id {
                let mut cfg = core_contracts::CompanionConfig::load_or_default(config_path);
                cfg.active_sub_actions
                    .insert(plugin_id.clone(), sub_id.clone());
                let _ = cfg.save(config_path);
            }
        }

        Ok(res.message)
    }
    .await;

    set_dynamic_busy(dynamic_engine, egui_ctx_holder, &plugin_id, false);

    match outcome {
        Ok(message) => {
            let elapsed = t_start.elapsed().as_secs_f32();
            info!("Plugin '{}' finished successfully: {}", plugin_id, message);
            *exec_status.lock().unwrap_or_else(|e| e.into_inner()) = ExecutionState::Success {
                action_name,
                message,
                duration_secs: elapsed,
                finished_at: Instant::now(),
            };
        }
        Err(error) => {
            tracing::error!("Plugin '{}' failed: {}", plugin_id, error);
            *exec_status.lock().unwrap_or_else(|e| e.into_inner()) = ExecutionState::Error {
                action_name,
                error,
                finished_at: Instant::now(),
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_action_dispatcher(
    rt: &tokio::runtime::Runtime,
    mut action_rx: tokio::sync::mpsc::UnboundedReceiver<String>,
    client_exec: Arc<PhotoCraftClient>,
    registry_exec: Arc<tokio::sync::Mutex<core_contracts::PluginRegistry>>,
    data_dir_exec: PathBuf,
    plugins_dir_exec: PathBuf,
    config_path_exec: PathBuf,
    prefs_path_exec: PathBuf,
    exec_status_worker: SharedExecutionStatus,
) {
    rt.spawn(async move {
        while let Some(raw_action) = action_rx.recv().await {
            let req = core_contracts::ActionRequest::from(raw_action);
            info!(
                "Dispatching action request '{}' (action: {}, sub: {:?})...",
                req, req.action_id, req.sub_action_id
            );

            let plugin_opt = {
                let reg = registry_exec.lock().await;
                reg.get(&req.action_id)
            };
            let action_name = plugin_opt
                .as_ref()
                .map(|p| p.manifest().name.clone())
                .unwrap_or_else(|| req.action_id.clone());

            let t_start = Instant::now();
            *exec_status_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                ExecutionState::Running {
                    action_id: req.to_string(),
                    action_name: action_name.clone(),
                    started_at: t_start,
                };

            if let Some(cmd) = req.action_id.strip_prefix("engine:") {
                info!("Executing PhotoCraft engine command '{}'...", cmd);
                match client_exec
                    .execute_command(cmd, serde_json::json!({}))
                    .await
                {
                    Ok(res) => {
                        let elapsed = t_start.elapsed().as_secs_f32();
                        info!("Engine command '{}' executed successfully: {:?}", cmd, res);
                        *exec_status_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                            ExecutionState::Success {
                                action_name,
                                message: format!("Command '{cmd}' completed"),
                                duration_secs: elapsed,
                                finished_at: Instant::now(),
                            };
                    }
                    Err(e) => {
                        tracing::error!("Engine command '{}' failed: {}", cmd, e);
                        *exec_status_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                            ExecutionState::Error {
                                action_name,
                                error: e.to_string(),
                                finished_at: Instant::now(),
                            };
                    }
                }
            } else if let Some(plugin) = plugin_opt {
                if let Ok(doc) = client_exec.get_document_info().await {
                    execute_plugin_lifecycle(
                        client_exec.clone(),
                        plugin,
                        doc,
                        req.sub_action_id.clone(),
                        None,
                        &data_dir_exec,
                        &plugins_dir_exec,
                        &config_path_exec,
                        &prefs_path_exec,
                        &exec_status_worker,
                        None,
                        None,
                        true,
                        t_start,
                    )
                    .await;
                } else {
                    let conn_st = client_exec.verify_connection().await;
                    let err_msg = match conn_st {
                        core_contracts::ConnectionState::AuthRequired => {
                            "PhotoCraft authentication required. Please set valid token in Settings."
                                .to_string()
                        }
                        core_contracts::ConnectionState::Offline => {
                            "PhotoCraft is offline or unreachable on port 18492.".to_string()
                        }
                        core_contracts::ConnectionState::Connected => {
                            "No active document open in PhotoCraft.".to_string()
                        }
                    };
                    tracing::warn!("Failed to execute action '{}': {}", req, err_msg);
                    *exec_status_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                        ExecutionState::Error {
                            action_name,
                            error: err_msg,
                            finished_at: Instant::now(),
                        };
                }
            } else {
                tracing::warn!("Action '{}' not found in registry", req.action_id);
                *exec_status_worker.lock().unwrap_or_else(|e| e.into_inner()) =
                    ExecutionState::Error {
                        action_name,
                        error: format!("Action '{}' not found in registry", req.action_id),
                        finished_at: Instant::now(),
                    };
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_ipc_action_dispatcher(
    rt_handle: &tokio::runtime::Handle,
    mut ipc_action_rx: tokio::sync::mpsc::UnboundedReceiver<core_contracts::PluginIpcAction>,
    client_ipc: Arc<PhotoCraftClient>,
    registry_ipc: Arc<tokio::sync::Mutex<core_contracts::PluginRegistry>>,
    dynamic_engine_ipc: Arc<std::sync::Mutex<DynamicToolEngine>>,
    egui_ctx_holder_ipc: Arc<std::sync::Mutex<Option<overlay_ui::egui::Context>>>,
    exec_status_ipc: SharedExecutionStatus,
    data_dir_ipc: PathBuf,
    plugins_dir_ipc: PathBuf,
    config_path_ipc: PathBuf,
    prefs_path_ipc: PathBuf,
) {
    rt_handle.spawn(async move {
        while let Some(action) = ipc_action_rx.recv().await {
            info!(
                "Executing IPC action '{}' with params: {}",
                action.command, action.params
            );
            if action.command == "tools.setColors" {
                let fg = action.params.get("foreground").and_then(|v| v.as_str());
                let bg = action.params.get("background").and_then(|v| v.as_str());
                if let Err(e) = client_ipc.set_colors(fg, bg).await {
                    tracing::warn!("Failed to set colors via IPC: {e}");
                }
            } else if action.command == "raster.process" {
                if let Err(e) = execute_raster_process_action(
                    &client_ipc,
                    &action.params,
                    &dynamic_engine_ipc,
                    &egui_ctx_holder_ipc,
                )
                .await
                {
                    tracing::error!("Failed to execute raster.process: {e}");
                }
            } else if action.command == "cloud.process" {
                let client_cloud = client_ipc.clone();
                let dynamic_engine_cloud = dynamic_engine_ipc.clone();
                let egui_ctx_holder_cloud = egui_ctx_holder_ipc.clone();
                let action_params = action.params.clone();
                let config_path_cloud = config_path_ipc.clone();
                tokio::spawn(async move {
                    if let Err(e) = cloud_engine::execute_cloud_process_action(
                        &client_cloud,
                        &action_params,
                        &dynamic_engine_cloud,
                        &egui_ctx_holder_cloud,
                        &config_path_cloud,
                    )
                    .await
                    {
                        tracing::error!("Failed to execute cloud.process: {e}");
                    }
                });
            } else if action.command == "script.execute" {
                let client_script = client_ipc.clone();
                let registry_script = registry_ipc.clone();
                let dynamic_engine_script = dynamic_engine_ipc.clone();
                let egui_ctx_holder_script = egui_ctx_holder_ipc.clone();
                let exec_status_script = exec_status_ipc.clone();
                let data_dir_script = data_dir_ipc.clone();
                let plugins_dir_script = plugins_dir_ipc.clone();
                let config_path_script = config_path_ipc.clone();
                let prefs_path_script = prefs_path_ipc.clone();
                let action_params = action.params.clone();
                tokio::spawn(async move {
                    if let Err(e) = execute_script_ipc_action(
                        client_script,
                        registry_script,
                        action_params,
                        &data_dir_script,
                        &plugins_dir_script,
                        &config_path_script,
                        &prefs_path_script,
                        &exec_status_script,
                        &dynamic_engine_script,
                        &egui_ctx_holder_script,
                    )
                    .await
                    {
                        tracing::error!("Failed to execute script.execute: {e}");
                    }
                });
            } else {
                let first_try = client_ipc
                    .execute_command(&action.command, action.params.clone())
                    .await;
                if let Err(e) = first_try {
                    let host_lang = core_contracts::Language::Auto.resolve(None).code();
                    let (translated, changed) =
                        workflow_engine::runner::translate_value_to_host(&action.params, host_lang);
                    if changed {
                        if let Err(retry_err) = client_ipc
                            .execute_command(&action.command, translated)
                            .await
                        {
                            tracing::warn!(
                                "Failed to execute IPC action '{}' (retry failed: {retry_err}, original: {e})",
                                action.command
                            );
                        }
                    } else {
                        tracing::warn!("Failed to execute IPC action '{}': {e}", action.command);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_contracts::{
        CompanionError, InteractiveUiConfig, PluginCommandStep, PluginManifest, PluginRegistry,
        PluginResult,
    };
    use image::RgbaImage;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct DispatchMockBridge {
        fail_doc: bool,
        fail_cmd: Option<String>,
    }

    #[async_trait::async_trait]
    impl BridgeOperations for DispatchMockBridge {
        async fn execute_command(
            &self,
            command: &str,
            _params: serde_json::Value,
        ) -> core_contracts::Result<serde_json::Value> {
            if self.fail_cmd.as_deref() == Some(command) {
                return Err(CompanionError::Bridge(format!("Fail on {command}")));
            }
            Ok(serde_json::json!({ "ok": true }))
        }
        async fn copy_active_layer_image(&self) -> core_contracts::Result<RgbaImage> {
            Ok(RgbaImage::new(2, 2))
        }
        async fn paste_image_in_place(
            &self,
            _image: &RgbaImage,
        ) -> core_contracts::Result<serde_json::Value> {
            Ok(serde_json::json!({ "layer": 1 }))
        }
        async fn rename_layer(
            &self,
            _layer_id: u64,
            _new_name: &str,
        ) -> core_contracts::Result<serde_json::Value> {
            Ok(serde_json::json!({}))
        }
        async fn get_document_info(&self) -> core_contracts::Result<DocumentInfo> {
            if self.fail_doc {
                return Err(CompanionError::Bridge("No document".into()));
            }
            Ok(DocumentInfo {
                width: 2,
                height: 2,
                active_layer: Some(1),
                ..Default::default()
            })
        }
    }

    struct SlowMockPlugin {
        manifest: PluginManifest,
        fail_exec: bool,
        delay_ms: u64,
        observed_strength: Arc<std::sync::Mutex<Option<f64>>>,
    }

    #[async_trait::async_trait]
    impl Plugin for SlowMockPlugin {
        fn id(&self) -> &str {
            &self.manifest.id
        }
        fn manifest(&self) -> &PluginManifest {
            &self.manifest
        }
        async fn execute(&self, ctx: &PluginContext) -> core_contracts::Result<PluginResult> {
            if self.delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(self.delay_ms)).await;
            }
            *self.observed_strength.lock().unwrap() = ctx
                .params
                .as_ref()
                .and_then(|v| v.get("strength"))
                .and_then(|v| v.as_f64());
            if self.fail_exec {
                return Err(CompanionError::Plugin("Mock execution error".into()));
            }
            Ok(PluginResult::ok("Executed"))
        }
    }

    fn make_manifest(id: &str) -> PluginManifest {
        PluginManifest {
            id: id.to_string(),
            name: "Script Test".to_string(),
            plugin_type: PluginType::Script,
            interactive_ui: Some(InteractiveUiConfig {
                window_title: "Script Test".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn test_script_execute_missing_plugin_id_and_success_with_params() {
        let m = make_manifest("script.dispatch_ok");
        let observed = Arc::new(std::sync::Mutex::new(None));
        let mut reg = PluginRegistry::new("nonexistent");
        reg.register_native(Arc::new(SlowMockPlugin {
            manifest: m.clone(),
            fail_exec: false,
            delay_ms: 0,
            observed_strength: observed.clone(),
        }));
        let registry = Arc::new(tokio::sync::Mutex::new(reg));
        let dyn_engine = Arc::new(std::sync::Mutex::new(DynamicToolEngine::new(&[m], None)));
        let holder = Arc::new(std::sync::Mutex::new(None));
        let status = Arc::new(std::sync::Mutex::new(ExecutionState::Idle));
        let bridge: Arc<dyn BridgeOperations + Send + Sync> = Arc::new(DispatchMockBridge {
            fail_doc: false,
            fail_cmd: None,
        });

        let err = execute_script_ipc_action(
            bridge.clone(),
            registry.clone(),
            serde_json::json!({ "params": { "strength": 0.5 } }),
            Path::new("."),
            Path::new("plugins"),
            Path::new("cfg.json"),
            Path::new("prefs.json"),
            &status,
            &dyn_engine,
            &holder,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("plugin_id"));

        execute_script_ipc_action(
            bridge,
            registry,
            serde_json::json!({
                "plugin_id": "script.dispatch_ok",
                "params": { "strength": 0.9 }
            }),
            Path::new("."),
            Path::new("plugins"),
            Path::new("cfg.json"),
            Path::new("prefs.json"),
            &status,
            &dyn_engine,
            &holder,
        )
        .await
        .unwrap();

        assert_eq!(*observed.lock().unwrap(), Some(0.9));
        assert!(!dyn_engine.lock().unwrap().is_busy("script.dispatch_ok"));
        assert!(matches!(
            *status.lock().unwrap(),
            ExecutionState::Success { .. }
        ));
    }

    #[tokio::test]
    async fn test_script_execute_resets_busy_on_all_error_branches_and_releases_registry() {
        let mut m_cmd = make_manifest("script.fail_cmd");
        m_cmd.commands = vec![PluginCommandStep::new("mock.pre_fail")];

        let mut m_post = make_manifest("script.fail_post");
        m_post.post_commands = vec![PluginCommandStep::new("mock.post_fail")];

        let m_exec = make_manifest("script.fail_exec");
        let m_doc = make_manifest("script.fail_doc");

        let dummy_obs = Arc::new(std::sync::Mutex::new(None));
        let mut reg = PluginRegistry::new("nonexistent");
        reg.register_native(Arc::new(SlowMockPlugin {
            manifest: m_cmd.clone(),
            fail_exec: false,
            delay_ms: 0,
            observed_strength: dummy_obs.clone(),
        }));
        reg.register_native(Arc::new(SlowMockPlugin {
            manifest: m_post.clone(),
            fail_exec: false,
            delay_ms: 0,
            observed_strength: dummy_obs.clone(),
        }));
        reg.register_native(Arc::new(SlowMockPlugin {
            manifest: m_exec.clone(),
            fail_exec: true,
            delay_ms: 80,
            observed_strength: dummy_obs,
        }));
        reg.register_native(Arc::new(SlowMockPlugin {
            manifest: m_doc.clone(),
            fail_exec: false,
            delay_ms: 0,
            observed_strength: Arc::new(std::sync::Mutex::new(None)),
        }));

        let registry = Arc::new(tokio::sync::Mutex::new(reg));
        let dyn_engine = Arc::new(std::sync::Mutex::new(DynamicToolEngine::new(
            &[m_cmd, m_post, m_exec, m_doc],
            None,
        )));
        let holder = Arc::new(std::sync::Mutex::new(None));
        let status = Arc::new(std::sync::Mutex::new(ExecutionState::Idle));

        // 1. get_document_info error
        let bad_doc_bridge: Arc<dyn BridgeOperations + Send + Sync> =
            Arc::new(DispatchMockBridge {
                fail_doc: true,
                fail_cmd: None,
            });
        let _ = execute_script_ipc_action(
            bad_doc_bridge,
            registry.clone(),
            serde_json::json!({ "plugin_id": "script.fail_doc" }),
            Path::new("."),
            Path::new("plugins"),
            Path::new("cfg.json"),
            Path::new("prefs.json"),
            &status,
            &dyn_engine,
            &holder,
        )
        .await;
        assert!(!dyn_engine.lock().unwrap().is_busy("script.fail_doc"));

        // 2. pre-commands error
        let pre_fail_bridge: Arc<dyn BridgeOperations + Send + Sync> =
            Arc::new(DispatchMockBridge {
                fail_doc: false,
                fail_cmd: Some("mock.pre_fail".into()),
            });
        execute_script_ipc_action(
            pre_fail_bridge,
            registry.clone(),
            serde_json::json!({ "plugin_id": "script.fail_cmd" }),
            Path::new("."),
            Path::new("plugins"),
            Path::new("cfg.json"),
            Path::new("prefs.json"),
            &status,
            &dyn_engine,
            &holder,
        )
        .await
        .unwrap();
        assert!(!dyn_engine.lock().unwrap().is_busy("script.fail_cmd"));

        // 3. post-commands error
        let post_fail_bridge: Arc<dyn BridgeOperations + Send + Sync> =
            Arc::new(DispatchMockBridge {
                fail_doc: false,
                fail_cmd: Some("mock.post_fail".into()),
            });
        execute_script_ipc_action(
            post_fail_bridge,
            registry.clone(),
            serde_json::json!({ "plugin_id": "script.fail_post" }),
            Path::new("."),
            Path::new("plugins"),
            Path::new("cfg.json"),
            Path::new("prefs.json"),
            &status,
            &dyn_engine,
            &holder,
        )
        .await
        .unwrap();
        assert!(!dyn_engine.lock().unwrap().is_busy("script.fail_post"));

        // 4. plugin.execute error AND verify PluginRegistry mutex is NOT held during execution
        let ok_bridge: Arc<dyn BridgeOperations + Send + Sync> = Arc::new(DispatchMockBridge {
            fail_doc: false,
            fail_cmd: None,
        });
        let reg_clone = registry.clone();
        let dyn_clone = dyn_engine.clone();
        let holder_clone = holder.clone();
        let status_clone = status.clone();
        let task = tokio::spawn(async move {
            execute_script_ipc_action(
                ok_bridge,
                reg_clone,
                serde_json::json!({ "plugin_id": "script.fail_exec" }),
                Path::new("."),
                Path::new("plugins"),
                Path::new("cfg.json"),
                Path::new("prefs.json"),
                &status_clone,
                &dyn_clone,
                &holder_clone,
            )
            .await
        });

        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let acquired = Arc::new(AtomicBool::new(false));
        if registry.try_lock().is_ok() {
            acquired.store(true, Ordering::SeqCst);
        }
        assert!(
            acquired.load(Ordering::SeqCst),
            "PluginRegistry mutex must be released while plugin.execute runs!"
        );

        task.await.unwrap().unwrap();
        assert!(!dyn_engine.lock().unwrap().is_busy("script.fail_exec"));
        assert!(matches!(
            *status.lock().unwrap(),
            ExecutionState::Error { .. }
        ));
    }
}
