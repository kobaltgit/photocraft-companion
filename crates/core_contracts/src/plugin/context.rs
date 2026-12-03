use super::manifest::PluginManifest;
use crate::{DocumentInfo, Result};
use async_trait::async_trait;
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;

/// Execution status of an action for floating UI HUD visualization and progress tracking
#[derive(Debug, Clone)]
pub enum ExecutionState {
    Idle,
    Running {
        action_id: String,
        action_name: String,
        started_at: std::time::Instant,
    },
    Success {
        action_name: String,
        message: String,
        duration_secs: f32,
        finished_at: std::time::Instant,
    },
    Error {
        action_name: String,
        error: String,
        finished_at: std::time::Instant,
    },
}

pub type SharedExecutionStatus = Arc<std::sync::Mutex<ExecutionState>>;

/// Context provided to a plugin during execution
pub struct PluginContext {
    pub document: DocumentInfo,
    pub models_dir: PathBuf,
    pub plugin_dir: PathBuf,
    pub client: Arc<dyn BridgeOperations + Send + Sync>,
    pub sub_action_id: Option<String>,
    pub params: Option<serde_json::Value>,
}

impl PluginContext {
    pub fn new(
        document: DocumentInfo,
        models_dir: PathBuf,
        plugin_dir: PathBuf,
        client: Arc<dyn BridgeOperations + Send + Sync>,
    ) -> Self {
        Self {
            document,
            models_dir,
            plugin_dir,
            client,
            sub_action_id: None,
            params: None,
        }
    }

    pub fn with_sub_action(mut self, sub_action_id: Option<String>) -> Self {
        self.sub_action_id = sub_action_id;
        self
    }

    pub fn with_params(mut self, params: Option<serde_json::Value>) -> Self {
        self.params = params;
        self
    }
}

/// Abstraction over PhotoCraft bridge operations for plugin isolation
#[async_trait]
pub trait BridgeOperations {
    async fn execute_command(
        &self,
        command: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value>;
    async fn copy_active_layer_image(&self) -> Result<RgbaImage>;
    async fn paste_image_in_place(&self, image: &RgbaImage) -> Result<serde_json::Value>;
    async fn rename_layer(&self, layer_id: u64, new_name: &str) -> Result<serde_json::Value>;
    async fn set_layer_props(
        &self,
        layer_id: u64,
        props: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let mut full_props = props;
        if let Some(map) = full_props.as_object_mut() {
            map.entry("layer")
                .or_insert_with(|| serde_json::json!(layer_id));
            map.entry("layerId")
                .or_insert_with(|| serde_json::json!(layer_id));
        }
        self.execute_command("layer.setProps", full_props).await
    }
    async fn get_document_info(&self) -> Result<DocumentInfo>;
    async fn deselect(&self) -> Result<serde_json::Value> {
        self.execute_command("select.deselect", serde_json::json!({}))
            .await
    }
    async fn merge_down(&self) -> Result<serde_json::Value> {
        self.execute_command("layer.mergeDown", serde_json::json!({}))
            .await
    }
    async fn copy_active_layer_and_selection_mask(
        &self,
    ) -> Result<(RgbaImage, Option<image::GrayImage>)> {
        let doc = self.get_document_info().await?;
        if !doc.has_selection {
            let img = self.copy_active_layer_image().await?;
            return Ok((img, None));
        }

        let cutout = self.copy_active_layer_image().await?;
        let _ = self
            .execute_command("select.deselect", serde_json::json!({}))
            .await;
        let full_img = self.copy_active_layer_image().await?;
        let _ = self
            .execute_command("select.reselect", serde_json::json!({}))
            .await;

        let (w, h) = (full_img.width(), full_img.height());
        let mut mask = image::GrayImage::new(w, h);
        let (bx0, by0) = doc
            .selection_bounds
            .map(|b| (b[0] as i64, b[1] as i64))
            .unwrap_or((0, 0));
        let (lx, ly) = doc
            .active_layer_bounds
            .map(|b| (b[0] as i64, b[1] as i64))
            .unwrap_or((0, 0));

        for cy in 0..cutout.height() {
            for cx in 0..cutout.width() {
                if cutout.get_pixel(cx, cy)[3] > 0 {
                    let canvas_x = bx0 + cx as i64;
                    let canvas_y = by0 + cy as i64;
                    let layer_x = canvas_x - lx;
                    let layer_y = canvas_y - ly;

                    if layer_x >= 0 && layer_x < w as i64 && layer_y >= 0 && layer_y < h as i64 {
                        mask.put_pixel(layer_x as u32, layer_y as u32, image::Luma([255]));
                    }
                }
            }
        }

        Ok((full_img, Some(mask)))
    }
}

/// Core interface implemented by any PhotoCraft plugin
#[async_trait]
pub trait Plugin: Send + Sync {
    /// Unique plugin identifier
    fn id(&self) -> &str;

    /// Plugin manifest
    fn manifest(&self) -> &PluginManifest;

    /// Execute the primary plugin action
    async fn execute(&self, ctx: &PluginContext) -> Result<PluginResult>;
}

/// Execution result returned by a plugin
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PluginResult {
    pub success: bool,
    pub message: String,
    pub data: Option<serde_json::Value>,
}

impl PluginResult {
    pub fn ok(msg: impl Into<String>) -> Self {
        Self {
            success: true,
            message: msg.into(),
            data: None,
        }
    }

    pub fn ok_with_data(msg: impl Into<String>, data: serde_json::Value) -> Self {
        Self {
            success: true,
            message: msg.into(),
            data: Some(data),
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            success: false,
            message: msg.into(),
            data: None,
        }
    }
}
