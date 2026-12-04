use core_contracts::{
    is_safe_model_filename, AiPipelineConfig, CompanionError, ModelRequirement, NormalizationMode,
    Result,
};
use image::{GrayImage, RgbaImage};
use ort::session::Session;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type NamedTensorMap = HashMap<String, (Vec<usize>, Vec<f32>)>;

pub(crate) type SessionKey = (PathBuf, std::time::SystemTime, bool);

pub(crate) struct SessionCache {
    pub(crate) entries:
        std::collections::HashMap<SessionKey, (Arc<Mutex<Session>>, std::time::Instant)>,
    pub(crate) max_capacity: usize,
}

/// Thread-safe runtime for ONNX sessions with adaptive DirectML/CPU fallback and LRU session cache
pub struct AiEngine {
    pub model_dir: PathBuf,
    pub(crate) cpu_fallback_models: Mutex<Vec<PathBuf>>,
    pub(crate) session_cache: Mutex<SessionCache>,
}

impl AiEngine {
    pub fn new(model_dir: impl AsRef<Path>) -> Self {
        Self {
            model_dir: model_dir.as_ref().to_path_buf(),
            cpu_fallback_models: Mutex::new(Vec::new()),
            session_cache: Mutex::new(SessionCache {
                entries: std::collections::HashMap::new(),
                max_capacity: 3,
            }),
        }
    }

