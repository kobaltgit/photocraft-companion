use super::{ModelDownloadEvent, ModelDownloadProgress};
use core_contracts::{is_safe_model_filename, ModelRequirement, PluginManifest};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFileSpec {
    pub name: String,
    pub url: Option<String>,
    pub sha256: Option<String>,
    pub size_mb: Option<u64>,
}

pub fn build_download_file_list(req: &ModelRequirement) -> Vec<ModelFileSpec> {
    let mut files = Vec::with_capacity(1 + req.extra_files.len());
    files.push(ModelFileSpec {
        name: req.name.clone(),
        url: req.url.clone(),
        sha256: req.sha256.clone(),
        size_mb: req.size_mb,
    });
    for extra in &req.extra_files {
        files.push(ModelFileSpec {
            name: extra.name.clone(),
            url: extra.url.clone(),
            sha256: extra.sha256.clone(),
            size_mb: extra.size_mb,
        });
    }
    files
}

pub fn compute_total_bytes(files: &[ModelFileSpec]) -> u64 {
    files.iter().fold(0u64, |acc, f| {
        let file_bytes = f.size_mb.unwrap_or(0).saturating_mul(1024 * 1024);
        acc.saturating_add(file_bytes)
    })
}

pub fn resolve_model_target_dir(manifest: &PluginManifest) -> PathBuf {
    let candidate = manifest
        .plugin_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("plugins").join(&manifest.id))
        .join("models");
    if std::fs::create_dir_all(&candidate).is_ok() && core_contracts::is_dir_writable(&candidate) {
        candidate
    } else {
        let fallback = core_contracts::user_data_dir()
            .join("plugins")
            .join(&manifest.id)
            .join("models");
        let _ = std::fs::create_dir_all(&fallback);
        fallback
    }
}

pub fn verify_file_sha256(path: &Path, expected_sha256: &str) -> bool {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    let actual_hex = hex::encode(hasher.finalize());
    actual_hex.eq_ignore_ascii_case(expected_sha256.trim())
}

pub fn download_via_curl(url: &str, part_file: &Path) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        if Path::new("C:\\Windows\\System32\\curl.exe").exists() {
            std::process::Command::new("C:\\Windows\\System32\\curl.exe")
        } else {
            std::process::Command::new("curl.exe")
        }
    } else if Path::new("/usr/bin/curl").exists() {
        std::process::Command::new("/usr/bin/curl")
    } else {
        std::process::Command::new("curl")
    };
    cmd.arg("--create-dirs")
        .arg("-L")
        .arg("-f")
        .arg("-o")
        .arg(part_file)
        .arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.status() {
        Ok(exit_status) if exit_status.success() => Ok(()),
        Ok(exit_status) => Err(format!("curl exited with code {:?}", exit_status.code())),
        Err(e) => Err(e.to_string()),
    }
}

pub fn spawn_model_download(
    manifest: &PluginManifest,
    req: &ModelRequirement,
) -> (Receiver<ModelDownloadEvent>, ModelDownloadProgress) {
    let target_dir = resolve_model_target_dir(manifest);
    spawn_model_download_with(
        manifest.id.clone(),
        req,
        target_dir,
        Duration::from_millis(100),
        download_via_curl,
    )
}

