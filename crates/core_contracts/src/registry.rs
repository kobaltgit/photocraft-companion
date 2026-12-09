use crate::{
    CompanionError, Plugin, PluginContext, PluginManifest, PluginResult, PluginType, Result,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{debug, error, info, warn};

/// Generic No-Code Plugin executing macro steps declared in `plugin.json`
pub struct NoCodePlugin {
    manifest: PluginManifest,
}

impl NoCodePlugin {
    pub fn new(manifest: PluginManifest) -> Self {
        Self { manifest }
    }
}

#[async_trait::async_trait]
impl Plugin for NoCodePlugin {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn execute(&self, ctx: &PluginContext) -> Result<PluginResult> {
        info!(
            "Executing No-Code plugin '{}' ({} steps)",
            self.manifest.name,
            self.manifest.commands.len()
        );

        let mut last_output = serde_json::Value::Null;
        for (idx, step) in self.manifest.commands.iter().enumerate() {
            if let Some(desc) = &step.description {
                debug!(
                    "  Step [{}/{}]: {} ({})",
                    idx + 1,
                    self.manifest.commands.len(),
                    step.command,
                    desc
                );
            } else {
                debug!(
                    "  Step [{}/{}]: {}",
                    idx + 1,
                    self.manifest.commands.len(),
                    step.command
                );
            }

            match ctx
                .client
                .execute_command(&step.command, step.params.clone())
                .await
            {
                Ok(val) => {
                    last_output = val;
                }
                Err(e) => {
                    error!("Step failed at command '{}': {}", step.command, e);
                    return Err(e);
                }
            }
        }

        Ok(PluginResult::ok_with_data(
            format!(
                "No-Code plugin '{}' completed successfully",
                self.manifest.name
            ),
            last_output,
        ))
    }
}

pub type AiPluginFactory = Arc<dyn Fn(&PluginManifest) -> Result<Arc<dyn Plugin>> + Send + Sync>;
pub type AlgorithmPluginFactory =
    Arc<dyn Fn(&PluginManifest) -> Result<Arc<dyn Plugin>> + Send + Sync>;
pub type ScriptPluginFactory =
    Arc<dyn Fn(&PluginManifest) -> Result<Arc<dyn Plugin>> + Send + Sync>;

/// Registry that scans, loads, and manages all plugins in the system
pub struct PluginRegistry {
    plugins: HashMap<String, Arc<dyn Plugin>>,
    manifests: Vec<PluginManifest>,
    plugins_dir: PathBuf,
    ai_factory: Option<AiPluginFactory>,
    algorithm_factory: Option<AlgorithmPluginFactory>,
    script_factory: Option<ScriptPluginFactory>,
}

impl PluginRegistry {
    pub fn new(plugins_dir: impl AsRef<Path>) -> Self {
        Self {
            plugins: HashMap::new(),
            manifests: Vec::new(),
            plugins_dir: plugins_dir.as_ref().to_path_buf(),
            ai_factory: None,
            algorithm_factory: None,
            script_factory: None,
        }
    }

    /// Set an AI factory hook to instantiate NativeAi plugins dynamically
    pub fn with_ai_factory(mut self, factory: AiPluginFactory) -> Self {
        self.ai_factory = Some(factory);
        self
    }

    /// Set an algorithm factory hook to instantiate NativeAlgorithm plugins dynamically
    pub fn with_algorithm_factory(mut self, factory: AlgorithmPluginFactory) -> Self {
        self.algorithm_factory = Some(factory);
        self
    }

    /// Set a script factory hook to instantiate Script plugins dynamically
    pub fn with_script_factory(mut self, factory: ScriptPluginFactory) -> Self {
        self.script_factory = Some(factory);
        self
    }

    /// Register a native compiled plugin (e.g. RemoveBgPlugin)
    pub fn register_native(&mut self, plugin: Arc<dyn Plugin>) {
        let manifest = plugin.manifest().clone();
        self.plugins.insert(manifest.id.clone(), plugin);
        self.manifests.push(manifest);
    }

    /// Scan directory for `plugin.json` manifests and instantiate plugins
    pub fn scan_and_load(&mut self) -> Result<usize> {
        if !self.plugins_dir.exists() {
            debug!(
                "Plugins directory does not exist: {}",
                self.plugins_dir.display()
            );
            return Ok(0);
        }

        let mut loaded_count = 0;
        let entries = fs::read_dir(&self.plugins_dir)?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let manifest_file = path.join("plugin.json");
                if manifest_file.exists() {
                    match fs::read_to_string(&manifest_file) {
                        Ok(content) => match serde_json::from_str::<PluginManifest>(&content) {
                            Ok(mut manifest) => {
                                manifest.plugin_dir = Some(path.clone());
                                if !manifest.enabled {
                                    info!(
                                        "Skipping disabled plugin: {} ({})",
                                        manifest.name, manifest.id
                                    );
                                    continue;
                                }

                                match manifest.plugin_type {
                                    PluginType::NoCode => {
                                        info!(
                                            "Loaded No-Code plugin: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        let plugin = Arc::new(NoCodePlugin::new(manifest.clone()));
                                        self.plugins.insert(manifest.id.clone(), plugin);
                                        self.manifests.push(manifest);
                                        loaded_count += 1;
                                    }
                                    PluginType::NativeAi => {
                                        info!(
                                            "Found Native AI plugin manifest: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        if !self.plugins.contains_key(&manifest.id) {
                                            if let Some(ref factory) = self.ai_factory {
                                                match factory(&manifest) {
                                                    Ok(plugin) => {
                                                        info!(
                                                            "Dynamically instantiated Native AI plugin: {} [{}]",
                                                            manifest.name, manifest.id
                                                        );
                                                        self.plugins
                                                            .insert(manifest.id.clone(), plugin);
                                                        self.manifests.push(manifest);
                                                        loaded_count += 1;
                                                    }
                                                    Err(e) => {
                                                        warn!(
                                                            "Failed to instantiate Native AI plugin {}: {}",
                                                            manifest.id, e
                                                        );
                                                        self.manifests.push(manifest);
                                                    }
                                                }
                                            } else {
                                                self.manifests.push(manifest);
                                            }
                                        }
                                    }
                                    PluginType::NativeAlgorithm => {
                                        info!(
                                            "Found Native Algorithm plugin manifest: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        if !self.plugins.contains_key(&manifest.id) {
                                            if let Some(ref factory) = self.algorithm_factory {
                                                match factory(&manifest) {
                                                    Ok(plugin) => {
                                                        info!(
                                                            "Dynamically instantiated Native Algorithm plugin: {} [{}]",
                                                            manifest.name, manifest.id
                                                        );
                                                        self.plugins
                                                            .insert(manifest.id.clone(), plugin);
                                                        self.manifests.push(manifest);
                                                        loaded_count += 1;
                                                    }
                                                    Err(e) => {
                                                        warn!(
                                                            "Failed to instantiate Native Algorithm plugin {}: {}",
                                                            manifest.id, e
                                                        );
                                                        self.manifests.push(manifest);
                                                    }
                                                }
                                            } else {
                                                self.manifests.push(manifest);
                                            }
                                        }
                                    }
                                    PluginType::Script => {
                                        info!(
                                            "Found Script plugin manifest: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        if !self.plugins.contains_key(&manifest.id) {
                                            if let Some(ref factory) = self.script_factory {
                                                match factory(&manifest) {
                                                    Ok(plugin) => {
                                                        info!(
                                                            "Dynamically instantiated Script plugin: {} [{}]",
                                                            manifest.name, manifest.id
                                                        );
                                                        self.plugins
                                                            .insert(manifest.id.clone(), plugin);
                                                        self.manifests.push(manifest);
                                                        loaded_count += 1;
                                                    }
                                                    Err(e) => {
                                                        warn!(
                                                            "Failed to instantiate Script plugin {}: {}",
                                                            manifest.id, e
                                                        );
                                                        self.manifests.push(manifest);
                                                    }
                                                }
                                            } else {
                                                self.manifests.push(manifest);
                                            }
                                        }
                                    }
                                    PluginType::ExternalCli => {
                                        info!(
                                            "Found External CLI plugin manifest: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        self.manifests.push(manifest);
                                    }
                                    PluginType::InteractiveUi => {
                                        info!(
                                            "Found Interactive UI plugin manifest: {} [{}]",
                                            manifest.name, manifest.id
                                        );
                                        self.manifests.push(manifest);
                                    }
                                }
                            }
                            Err(e) => {
                                warn!(
                                    "Failed to parse plugin manifest {}: {}",
                                    manifest_file.display(),
                                    e
                                );
                            }
                        },
                        Err(e) => {
                            warn!(
                                "Failed to read plugin manifest {}: {}",
                                manifest_file.display(),
                                e
                            );
                        }
                    }
                }
            }
        }

        info!(
            "Plugin registry loaded {} plugins from {}",
            loaded_count,
            self.plugins_dir.display()
        );
        Ok(loaded_count)
    }

    /// Retrieve plugin by ID or action_id
    pub fn get(&self, id_or_action: &str) -> Option<Arc<dyn Plugin>> {
        if let Some(p) = self.plugins.get(id_or_action) {
            return Some(p.clone());
        }
        // Fallback: check if id_or_action matches manifest.action_id
        for m in &self.manifests {
            if m.action_id.as_deref() == Some(id_or_action) {
                if let Some(p) = self.plugins.get(&m.id) {
                    return Some(p.clone());
                }
            }
        }
        None
    }

    /// List all plugin manifests
    pub fn list_manifests(&self) -> &[PluginManifest] {
        &self.manifests
    }

    /// Reconcile loaded manifests against a list of enabled plugin IDs (e.g. from CompanionConfig).
    /// If `enabled_ids` is empty, no filtering is performed (all plugins remain enabled by default).
    pub fn reconcile_enabled_state(&mut self, enabled_ids: &[String]) {
        if enabled_ids.is_empty() {
            return;
        }
        for m in &mut self.manifests {
            m.enabled = enabled_ids.contains(&m.id);
        }
    }

    /// Execute plugin by ID or action_id
    pub async fn execute(&self, id_or_action: &str, ctx: &PluginContext) -> Result<PluginResult> {
        let plugin = self.get(id_or_action).ok_or_else(|| {
            CompanionError::Plugin(format!(
                "Plugin with id or action '{}' not found in registry",
                id_or_action
            ))
        })?;
        plugin.execute(ctx).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BridgeOperations, DocumentInfo, PluginCommandStep};
    use async_trait::async_trait;
    use image::RgbaImage;
    use serde_json::json;
    use std::sync::Mutex;

    struct MockBridge {
        executed: Mutex<Vec<(String, serde_json::Value)>>,
        fail_on: Option<String>,
    }

    impl MockBridge {
        fn new() -> Self {
            Self {
                executed: Mutex::new(Vec::new()),
                fail_on: None,
            }
        }

        fn with_fail_on(command: &str) -> Self {
            Self {
                executed: Mutex::new(Vec::new()),
                fail_on: Some(command.to_string()),
            }
        }
    }

    #[async_trait]
    impl BridgeOperations for MockBridge {
        async fn execute_command(
            &self,
            command: &str,
            params: serde_json::Value,
        ) -> Result<serde_json::Value> {
            if let Some(ref fail) = self.fail_on {
                if fail == command {
                    return Err(CompanionError::Bridge(format!("Mock failure on {command}")));
                }
            }
            self.executed
                .lock()
                .unwrap()
                .push((command.to_string(), params.clone()));
            Ok(json!({ "status": "ok", "cmd": command }))
        }

        async fn copy_active_layer_image(&self) -> Result<RgbaImage> {
            Ok(RgbaImage::new(10, 10))
        }

        async fn paste_image_in_place(&self, _image: &RgbaImage) -> Result<serde_json::Value> {
            Ok(json!({ "layer": 101 }))
        }

        async fn rename_layer(&self, layer_id: u64, new_name: &str) -> Result<serde_json::Value> {
            Ok(json!({ "renamed": layer_id, "name": new_name }))
        }

        async fn get_document_info(&self) -> Result<DocumentInfo> {
            Ok(DocumentInfo {
                name: "TestDoc".to_string(),
                width: 800,
                height: 600,
                active_layer: Some(1),
                active_layer_name: Some("Layer 1".to_string()),
                has_selection: false,
                selection_bounds: None,
                ..Default::default()
            })
        }
    }

    #[tokio::test]
    async fn test_nocode_plugin_execute_success() {
        let manifest = PluginManifest {
            id: "macro.test".to_string(),
            name: "Test Macro".to_string(),
            version: "1.0.0".to_string(),
            description: "Test macro".to_string(),
            author: "Tester".to_string(),
            plugin_type: PluginType::NoCode,
            icon: None,
            commands: vec![
                PluginCommandStep {
                    command: "layer.duplicate".to_string(),
                    params: json!({ "name": "Copy" }),
                    description: Some("Duplicate layer".to_string()),
                    ..Default::default()
                },
                PluginCommandStep {
                    command: "filter.blur".to_string(),
                    params: json!({ "radius": 5 }),
                    description: None,
                    ..Default::default()
                },
            ],
            models: vec![],
            action_id: None,
            entrypoint: None,
            ai: None,
            enabled: true,
            plugin_dir: None,
            ..Default::default()
        };

        let plugin = NoCodePlugin::new(manifest);
        let mock_bridge = Arc::new(MockBridge::new());
        let ctx = PluginContext {
            document: DocumentInfo {
                name: "Doc".to_string(),
                width: 100,
                height: 100,
                active_layer: Some(1),
                active_layer_name: Some("L1".to_string()),
                has_selection: false,
                selection_bounds: None,
                ..Default::default()
            },
            models_dir: PathBuf::from("models"),
            plugin_dir: PathBuf::from("plugins/test"),
            client: mock_bridge.clone(),
            sub_action_id: None,
            params: None,
        };

        let result = plugin.execute(&ctx).await.unwrap();
        assert!(result.success);
        let executed = mock_bridge.executed.lock().unwrap();
        assert_eq!(executed.len(), 2);
        assert_eq!(executed[0].0, "layer.duplicate");
        assert_eq!(executed[1].0, "filter.blur");
    }

    #[tokio::test]
    async fn test_nocode_plugin_execute_failure() {
        let manifest = PluginManifest {
            id: "macro.fail".to_string(),
            name: "Fail Macro".to_string(),
            version: "1.0.0".to_string(),
            description: "Failing macro".to_string(),
            author: "Tester".to_string(),
            plugin_type: PluginType::NoCode,
            icon: None,
            commands: vec![PluginCommandStep {
                command: "fail.cmd".to_string(),
                params: json!({}),
                description: None,
                ..Default::default()
            }],
            models: vec![],
            action_id: None,
            entrypoint: None,
            ai: None,
            enabled: true,
            plugin_dir: None,
            ..Default::default()
        };

        let plugin = NoCodePlugin::new(manifest);
        let mock_bridge = Arc::new(MockBridge::with_fail_on("fail.cmd"));
        let ctx = PluginContext {
            document: DocumentInfo {
                name: "Doc".to_string(),
                width: 100,
                height: 100,
                active_layer: None,
                active_layer_name: None,
                has_selection: false,
                selection_bounds: None,
                ..Default::default()
            },
            models_dir: PathBuf::from("models"),
            plugin_dir: PathBuf::from("plugins/test"),
            client: mock_bridge,
            sub_action_id: None,
            params: None,
        };

        let result = plugin.execute(&ctx).await;
        assert!(result.is_err());
    }

    #[test]
    fn test_plugin_registry_scan_and_load() {
        let temp_dir = std::env::temp_dir().join(format!(
            "registry_scan_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p1 = temp_dir.join("p1");
        fs::create_dir_all(&p1).unwrap();
        fs::write(
            p1.join("plugin.json"),
            r#"{
            "id": "p1.id",
            "name": "Plugin One",
            "version": "1.0",
            "description": "desc",
            "plugin_type": "no_code",
            "commands": []
        }"#,
        )
        .unwrap();

        let p2_disabled = temp_dir.join("p2_disabled");
        fs::create_dir_all(&p2_disabled).unwrap();
        fs::write(
            p2_disabled.join("plugin.json"),
            r#"{
            "id": "p2.disabled",
            "name": "Disabled Plugin",
            "version": "1.0",
            "description": "desc",
            "plugin_type": "no_code",
            "enabled": false
        }"#,
        )
        .unwrap();

        let mut registry = PluginRegistry::new(&temp_dir);
        let count = registry.scan_and_load().unwrap();
        assert_eq!(count, 1);
        assert!(registry.get("p1.id").is_some());
        assert!(registry.get("p2.disabled").is_none());

        let manifests = registry.list_manifests();
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].id, "p1.id");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_plugin_registry_execute_missing() {
        let registry = PluginRegistry::new("non_existent");
        let mock_bridge = Arc::new(MockBridge::new());
        let ctx = PluginContext {
            document: DocumentInfo {
                name: "Doc".to_string(),
                width: 10,
                height: 10,
                active_layer: None,
                active_layer_name: None,
                has_selection: false,
                selection_bounds: None,
                ..Default::default()
            },
            models_dir: PathBuf::from("models"),
            plugin_dir: PathBuf::from("plugins"),
            client: mock_bridge,
            sub_action_id: None,
            params: None,
        };

        let res = registry.execute("unknown.plugin", &ctx).await;
        assert!(res.is_err());
    }

    struct MockAlgoPlugin {
        manifest: PluginManifest,
    }

    #[async_trait]
    impl Plugin for MockAlgoPlugin {
        fn id(&self) -> &str {
            &self.manifest.id
        }

        fn manifest(&self) -> &PluginManifest {
            &self.manifest
        }

        async fn execute(&self, _ctx: &PluginContext) -> Result<PluginResult> {
            Ok(PluginResult::ok("Vectorized successfully"))
        }
    }

    #[test]
    fn test_plugin_registry_native_algorithm_factory() {
        let temp_dir = std::env::temp_dir().join(format!(
            "registry_algo_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p_algo = temp_dir.join("vectorize_plugin");
        fs::create_dir_all(&p_algo).unwrap();
        fs::write(
            p_algo.join("plugin.json"),
            r#"{
                "id": "vectorize.vtracer",
                "name": "Vectorize",
                "version": "1.0.0",
                "description": "Convert raster to vector",
                "plugin_type": "native_algorithm",
                "algorithm": {
                    "task": "vector_trace"
                }
            }"#,
        )
        .unwrap();

        let algo_factory: AlgorithmPluginFactory = Arc::new(|manifest: &PluginManifest| {
            Ok(Arc::new(MockAlgoPlugin {
                manifest: manifest.clone(),
            }))
        });

        let mut registry = PluginRegistry::new(&temp_dir).with_algorithm_factory(algo_factory);
        let count = registry.scan_and_load().unwrap();
        assert_eq!(count, 1);
        assert!(registry.get("vectorize.vtracer").is_some());

        let manifests = registry.list_manifests();
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].id, "vectorize.vtracer");
        assert_eq!(manifests[0].plugin_type, PluginType::NativeAlgorithm);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_registry_reconcile_enabled_state_filters_disabled_plugins() {
        let temp_dir = std::env::temp_dir().join(format!(
            "registry_reconcile_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut registry = PluginRegistry::new(&temp_dir);
        let m1 = PluginManifest {
            id: "plugin.a".to_string(),
            name: "Plugin A".to_string(),
            enabled: true,
            ..Default::default()
        };
        let m2 = PluginManifest {
            id: "plugin.b".to_string(),
            name: "Plugin B".to_string(),
            enabled: true,
            ..Default::default()
        };
        registry.manifests = vec![m1, m2];

        registry.reconcile_enabled_state(&["plugin.a".to_string()]);
        assert!(registry.manifests[0].enabled);
        assert!(!registry.manifests[1].enabled);
    }

    #[test]
    fn test_registry_reconcile_enabled_state_empty_keeps_all_enabled() {
        let temp_dir = std::env::temp_dir().join(format!(
            "registry_reconcile_empty_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut registry = PluginRegistry::new(&temp_dir);
        let m1 = PluginManifest {
            id: "plugin.a".to_string(),
            name: "Plugin A".to_string(),
            enabled: true,
            ..Default::default()
        };
        let m2 = PluginManifest {
            id: "plugin.b".to_string(),
            name: "Plugin B".to_string(),
            enabled: true,
            ..Default::default()
        };
        registry.manifests = vec![m1, m2];

        registry.reconcile_enabled_state(&[]);
        assert!(registry.manifests[0].enabled);
        assert!(registry.manifests[1].enabled);
    }

    #[test]
    fn test_plugin_registry_script_factory() {
        let temp_dir = std::env::temp_dir().join(format!(
            "registry_script_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p_script = temp_dir.join("script_plugin");
        fs::create_dir_all(&p_script).unwrap();
        fs::write(
            p_script.join("plugin.json"),
            r#"{
                "id": "script.test",
                "name": "Script Test",
                "version": "1.0.0",
                "description": "Test script plugin",
                "plugin_type": "script",
                "entrypoint": "pipeline.rhai"
            }"#,
        )
        .unwrap();

        let script_factory: ScriptPluginFactory = Arc::new(|manifest: &PluginManifest| {
            Ok(Arc::new(MockAlgoPlugin {
                manifest: manifest.clone(),
            }))
        });

        let mut registry = PluginRegistry::new(&temp_dir).with_script_factory(script_factory);
        let count = registry.scan_and_load().unwrap();
        assert_eq!(count, 1);
        assert!(registry.get("script.test").is_some());
        assert_eq!(registry.list_manifests().len(), 1);
        assert_eq!(registry.list_manifests()[0].plugin_type, PluginType::Script);

        let mut no_factory_reg = PluginRegistry::new(&temp_dir);
        let count_no_factory = no_factory_reg.scan_and_load().unwrap();
        assert_eq!(count_no_factory, 0);
        assert_eq!(no_factory_reg.list_manifests().len(), 1);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