    /// Resolve absolute or relative path to a model file across plugin dirs, app cache, and global dirs
    pub fn resolve_model_path(
        &self,
        model_name: &str,
        plugin_dir: Option<&Path>,
    ) -> Option<PathBuf> {
        // Enforce strict model isolation: model name must be a pure filename without path traversal
        if model_name.contains("..") || model_name.contains('/') || model_name.contains('\\') {
            return None;
        }

        // 1. Check inside plugin directory: plugin_dir/models/<name> or plugin_dir/<name>
        if let Some(p_dir) = plugin_dir {
            let direct = p_dir.join("models").join(model_name);
            if direct.exists() {
                return Some(direct);
            }
            let flat = p_dir.join(model_name);
            if flat.exists() {
                return Some(flat);
            }
        }

        // 2. Direct path inside configured model_dir / PhotoCraftData
        let in_models = self.model_dir.join("models").join(model_name);
        if in_models.exists() {
            return Some(in_models);
        }
        let direct = self.model_dir.join(model_name);
        if direct.exists() {
            return Some(direct);
        }

        // 3. Check relative to plugins/ directory in CWD or exe location
        let in_plugins = PathBuf::from("plugins").join("models").join(model_name);
        if in_plugins.exists() {
            return Some(in_plugins);
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                let candidate = parent.join("models").join(model_name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }

        // 4. Fallback to PhotoCraft portable models directory
        let portable = PathBuf::from("PhotoCraftData")
            .join("models")
            .join(model_name);
        if portable.exists() {
            return Some(portable);
        }

        None
    }

    /// Resolve a model together with all declared `extra_files` in the same directory.
    pub fn resolve_model_with_aux(
        &self,
        req: &ModelRequirement,
        plugin_dir: Option<&Path>,
        plugin_id: Option<&str>,
    ) -> Option<PathBuf> {
        if !is_safe_model_filename(&req.name)
            || req
                .extra_files
                .iter()
                .any(|f| !is_safe_model_filename(&f.name))
        {
            return None;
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

        let check_dir = |dir: &Path| -> Option<PathBuf> {
            let main_path = dir.join(&req.name);
            if !is_valid_file(&main_path) {
                return None;
            }
            if req
                .extra_files
                .iter()
                .all(|f| is_valid_file(&dir.join(&f.name)))
            {
                Some(main_path)
            } else {
                None
            }
        };

        if let Some(p_dir) = plugin_dir {
            if let Some(found) = check_dir(&p_dir.join("models")) {
                return Some(found);
            }
            if let Some(found) = check_dir(p_dir) {
                return Some(found);
            }
        }

        if let Some(pid) = plugin_id {
            if let Some(found) = check_dir(&self.model_dir.join("plugins").join(pid).join("models"))
            {
                return Some(found);
            }
            if let Some(found) = check_dir(
                &core_contracts::user_data_dir()
                    .join("plugins")
                    .join(pid)
                    .join("models"),
            ) {
                return Some(found);
            }
            if let Some(found) = check_dir(
                &PathBuf::from("PhotoCraftData")
                    .join("plugins")
                    .join(pid)
                    .join("models"),
            ) {
                return Some(found);
            }
        }

        if let Some(found) = check_dir(&self.model_dir.join("models")) {
            return Some(found);
        }
        if let Some(found) = check_dir(&self.model_dir) {
            return Some(found);
        }
        if let Some(found) = check_dir(&core_contracts::user_data_dir().join("models")) {
            return Some(found);
        }
        if let Some(found) = check_dir(&PathBuf::from("plugins").join("models")) {
            return Some(found);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                if let Some(found) = check_dir(&parent.join("models")) {
                    return Some(found);
                }
            }
        }
        check_dir(&PathBuf::from("PhotoCraftData").join("models"))
    }

    /// Retrieve an existing session from LRU cache or create and cache a new one
    pub fn get_or_create_session(
        &self,
        model_path: &Path,
        force_cpu: bool,
    ) -> Result<Arc<Mutex<Session>>> {
        let modified = std::fs::metadata(model_path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let key = (model_path.to_path_buf(), modified, force_cpu);

        {
            let mut cache = self.session_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((sess, touch)) = cache.entries.get_mut(&key) {
                *touch = std::time::Instant::now();
                return Ok(sess.clone());
            }
        }

        // Create new session outside of cache lock
        let new_session = self.create_session(model_path, force_cpu)?;
        let sess_arc = Arc::new(Mutex::new(new_session));

        let mut cache = self.session_cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.entries.len() >= cache.max_capacity {
            if let Some((oldest_key, _)) = cache
                .entries
                .iter()
                .min_by_key(|(_, (_, touch))| *touch)
                .map(|(k, _)| (k.clone(), ()))
            {
                cache.entries.remove(&oldest_key);
            }
        }
        cache
            .entries
            .insert(key, (sess_arc.clone(), std::time::Instant::now()));

        Ok(sess_arc)
    }

    /// Remove a model session from LRU cache upon failure or fallback
    pub fn invalidate_session(&self, model_path: &Path, force_cpu: bool) {
        let modified = std::fs::metadata(model_path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let key = (model_path.to_path_buf(), modified, force_cpu);
        let mut cache = self.session_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.entries.remove(&key);
    }

    /// Load ONNX session with DirectML or CPU execution providers
    pub fn create_session(&self, model_path: &Path, force_cpu: bool) -> Result<Session> {
        crate::loader::ensure_ort_initialized()?;

        let _is_cpu_only = force_cpu
            || self
                .cpu_fallback_models
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&model_path.to_path_buf());

        let builder = Session::builder().map_err(|e| {
            CompanionError::AiEngine(format!("Failed to init Session builder: {e}"))
        })?;

        #[cfg(windows)]
        let mut builder = if !_is_cpu_only {
            match builder.with_execution_providers([
                ort::ep::DirectML::default().build(),
                ort::ep::CPU::default().build(),
            ]) {
                Ok(b) => {
                    tracing::debug!("Configured DirectML + CPU execution provider");
                    b
                }
                Err(e) => {
                    tracing::warn!("DirectML provider setup failed ({e}), falling back to CPU");
                    Session::builder()
                        .map_err(|e| {
                            CompanionError::AiEngine(format!("Failed to re-init builder: {e}"))
                        })?
                        .with_execution_providers([ort::ep::CPU::default().build()])
                        .map_err(|e| CompanionError::AiEngine(format!("CPU provider error: {e}")))?
                }
            }
        } else {
            builder
                .with_execution_providers([ort::ep::CPU::default().build()])
                .map_err(|e| CompanionError::AiEngine(format!("CPU provider error: {e}")))?
        };

        #[cfg(not(windows))]
        let mut builder = builder
            .with_execution_providers([ort::ep::CPU::default().build()])
            .map_err(|e| CompanionError::AiEngine(format!("CPU provider error: {e}")))?;

        builder.commit_from_file(model_path).map_err(|e| {
            CompanionError::AiEngine(format!(
                "Failed to load ONNX model from {}: {e}",
                model_path.display()
            ))
        })
    }

    pub(crate) fn enforce_execution_provider_preference(
        &self,
        model_path: &Path,
        config: &AiPipelineConfig,
    ) {
        if config.execution_provider == Some(core_contracts::ExecutionProviderPreference::Cpu) {
            let mut fallback = self
                .cpu_fallback_models
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !fallback.contains(&model_path.to_path_buf()) {
                fallback.push(model_path.to_path_buf());
            }
        }
    }

    /// Paradigm 1: Image-to-Image (Denoise, Deblur, Colorization, 1:1 Filters)
    pub fn execute_image_to_image(
        &self,
        model_path: &Path,
        img: &RgbaImage,
        config: &AiPipelineConfig,
    ) -> Result<RgbaImage> {
        self.enforce_execution_provider_preference(model_path, config);
        let tile_size = config.tile_size.unwrap_or(512);
        let tile_pad = config.tile_pad.unwrap_or(16);

        let processed = self.run_tiled_rgb_inference(
            model_path,
            img,
            1,
            tile_size,
            tile_pad,
            config
                .normalize
                .as_ref()
                .unwrap_or(&NormalizationMode::ZeroToOne),
            config.pad_multiple,
        )?;

        if let Some(strength) = config.blend_strength {
            return Ok(crate::cv_ops::blend_rgb_preserving_alpha(
                img, &processed, strength,
            ));
        }
        Ok(processed)
    }

    /// Paradigm 2: Super-Resolution (2x, 4x Upscaling via Real-ESRGAN etc.)
    pub fn execute_super_resolution(
        &self,
        model_path: &Path,
        img: &RgbaImage,
        config: &AiPipelineConfig,
    ) -> Result<RgbaImage> {
        self.enforce_execution_provider_preference(model_path, config);
        let scale = config.scale.unwrap_or(2);
        let tile_size = config.tile_size.unwrap_or(512);
        let tile_pad = config.tile_pad.unwrap_or(16);

        self.run_tiled_rgb_inference(
            model_path,
            img,
            scale,
            tile_size,
            tile_pad,
            config
                .normalize
                .as_ref()
                .unwrap_or(&NormalizationMode::ZeroToOne),
            config.pad_multiple,
        )
    }

    /// Runs a single `[1, 3, H, W]` f32 tensor input and returns all named f32 output tensors.
    pub fn run_named_tensors(
        &self,
        model_path: &Path,
        input_data: Vec<f32>,
        shape: [usize; 4],
        force_cpu: bool,
    ) -> Result<NamedTensorMap> {
        let is_cpu = force_cpu
            || self
                .cpu_fallback_models
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&model_path.to_path_buf());

        let extract_outputs =
            |outputs: ort::session::SessionOutputs<'_>| -> Result<NamedTensorMap> {
                let mut map = HashMap::new();
                for (name, val) in outputs.iter() {
                    let (s, slice) = val.try_extract_tensor::<f32>().map_err(|e| {
                        CompanionError::AiEngine(format!(
                            "Failed to extract f32 tensor '{name}': {e}"
                        ))
                    })?;
                    let dims: Vec<usize> = s.iter().map(|&d| d.max(0) as usize).collect();
                    map.insert(name.to_string(), (dims, slice.to_vec()));
                }
                Ok(map)
            };

        if !is_cpu {
            if let Ok(session_arc) = self.get_or_create_session(model_path, false) {
                let mut session = session_arc.lock().unwrap_or_else(|e| e.into_inner());
                let tensor =
                    ort::value::Tensor::from_array((shape, input_data.clone())).map_err(|e| {
                        CompanionError::AiEngine(format!("Failed to build input tensor: {e}"))
                    })?;
                if let Ok(outputs) = session.run(ort::inputs![tensor]) {
                    if let Ok(map) = extract_outputs(outputs) {
                        return Ok(map);
                    }
                }
                tracing::warn!(
                    "Default session run failed in run_named_tensors, invalidating and falling back to CPU: {}",
                    model_path.display()
                );
                drop(session);
                self.invalidate_session(model_path, false);
                let mut fallback = self
                    .cpu_fallback_models
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !fallback.contains(&model_path.to_path_buf()) {
                    fallback.push(model_path.to_path_buf());
                }
            }
        }

        let cpu_session_arc = self.get_or_create_session(model_path, true)?;
        let mut cpu_session = cpu_session_arc.lock().unwrap_or_else(|e| e.into_inner());
        let tensor = ort::value::Tensor::from_array((shape, input_data)).map_err(|e| {
            CompanionError::AiEngine(format!("Failed to build CPU input tensor: {e}"))
        })?;
        let outputs = cpu_session
            .run(ort::inputs![tensor])
            .map_err(|e| CompanionError::AiEngine(format!("CPU inference failed: {e}")))?;
        extract_outputs(outputs)
    }