pub fn spawn_model_download_with<F>(
    plugin_id: String,
    req: &ModelRequirement,
    target_dir: PathBuf,
    poll_interval: Duration,
    downloader: F,
) -> (Receiver<ModelDownloadEvent>, ModelDownloadProgress)
where
    F: Fn(&str, &Path) -> Result<(), String> + Send + Sync + 'static,
{
    let files = build_download_file_list(req);
    let total_bytes = compute_total_bytes(&files);
    let display_model_name = req.name.clone();
    let initial_progress = ModelDownloadProgress {
        model_name: display_model_name.clone(),
        plugin_id: plugin_id.clone(),
        downloaded_bytes: 0,
        total_bytes,
        speed_bytes_sec: 0.0,
    };

    let (tx, rx) = mpsc::channel();

    for f in &files {
        if !is_safe_model_filename(&f.name) {
            let _ = tx.send(ModelDownloadEvent::Error {
                model_name: f.name.clone(),
                error: format!("Unsafe model filename '{}'", f.name),
            });
            return (rx, initial_progress);
        }
        let has_valid_url = f
            .url
            .as_deref()
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false);
        if !has_valid_url {
            let _ = tx.send(ModelDownloadEvent::Error {
                model_name: f.name.clone(),
                error: format!("Missing download URL for '{}'", f.name),
            });
            return (rx, initial_progress);
        }
    }

    let done_flag = Arc::new(AtomicBool::new(false));
    let completed_bytes = Arc::new(AtomicU64::new(0));
    let current_part_path = Arc::new(std::sync::Mutex::new(Option::<PathBuf>::None));

    let done_flag_worker = done_flag.clone();
    let completed_worker = completed_bytes.clone();
    let current_part_worker = current_part_path.clone();
    let tx_worker = tx.clone();
    let target_dir_worker = target_dir;
    let display_name_worker = display_model_name.clone();

    std::thread::spawn(move || {
        if let Err(e) = std::fs::create_dir_all(&target_dir_worker) {
            done_flag_worker.store(true, Ordering::SeqCst);
            let _ = tx_worker.send(ModelDownloadEvent::Error {
                model_name: display_name_worker,
                error: e.to_string(),
            });
            return;
        }

        for f in &files {
            let url = f.url.as_deref().unwrap_or("").trim();
            let target_file = target_dir_worker.join(&f.name);
            let part_file = target_dir_worker.join(format!("{}.part", f.name));

            let _ = std::fs::remove_file(&part_file);
            if let Ok(mut guard) = current_part_worker.lock() {
                *guard = Some(part_file.clone());
            }

            match downloader(url, &part_file) {
                Ok(()) => {
                    if let Some(ref expected_sha256) = f.sha256 {
                        if !expected_sha256.trim().is_empty()
                            && !verify_file_sha256(&part_file, expected_sha256)
                        {
                            if let Ok(mut guard) = current_part_worker.lock() {
                                *guard = None;
                            }
                            let _ = std::fs::remove_file(&part_file);
                            done_flag_worker.store(true, Ordering::SeqCst);
                            let _ = tx_worker.send(ModelDownloadEvent::Error {
                                model_name: f.name.clone(),
                                error: "SHA256 checksum verification failed".to_string(),
                            });
                            return;
                        }
                    }

                    let file_len = std::fs::metadata(&part_file).map(|m| m.len()).unwrap_or(0);
                    if let Ok(mut guard) = current_part_worker.lock() {
                        *guard = None;
                        completed_worker.fetch_add(file_len, Ordering::SeqCst);
                    }

                    if let Err(e) = std::fs::rename(&part_file, &target_file) {
                        let _ = std::fs::remove_file(&part_file);
                        done_flag_worker.store(true, Ordering::SeqCst);
                        let _ = tx_worker.send(ModelDownloadEvent::Error {
                            model_name: f.name.clone(),
                            error: e.to_string(),
                        });
                        return;
                    }
                }
                Err(err_msg) => {
                    if let Ok(mut guard) = current_part_worker.lock() {
                        *guard = None;
                    }
                    let _ = std::fs::remove_file(&part_file);
                    done_flag_worker.store(true, Ordering::SeqCst);
                    let _ = tx_worker.send(ModelDownloadEvent::Error {
                        model_name: f.name.clone(),
                        error: err_msg,
                    });
                    return;
                }
            }
        }

        done_flag_worker.store(true, Ordering::SeqCst);
        let _ = tx_worker.send(ModelDownloadEvent::Finished {
            model_name: display_name_worker,
        });
    });

    // Monitor thread: polls combined bytes (completed_bytes + current_part_bytes)
    let done_flag_monitor = done_flag;
    let completed_monitor = completed_bytes;
    let current_part_monitor = current_part_path;
    let tx_monitor = tx;
    std::thread::spawn(move || {
        let mut last_bytes = 0u64;
        let mut last_time = std::time::Instant::now();
        let min_dt = (poll_interval.as_secs_f32() * 0.4).max(0.002);

        while !done_flag_monitor.load(Ordering::SeqCst) {
            std::thread::sleep(poll_interval);
            if done_flag_monitor.load(Ordering::SeqCst) {
                break;
            }
            let cur_bytes = {
                let guard = current_part_monitor
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let completed = completed_monitor.load(Ordering::SeqCst);
                let part_len = guard
                    .as_ref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                completed.saturating_add(part_len)
            };
            let now = std::time::Instant::now();
            let dt = now.duration_since(last_time).as_secs_f32();
            let speed = if dt >= min_dt && cur_bytes >= last_bytes {
                (cur_bytes - last_bytes) as f32 / dt
            } else {
                0.0
            };
            last_bytes = cur_bytes;
            last_time = now;

            let _ = tx_monitor.send(ModelDownloadEvent::Progress(ModelDownloadProgress {
                model_name: display_model_name.clone(),
                plugin_id: plugin_id.clone(),
                downloaded_bytes: cur_bytes,
                total_bytes,
                speed_bytes_sec: speed,
            }));
        }
    });

    (rx, initial_progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_contracts::ModelAuxFile;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn sha256_hex(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hex::encode(hasher.finalize())
    }

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "{}_{}",
            prefix,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn test_build_download_file_list_and_total_bytes() {
        let req = ModelRequirement {
            role: Some("upscale".to_string()),
            name: "main_model.onnx".to_string(),
            required: true,
            size_mb: Some(12),
            url: Some("https://example.com/main_model.onnx".to_string()),
            sha256: None,
            extra_files: vec![
                ModelAuxFile {
                    name: "main_model.onnx.data".to_string(),
                    size_mb: Some(240),
                    url: Some("https://example.com/main_model.onnx.data".to_string()),
                    sha256: None,
                },
                ModelAuxFile {
                    name: "tokenizer.json".to_string(),
                    size_mb: None,
                    url: Some("https://example.com/tokenizer.json".to_string()),
                    sha256: None,
                },
            ],
        };

        let files = build_download_file_list(&req);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].name, "main_model.onnx");
        assert_eq!(files[1].name, "main_model.onnx.data");
        assert_eq!(files[2].name, "tokenizer.json");
        assert_eq!(compute_total_bytes(&files), (12 + 240) * 1024 * 1024);
    }

    #[test]
    fn test_sequential_download_missing_url_returns_error() {
        let temp_dir = make_temp_dir("dl_missing_url");
        let req = ModelRequirement {
            role: None,
            name: "main.onnx".to_string(),
            required: true,
            size_mb: Some(1),
            url: Some("https://example.com/main.onnx".to_string()),
            sha256: None,
            extra_files: vec![ModelAuxFile {
                name: "main.onnx.data".to_string(),
                size_mb: Some(2),
                url: None,
                sha256: None,
            }],
        };

        let (rx, initial) = spawn_model_download_with(
            "test.plugin".to_string(),
            &req,
            temp_dir.clone(),
            Duration::from_millis(10),
            |_url, _part| Ok(()),
        );
        assert_eq!(initial.total_bytes, 3 * 1024 * 1024);

        let evt = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        match evt {
            ModelDownloadEvent::Error { model_name, error } => {
                assert_eq!(model_name, "main.onnx.data");
                assert!(error.contains("Missing download URL"));
            }
            other => panic!("Expected Error event, got {:?}", other),
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sequential_download_unsafe_filename_returns_error() {
        let temp_dir = make_temp_dir("dl_unsafe_name");
        let req = ModelRequirement {
            role: None,
            name: "../escape.onnx".to_string(),
            required: true,
            size_mb: Some(1),
            url: Some("https://example.com/escape.onnx".to_string()),
            sha256: None,
            extra_files: Vec::new(),
        };

        let (rx, _) = spawn_model_download_with(
            "test.plugin".to_string(),
            &req,
            temp_dir.clone(),
            Duration::from_millis(10),
            |_url, _part| Ok(()),
        );

        let evt = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(evt, ModelDownloadEvent::Error { .. }));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sequential_download_continuous_progress_and_sha256_success() {
        let temp_dir = make_temp_dir("dl_multi_ok");
        let main_bytes = vec![0xAAu8; 16 * 1024];
        let extra_bytes = vec![0xBBu8; 32 * 1024];
        let main_sha = sha256_hex(&main_bytes);
        let extra_sha = sha256_hex(&extra_bytes);

        let req = ModelRequirement {
            role: Some("test_role".to_string()),
            name: "model.onnx".to_string(),
            required: true,
            size_mb: Some(1),
            url: Some("https://mock.local/model.onnx".to_string()),
            sha256: Some(main_sha),
            extra_files: vec![ModelAuxFile {
                name: "model.onnx.data".to_string(),
                size_mb: Some(2),
                url: Some("https://mock.local/model.onnx.data".to_string()),
                sha256: Some(extra_sha),
            }],
        };

        let main_clone = main_bytes.clone();
        let extra_clone = extra_bytes.clone();
        let (rx, initial) = spawn_model_download_with(
            "test.multi".to_string(),
            &req,
            temp_dir.clone(),
            Duration::from_millis(10),
            move |url, part_file| {
                let payload = if url.ends_with(".data") {
                    &extra_clone
                } else {
                    &main_clone
                };
                let mut f = std::fs::File::create(part_file).map_err(|e| e.to_string())?;
                for chunk in payload.chunks(payload.len() / 4) {
                    f.write_all(chunk).map_err(|e| e.to_string())?;
                    f.flush().map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            },
        );

        assert_eq!(initial.total_bytes, 3 * 1024 * 1024);

        let mut last_downloaded = 0u64;
        let mut saw_positive_speed = false;
        let mut saw_second_file_bytes = false;
        let mut progress_count = 0usize;
        let mut finished = false;

        while let Ok(evt) = rx.recv_timeout(Duration::from_secs(5)) {
            match evt {
                ModelDownloadEvent::Progress(p) => {
                    assert!(
                        p.downloaded_bytes >= last_downloaded,
                        "downloaded_bytes regressed across file boundary: {} < {}",
                        p.downloaded_bytes,
                        last_downloaded
                    );
                    last_downloaded = p.downloaded_bytes;
                    progress_count += 1;
                    if p.speed_bytes_sec > 0.0 {
                        saw_positive_speed = true;
                    }
                    if p.downloaded_bytes > main_bytes.len() as u64 {
                        saw_second_file_bytes = true;
                    }
                }
                ModelDownloadEvent::Finished { model_name } => {
                    assert_eq!(model_name, "model.onnx");
                    finished = true;
                    break;
                }
                ModelDownloadEvent::Error { model_name, error } => {
                    panic!("Unexpected download error for {}: {}", model_name, error);
                }
            }
        }

        assert!(finished);
        assert!(progress_count >= 2);
        assert!(saw_positive_speed);
        assert!(saw_second_file_bytes);

        assert_eq!(
            std::fs::read(temp_dir.join("model.onnx")).unwrap(),
            main_bytes
        );
        assert_eq!(
            std::fs::read(temp_dir.join("model.onnx.data")).unwrap(),
            extra_bytes
        );
        assert!(!temp_dir.join("model.onnx.part").exists());
        assert!(!temp_dir.join("model.onnx.data.part").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sequential_download_sha256_mismatch_returns_exact_error() {
        let temp_dir = make_temp_dir("dl_sha_fail");
        let main_bytes = b"valid-main-weights";
        let main_sha = sha256_hex(main_bytes);

        let req = ModelRequirement {
            role: None,
            name: "model.onnx".to_string(),
            required: true,
            size_mb: Some(1),
            url: Some("https://mock.local/model.onnx".to_string()),
            sha256: Some(main_sha),
            extra_files: vec![ModelAuxFile {
                name: "model.onnx.data".to_string(),
                size_mb: Some(1),
                url: Some("https://mock.local/model.onnx.data".to_string()),
                sha256: Some(
                    "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
                ),
            }],
        };

        let (rx, _) = spawn_model_download_with(
            "test.sha_fail".to_string(),
            &req,
            temp_dir.clone(),
            Duration::from_millis(20),
            move |url, part_file| {
                if url.ends_with(".data") {
                    std::fs::write(part_file, b"corrupted-aux-data").map_err(|e| e.to_string())
                } else {
                    std::fs::write(part_file, main_bytes).map_err(|e| e.to_string())
                }
            },
        );

        let mut got_error = None;
        while let Ok(evt) = rx.recv_timeout(Duration::from_secs(5)) {
            match evt {
                ModelDownloadEvent::Progress(_) => {}
                ModelDownloadEvent::Error { model_name, error } => {
                    got_error = Some((model_name, error));
                    break;
                }
                ModelDownloadEvent::Finished { .. } => {
                    panic!("Expected SHA256 verification error, got Finished");
                }
            }
        }

        let (err_model, err_msg) = got_error.expect("Expected Error event");
        assert_eq!(err_model, "model.onnx.data");
        assert_eq!(err_msg, "SHA256 checksum verification failed");
        assert!(!temp_dir.join("model.onnx.data.part").exists());
        assert!(!temp_dir.join("model.onnx.data").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
