use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use super::context::*;

use super::action::{AlgorithmConfig, PluginCommandStep, SubAction};
use super::pipeline::AiPipelineConfig;
use super::widget::InteractiveUiConfig;

fn default_author() -> String {
    "PhotoCraft Community".to_string()
}

fn default_true() -> bool {
    true
}

/// Localized metadata for a plugin or sub-action
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PluginLocaleInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Binary/CLI runtime dependency needed by a plugin (e.g. ffmpeg, vtracer)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeToolRequirement {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_windows_x64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_linux_x64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_macos_arm64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_macos_x64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Manifest definition for any plugin (No-Code, AI, Script, or External)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_ru: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_ru: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub locales: std::collections::HashMap<String, PluginLocaleInfo>,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub plugin_type: PluginType,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub commands: Vec<PluginCommandStep>,
    #[serde(default)]
    pub post_commands: Vec<PluginCommandStep>,
    #[serde(default)]
    pub sub_actions: Vec<SubAction>,
    #[serde(default)]
    pub input: PluginInputSource,
    #[serde(default)]
    pub output_mode: PluginOutputMode,
    #[serde(default)]
    pub models: Vec<ModelRequirement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_tools: Vec<RuntimeToolRequirement>,
    #[serde(default)]
    pub action_id: Option<String>,
    #[serde(default)]
    pub entrypoint: Option<String>,
    #[serde(default)]
    pub ai: Option<AiPipelineConfig>,
    #[serde(default)]
    pub algorithm: Option<AlgorithmConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive_ui: Option<InteractiveUiConfig>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(skip)]
    pub plugin_dir: Option<PathBuf>,
}

/// Source of image data for plugin execution
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginInputSource {
    #[default]
    ActiveLayer,
    Selection,
    Canvas,
}