    /// Paradigm 3: Inpainting (LaMa Generative Fill / Object Eraser)
    pub fn execute_inpainting(
        &self,
        model_path: &Path,
        img: &RgbaImage,
        mask: &GrayImage,
        config: &AiPipelineConfig,
    ) -> Result<RgbaImage> {
        self.enforce_execution_provider_preference(model_path, config);
        let norm_mode = config
            .normalize
            .as_ref()
            .unwrap_or(&NormalizationMode::ZeroToOne);
        let tile_size = config.tile_size.unwrap_or(512);
        let tile_pad = config.tile_pad.unwrap_or(32);

        self.run_adaptive_inpaint(model_path, img, mask, tile_size, tile_pad, norm_mode)
    }

    /// Paradigm 4: Segmentation Mask / Depth Map (RMBG, Depth Anything V2)
    pub fn execute_segmentation(
        &self,
        model_path: &Path,
        img: &RgbaImage,
        config: &AiPipelineConfig,
    ) -> Result<GrayImage> {
        self.enforce_execution_provider_preference(model_path, config);
        let norm_mode = config
            .normalize
            .as_ref()
            .unwrap_or(&NormalizationMode::Centered);
        let input_size = config.input_size.unwrap_or(1024);
        let is_grayscale_layer = config
            .output_type
            .as_ref()
            .map(|t| *t == core_contracts::AiOutputType::GrayscaleLayer)
            .unwrap_or(false);
        self.run_segmentation_inference(model_path, img, norm_mode, input_size, is_grayscale_layer)
    }
}
