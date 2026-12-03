use crate::dispatcher::{execute_plugin_lifecycle, set_dynamic_busy};
use core_contracts::{BridgeOperations, ExecutionState, SharedExecutionStatus};
use overlay_ui::DynamicToolEngine;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_script_ipc_action(
    client: Arc<dyn BridgeOperations + Send + Sync>,
    registry: Arc<tokio::sync::Mutex<core_contracts::PluginRegistry>>,
    action_params: serde_json::Value,
    data_dir: &Path,
    plugins_dir: &Path,
    config_path: &Path,
    prefs_path: &Path,
    exec_status: &SharedExecutionStatus,
    dynamic_engine: &Arc<std::sync::Mutex<DynamicToolEngine>>,
    egui_ctx_holder: &Arc<std::sync::Mutex<Option<overlay_ui::egui::Context>>>,
) -> core_contracts::Result<()> {
    let plugin_id = action_params
        .get("plugin_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            core_contracts::CompanionError::Plugin(
                "IPC script.execute requires non-empty 'plugin_id'".to_string(),
            )
        })?;

    let sub_action_id = action_params
        .get("sub_action_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let script_params = action_params.get("params").cloned();

    set_dynamic_busy(
        Some(dynamic_engine),
        Some(egui_ctx_holder),
        &plugin_id,
        true,
    );

    let plugin_opt = {
        let reg = registry.lock().await;
        reg.get(&plugin_id)
    };

    let Some(plugin) = plugin_opt else {
        set_dynamic_busy(
            Some(dynamic_engine),
            Some(egui_ctx_holder),
            &plugin_id,
            false,
        );
        let err_msg = format!("Plugin '{}' not found in registry", plugin_id);
        *exec_status.lock().unwrap_or_else(|e| e.into_inner()) = ExecutionState::Error {
            action_name: plugin_id,
            error: err_msg.clone(),
            finished_at: Instant::now(),
        };
        return Err(core_contracts::CompanionError::Plugin(err_msg));
    };

    let manifest_id = plugin.manifest().id.clone();
    let action_name = plugin.manifest().name.clone();
    if manifest_id != plugin_id {
        set_dynamic_busy(
            Some(dynamic_engine),
            Some(egui_ctx_holder),
            &manifest_id,
            true,
        );
    }

    let t_start = Instant::now();
    *exec_status.lock().unwrap_or_else(|e| e.into_inner()) = ExecutionState::Running {
        action_id: manifest_id.clone(),
        action_name: action_name.clone(),
        started_at: t_start,
    };

    let doc = match client.get_document_info().await {
        Ok(d) => d,
        Err(e) => {
            set_dynamic_busy(
                Some(dynamic_engine),
                Some(egui_ctx_holder),
                &manifest_id,
                false,
            );
            if manifest_id != plugin_id {
                set_dynamic_busy(
                    Some(dynamic_engine),
                    Some(egui_ctx_holder),
                    &plugin_id,
                    false,
                );
            }
            let err_msg = format!("Failed to read active document: {e}");
            *exec_status.lock().unwrap_or_else(|e| e.into_inner()) = ExecutionState::Error {
                action_name,
                error: err_msg.clone(),
                finished_at: Instant::now(),
            };
            return Err(core_contracts::CompanionError::Bridge(err_msg));
        }
    };

    execute_plugin_lifecycle(
        client,
        plugin,
        doc,
        sub_action_id,
        script_params,
        data_dir,
        plugins_dir,
        config_path,
        prefs_path,
        exec_status,
        Some(dynamic_engine),
        Some(egui_ctx_holder),
        false,
        t_start,
    )
    .await;

    if manifest_id != plugin_id {
        set_dynamic_busy(
            Some(dynamic_engine),
            Some(egui_ctx_holder),
            &plugin_id,
            false,
        );
    }

    Ok(())
}
