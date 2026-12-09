use core_contracts::PluginManifest;
use std::path::PathBuf;

static RUNTIME_TOOL_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, (bool, std::time::Instant)>>,
> = std::sync::OnceLock::new();

pub fn clear_runtime_tool_cache() {
    if let Some(mutex) = RUNTIME_TOOL_CACHE.get() {
        if let Ok(mut map) = mutex.lock() {
            map.clear();
        }
    }
}

pub fn is_runtime_tool_installed(tool_name: &str) -> bool {
    let mutex =
        RUNTIME_TOOL_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let now = std::time::Instant::now();
    if let Ok(guard) = mutex.lock() {
        if let Some((installed, timestamp)) = guard.get(tool_name) {
            if now.duration_since(*timestamp) < std::time::Duration::from_secs(10) {
                return *installed;
            }
        }
    }

    let installed = is_runtime_tool_installed_uncached(tool_name);
    if let Ok(mut guard) = mutex.lock() {
        guard.insert(tool_name.to_string(), (installed, now));
    }
    installed
}

fn is_runtime_tool_installed_uncached(tool_name: &str) -> bool {
    let check_candidate = |p: PathBuf| -> bool {
        if p.is_file() {
            return true;
        }
        #[cfg(target_os = "windows")]
        {
            if !tool_name.ends_with(".exe") && p.with_extension("exe").is_file() {
                return true;
            }
        }
        false
    };

    // 1. Check local & user PhotoCraftData/bin/
    let local_bin = PathBuf::from("PhotoCraftData").join("bin").join(tool_name);
    if check_candidate(local_bin) {
        return true;
    }
    let user_bin = core_contracts::user_data_dir()
        .join("PhotoCraftData")
        .join("bin")
        .join(tool_name);
    if check_candidate(user_bin) {
        return true;
    }
    let direct_bin = PathBuf::from("bin").join(tool_name);
    if check_candidate(direct_bin) {
        return true;
    }

    // 2. Check system PATH
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(tool_name);
            if check_candidate(candidate) {
                return true;
            }
        }
    }

    false
}

// Tuple: (all_installed, required_installed, timestamp)
type ModelsInstalledCacheMap = std::collections::HashMap<String, (bool, bool, std::time::Instant)>;
static MODELS_INSTALLED_CACHE: std::sync::OnceLock<std::sync::Mutex<ModelsInstalledCacheMap>> =
    std::sync::OnceLock::new();

fn get_or_compute_models_installed_cached(manifest: &PluginManifest) -> (bool, bool) {
    let mutex = MODELS_INSTALLED_CACHE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let now = std::time::Instant::now();
    if let Ok(guard) = mutex.lock() {
        if let Some(&(all_installed, required_installed, timestamp)) = guard.get(&manifest.id) {
            if now.duration_since(timestamp) < std::time::Duration::from_secs(5) {
                return (all_installed, required_installed);
            }
        }
    }

    let all_installed = manifest.all_models_installed();
    let required_installed = manifest.required_models_installed();
    if let Ok(mut guard) = mutex.lock() {
        guard.insert(
            manifest.id.clone(),
            (all_installed, required_installed, now),
        );
    }
    (all_installed, required_installed)
}

pub fn is_plugin_models_installed_cached(manifest: &PluginManifest) -> bool {
    get_or_compute_models_installed_cached(manifest).0
}

pub fn is_plugin_required_models_installed_cached(manifest: &PluginManifest) -> bool {
    get_or_compute_models_installed_cached(manifest).1
}

pub fn invalidate_models_installed_cache(plugin_id: Option<&str>) {
    if let Some(mutex) = MODELS_INSTALLED_CACHE.get() {
        if let Ok(mut guard) = mutex.lock() {
            if let Some(id) = plugin_id {
                guard.remove(id);
            } else {
                guard.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_contracts::ModelRequirement;

    #[test]
    fn test_required_models_installed_cached_with_optional_missing_and_invalidation() {
        let temp_dir = std::env::temp_dir().join(format!(
            "cache_req_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let models_dir = temp_dir.join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let req_path = models_dir.join("required.onnx");
        std::fs::write(&req_path, b"weights").unwrap();

        let manifest = PluginManifest {
            id: format!("cache.test.{}", std::process::id()),
            name: "Cache Test".to_string(),
            plugin_dir: Some(temp_dir.clone()),
            models: vec![
                ModelRequirement {
                    role: Some("req".to_string()),
                    name: "required.onnx".to_string(),
                    required: true,
                    size_mb: Some(1),
                    url: Some("https://example.com/required.onnx".to_string()),
                    sha256: None,
                    extra_files: Vec::new(),
                },
                ModelRequirement {
                    role: Some("opt".to_string()),
                    name: "optional.onnx".to_string(),
                    required: false,
                    size_mb: Some(1),
                    url: Some("https://example.com/optional.onnx".to_string()),
                    sha256: None,
                    extra_files: Vec::new(),
                },
            ],
            ..Default::default()
        };

        invalidate_models_installed_cache(Some(&manifest.id));
        assert!(!is_plugin_models_installed_cached(&manifest));
        assert!(is_plugin_required_models_installed_cached(&manifest));

        // Remove required model on disk: cached result stays true until invalidated
        std::fs::remove_file(&req_path).unwrap();
        assert!(is_plugin_required_models_installed_cached(&manifest));

        invalidate_models_installed_cache(Some(&manifest.id));
        assert!(!is_plugin_required_models_installed_cached(&manifest));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