/// Output integration mode of plugin result in PhotoCraft
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginOutputMode {
    #[default]
    InPlace,
    NewLayer,
    Mask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginType {
    /// Declarative macro running PhotoCraft engine commands sequentially
    #[default]
    NoCode,
    /// Native Rust/C++ AI inference or high-perf memory processing
    NativeAi,
    /// Native algorithmic processing without neural weights (e.g. VTracer vectorization)
    NativeAlgorithm,
    /// Script-based automation (e.g. Rhai / Lua / JS)
    Script,
    /// External CLI process communicating via stdin/stdout or clipboard
    ExternalCli,
    /// Dynamic interactive user interface plugin (with custom widgets or script bindings)
    InteractiveUi,
}

/// Auxiliary model file (e.g. `.onnx.data` external weights) colocated in the same folder as the main `.onnx`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelAuxFile {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Validates that a model filename is a non-empty pure filename without path traversal.
pub fn is_safe_model_filename(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && !name.contains("..") && !name.contains('/') && !name.contains('\\')
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRequirement {
    #[serde(default)]
    pub role: Option<String>,
    pub name: String,
    pub required: bool,
    pub size_mb: Option<u64>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_files: Vec<ModelAuxFile>,
}

impl PluginManifest {
    pub fn is_model_installed(&self, model: &ModelRequirement) -> bool {
        // Enforce strict model isolation: model and auxiliary names must be pure filenames without path traversal
        if !is_safe_model_filename(&model.name)
            || model
                .extra_files
                .iter()
                .any(|f| !is_safe_model_filename(&f.name))
        {
            return false;
        }

        let is_valid_file = |path: &Path| {
            if let Ok(meta) = std::fs::metadata(path) {
                meta.is_file()
                    && meta.len() > 0
                    && !path
                        .extension()
                        .map(|ext| ext.eq_ignore_ascii_case("part"))
                        .unwrap_or(false)
            } else {
                false
            }
        };

        let dir_has_all_files = |dir: &Path| {
            is_valid_file(&dir.join(&model.name))
                && model
                    .extra_files
                    .iter()
                    .all(|f| is_valid_file(&dir.join(&f.name)))
        };

        if let Some(ref dir) = self.plugin_dir {
            if dir_has_all_files(&dir.join("models")) {
                return true;
            }
            if dir_has_all_files(dir) {
                return true;
            }
        }
        // Fallback global check in models/
        if dir_has_all_files(&PathBuf::from("models")) {
            return true;
        }
        if dir_has_all_files(&crate::user_data_dir().join("models")) {
            return true;
        }
        if dir_has_all_files(
            &crate::user_data_dir()
                .join("plugins")
                .join(&self.id)
                .join("models"),
        ) {
            return true;
        }
        if dir_has_all_files(
            &PathBuf::from("PhotoCraftData")
                .join("plugins")
                .join(&self.id)
                .join("models"),
        ) {
            return true;
        }
        dir_has_all_files(&PathBuf::from("PhotoCraftData").join("models"))
    }

    pub fn all_models_installed(&self) -> bool {
        if self.models.is_empty() {
            return true;
        }
        self.models.iter().all(|m| self.is_model_installed(m))
    }

    pub fn required_models_installed(&self) -> bool {
        self.models
            .iter()
            .filter(|m| m.required)
            .all(|m| self.is_model_installed(m))
    }

    pub fn model_by_role(&self, role: &str) -> Option<&ModelRequirement> {
        self.models.iter().find(|m| m.role.as_deref() == Some(role))
    }

    pub fn localized_name(&self, lang: &str) -> &str {
        let lang_code = lang.to_ascii_lowercase();
        if let Some(locale) = self.locales.get(&lang_code) {
            if let Some(ref name) = locale.name {
                return name;
            }
        }
        if let Some((base, _)) = lang_code.split_once('-') {
            if let Some(locale) = self.locales.get(base) {
                if let Some(ref name) = locale.name {
                    return name;
                }
            }
        }
        if lang_code == "ru" || lang_code.starts_with("ru") {
            if let Some(ref name_ru) = self.name_ru {
                return name_ru;
            }
        }
        &self.name
    }

    pub fn localized_description(&self, lang: &str) -> &str {
        let lang_code = lang.to_ascii_lowercase();
        if let Some(locale) = self.locales.get(&lang_code) {
            if let Some(ref desc) = locale.description {
                return desc;
            }
        }
        if let Some((base, _)) = lang_code.split_once('-') {
            if let Some(locale) = self.locales.get(base) {
                if let Some(ref desc) = locale.description {
                    return desc;
                }
            }
        }
        if lang_code == "ru" || lang_code.starts_with("ru") {
            if let Some(ref desc_ru) = self.description_ru {
                return desc_ru;
            }
        }
        &self.description
    }

    pub fn name_for_lang(&self, lang: crate::Language) -> &str {
        self.localized_name(lang.code())
    }

    pub fn description_for_lang(&self, lang: crate::Language) -> &str {
        self.localized_description(lang.code())
    }

    /// Resolves the absolute path to the plugin's icon file (e.g. icon.svg).
    ///
    /// Priority:
    /// 1. `self.plugin_dir.join(icon)` if explicitly configured;
    /// 2. `self.plugin_dir.join("icon.svg")` as default;
    /// 3. Fallback to `root_plugins_dir.join(&self.id)` if `plugin_dir` is not populated.
    pub fn resolve_icon_path(&self, root_plugins_dir: Option<&Path>) -> Option<PathBuf> {
        let is_valid_file = |path: &Path| -> bool {
            if let Ok(meta) = std::fs::metadata(path) {
                meta.is_file() && meta.len() > 0
            } else {
                false
            }
        };

        // 1. Try directly with self.plugin_dir
        if let Some(ref dir) = self.plugin_dir {
            if let Some(ref icon_file) = self.icon {
                let path = dir.join(icon_file);
                if is_valid_file(&path) {
                    return Some(path);
                }
            }
            let default_svg = dir.join("icon.svg");
            if is_valid_file(&default_svg) {
                return Some(default_svg);
            }
        }

        // 2. Fallback using root_plugins_dir if provided
        if let Some(root) = root_plugins_dir {
            let candidate_dir = root.join(&self.id);
            if let Some(ref icon_file) = self.icon {
                let path = candidate_dir.join(icon_file);
                if is_valid_file(&path) {
                    return Some(path);
                }
            }
            let default_svg = candidate_dir.join("icon.svg");
            if is_valid_file(&default_svg) {
                return Some(default_svg);
            }
        }

        None
    }
}

impl Default for PluginManifest {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            version: "1.0.0".to_string(),
            description: String::new(),
            name_ru: None,
            description_ru: None,
            locales: std::collections::HashMap::new(),
            author: default_author(),
            plugin_type: PluginType::default(),
            icon: None,
            commands: Vec::new(),
            post_commands: Vec::new(),
            sub_actions: Vec::new(),
            input: PluginInputSource::default(),
            output_mode: PluginOutputMode::default(),
            models: Vec::new(),
            runtime_tools: Vec::new(),
            action_id: None,
            entrypoint: None,
            ai: None,
            algorithm: None,
            interactive_ui: None,
            enabled: true,
            plugin_dir: None,
        }
    }
}
