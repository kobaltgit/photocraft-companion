use core_contracts::{CompanionError, Result};
use std::path::PathBuf;
use std::sync::OnceLock;

static ORT_INIT_ERROR: OnceLock<Option<String>> = OnceLock::new();

/// Detect whether the host CPU supports AVX2 vector instructions
pub fn is_avx2_supported() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        is_x86_feature_detected!("avx2")
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        false
    }
}

/// Detect whether the host CPU supports baseline AVX (AVX1) instructions
pub fn is_avx_supported() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        is_x86_feature_detected!("avx")
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        false
    }
}

fn platform_ort_lib_names() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["onnxruntime.dll"]
    }
    #[cfg(target_os = "linux")]
    {
        &["libonnxruntime.so", "libonnxruntime.so.1"]
    }
    #[cfg(target_os = "macos")]
    {
        &["libonnxruntime.dylib"]
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        &["libonnxruntime.so"]
    }
}

/// Build the ordered list of candidate paths for the ONNX Runtime shared library.
pub fn onnxruntime_search_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let lib_names = platform_ort_lib_names();

    // 1. Explicit ORT_DYLIB_PATH override (if set and non-empty)
    if let Ok(env_path) = std::env::var("ORT_DYLIB_PATH") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }

    // 2. Next to the current executable (and Contents/Frameworks on macOS)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            for name in lib_names {
                candidates.push(parent.join(name));
            }
            #[cfg(target_os = "macos")]
            if let Some(contents_dir) = parent.parent() {
                let frameworks_dir = contents_dir.join("Frameworks");
                for name in lib_names {
                    candidates.push(frameworks_dir.join(name));
                }
            }
        }
    }

    // 3. Relative to current working directory, PhotoCraftData/, target/release/, target/debug/
    for name in lib_names {
        candidates.push(PathBuf::from(name));
    }
    let data_dir = PathBuf::from("PhotoCraftData");
    for name in lib_names {
        candidates.push(data_dir.join(name));
    }
    let target_rel = PathBuf::from("target").join("release");
    for name in lib_names {
        candidates.push(target_rel.join(name));
    }
    let target_deb = PathBuf::from("target").join("debug");
    for name in lib_names {
        candidates.push(target_deb.join(name));
    }

    // 4. Linux package and system library directories
    #[cfg(target_os = "linux")]
    {
        let linux_dirs = [
            "/usr/share/photocraft-companion",
            "/usr/lib64",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/local/lib",
            "/usr/lib",
        ];
        for dir in linux_dirs {
            let dir_path = PathBuf::from(dir);
            for name in lib_names {
                candidates.push(dir_path.join(name));
            }
        }
    }

    // 5. Directories from LD_LIBRARY_PATH (Linux), DYLD_LIBRARY_PATH (macOS), PATH (Windows)
    #[cfg(target_os = "linux")]
    let search_env_var = "LD_LIBRARY_PATH";
    #[cfg(target_os = "macos")]
    let search_env_var = "DYLD_LIBRARY_PATH";
    #[cfg(target_os = "windows")]
    let search_env_var = "PATH";
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let search_env_var = "LD_LIBRARY_PATH";

    if let Some(paths_val) = std::env::var_os(search_env_var) {
        for dir in std::env::split_paths(&paths_val) {
            if !dir.as_os_str().is_empty() {
                for name in lib_names {
                    candidates.push(dir.join(name));
                }
            }
        }
    }

    candidates
}

/// Return the first candidate path that points to an existing regular file (ignoring directories).
pub fn find_onnxruntime_in_candidates(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_file()).cloned()
}

/// Find onnxruntime shared library across common search paths
pub fn find_onnxruntime_dll() -> Option<PathBuf> {
    let candidates = onnxruntime_search_candidates();
    find_onnxruntime_in_candidates(&candidates)
}

/// Thread-safe one-time dynamic initialization of ONNX Runtime
pub fn ensure_ort_initialized() -> Result<()> {
    let err_opt = ORT_INIT_ERROR.get_or_init(|| {
        let avx2 = is_avx2_supported();
        let avx = is_avx_supported();
        tracing::info!("Host CPU capabilities: AVX={}, AVX2={}", avx, avx2);

        let candidates = onnxruntime_search_candidates();
        if let Some(dll_path) = find_onnxruntime_in_candidates(&candidates) {
            tracing::info!(
                "Loading ONNX Runtime dynamically from: {}",
                dll_path.display()
            );
            match ort::init_from(&dll_path) {
                Ok(builder) => {
                    let _ = builder.with_name("photocraft_companion").commit();
                    None
                }
                Err(e) => Some(format!(
                    "Failed to load ONNX dynamic library from {}: {e}",
                    dll_path.display()
                )),
            }
        } else {
            let checked_list = candidates
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            tracing::error!(
                "ONNX Runtime shared library not found in any candidate path: [{}]",
                checked_list
            );
            Some(format!(
                "ONNX Runtime shared library not found. Set ORT_DYLIB_PATH or place the library next to the executable. Checked paths: [{checked_list}]"
            ))
        }
    });

    if let Some(err) = err_opt {
        Err(CompanionError::AiEngine(err.clone()))
    } else {
        Ok(())
    }
}
