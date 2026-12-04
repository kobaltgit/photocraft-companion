use super::*;
use core_contracts::{
    BridgeOperations, DocumentInfo, ModelAuxFile, ModelRequirement, Plugin, PluginContext,
    PluginManifest, PluginType,
};
use image::{GrayImage, Rgba, RgbaImage};
use std::sync::{Arc, Mutex};

struct MockScriptBridge {
    doc: DocumentInfo,
    source_img: RgbaImage,
    pasted: Mutex<Vec<RgbaImage>>,
    deselected: Mutex<bool>,
}

#[async_trait::async_trait]
impl BridgeOperations for MockScriptBridge {
    async fn execute_command(
        &self,
        command: &str,
        _params: serde_json::Value,
    ) -> core_contracts::Result<serde_json::Value> {
        if command.ends_with("deselect") {
            *self.deselected.lock().unwrap() = true;
        }
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn copy_active_layer_image(&self) -> core_contracts::Result<RgbaImage> {
        Ok(self.source_img.clone())
    }

    async fn paste_image_in_place(
        &self,
        image: &RgbaImage,
    ) -> core_contracts::Result<serde_json::Value> {
        self.pasted.lock().unwrap().push(image.clone());
        Ok(serde_json::json!({ "layer": 42 }))
    }

    async fn rename_layer(
        &self,
        _layer_id: u64,
        _new_name: &str,
    ) -> core_contracts::Result<serde_json::Value> {
        Ok(serde_json::json!({}))
    }

    async fn get_document_info(&self) -> core_contracts::Result<DocumentInfo> {
        Ok(self.doc.clone())
    }

    async fn copy_active_layer_and_selection_mask(
        &self,
    ) -> core_contracts::Result<(RgbaImage, Option<GrayImage>)> {
        let mut mask = GrayImage::new(self.source_img.width(), self.source_img.height());
        mask.put_pixel(1, 1, image::Luma([255]));
        Ok((self.source_img.clone(), Some(mask)))
    }
}

fn make_temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "script_rt_{}_{}",
        name,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    dir
}

#[tokio::test]
async fn test_script_plugin_runs_with_optional_models_mask_and_params() {
    let dir = make_temp_dir("ok");
    std::fs::write(
        dir.join("pipeline.rhai"),
        r#"
        let s = source_img();
        let m = selection_mask();
        let p = params();
        if !has_selection() || mask_value_at(m, 1, 1) != 255 || mask_value_at(m, 0, 0) != 0 {
            throw "mask check failed";
        }
        if has_model("optional_role") {
            throw "optional model should not exist";
        }
        if p.strength != 0.75 {
            throw "params mismatch";
        }
        let padded = reflect_pad(s, 8);
        let cropped = crop_img(padded.img, padded.pad_left, padded.pad_top, img_width(s), img_height(s));
        set_output_img(cropped);
        "#,
    )
    .unwrap();

    let manifest = PluginManifest {
        id: "script.test_ok".to_string(),
        name: "Script OK".to_string(),
        plugin_type: PluginType::Script,
        entrypoint: Some("pipeline.rhai".to_string()),
        models: vec![ModelRequirement {
            role: Some("optional_role".to_string()),
            name: "missing_optional.bin".to_string(),
            required: false,
            size_mb: None,
            url: None,
            sha256: None,
            extra_files: vec![ModelAuxFile {
                name: "missing_optional.data".to_string(),
                size_mb: None,
                url: None,
                sha256: None,
            }],
        }],
        plugin_dir: Some(dir.clone()),
        ..Default::default()
    };

    let ai = Arc::new(ai_engine::AiEngine::new(dir.join("data")));
    let plugin = GenericScriptPlugin::new(manifest, ai);
    let bridge = Arc::new(MockScriptBridge {
        doc: DocumentInfo {
            width: 4,
            height: 4,
            active_layer: Some(7),
            has_selection: true,
            ..Default::default()
        },
        source_img: RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255])),
        pasted: Mutex::new(Vec::new()),
        deselected: Mutex::new(false),
    });

    let ctx = PluginContext::new(
        bridge.doc.clone(),
        dir.join("data"),
        dir.clone(),
        bridge.clone(),
    )
    .with_params(Some(serde_json::json!({"strength": 0.75})));

    let res = plugin.execute(&ctx).await.unwrap();
    assert!(res.success);
    assert!(*bridge.deselected.lock().unwrap());
    assert_eq!(bridge.pasted.lock().unwrap().len(), 1);
    assert_eq!(
        res.data
            .as_ref()
            .and_then(|d| d.get("result_layer_id"))
            .and_then(|v| v.as_u64()),
        Some(42)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_script_plugin_errors_when_output_not_set_or_required_model_missing() {
    let dir = make_temp_dir("err");
    std::fs::write(dir.join("no_out.rhai"), "let x = 1 + 2;").unwrap();

    let manifest_no_out = PluginManifest {
        id: "script.no_out".to_string(),
        name: "No Output".to_string(),
        plugin_type: PluginType::Script,
        entrypoint: Some("no_out.rhai".to_string()),
        plugin_dir: Some(dir.clone()),
        ..Default::default()
    };

    let ai = Arc::new(ai_engine::AiEngine::new(dir.join("data")));
    let bridge = Arc::new(MockScriptBridge {
        doc: DocumentInfo::default(),
        source_img: RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255])),
        pasted: Mutex::new(Vec::new()),
        deselected: Mutex::new(false),
    });
    let ctx = PluginContext::new(
        bridge.doc.clone(),
        dir.join("data"),
        dir.clone(),
        bridge.clone(),
    );

    let err = GenericScriptPlugin::new(manifest_no_out, ai.clone())
        .execute(&ctx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("set_output_img"));
    assert!(bridge.pasted.lock().unwrap().is_empty());

    let manifest_missing_req = PluginManifest {
        id: "script.missing_req".to_string(),
        name: "Missing Req".to_string(),
        plugin_type: PluginType::Script,
        entrypoint: Some("no_out.rhai".to_string()),
        models: vec![ModelRequirement {
            role: Some("primary".to_string()),
            name: "missing_req.bin".to_string(),
            required: true,
            size_mb: None,
            url: None,
            sha256: None,
            extra_files: vec![],
        }],
        plugin_dir: Some(dir.clone()),
        ..Default::default()
    };
    let err_req = GenericScriptPlugin::new(manifest_missing_req, ai)
        .execute(&ctx)
        .await
        .unwrap_err();
    assert!(err_req.to_string().contains("Required model"));

    let _ = std::fs::remove_dir_all(&dir);
}
