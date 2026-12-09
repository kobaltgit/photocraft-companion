use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer;

const MAX_LOG_SIZE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone)]
struct SharedFileWriter {
    file: Arc<Mutex<File>>,
}

struct FileGuard<'a> {
    file: &'a Mutex<File>,
}

impl Write for FileGuard<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self.file.lock().unwrap_or_else(|e| e.into_inner());
        guard.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut guard = self.file.lock().unwrap_or_else(|e| e.into_inner());
        guard.flush()
    }
}

impl<'a> MakeWriter<'a> for SharedFileWriter {
    type Writer = FileGuard<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        FileGuard { file: &self.file }
    }
}

fn parse_log_level() -> LevelFilter {
    match std::env::var("RUST_LOG")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "trace" => LevelFilter::TRACE,
        "debug" => LevelFilter::DEBUG,
        "warn" => LevelFilter::WARN,
        "error" => LevelFilter::ERROR,
        "off" => LevelFilter::OFF,
        _ => LevelFilter::INFO,
    }
}

fn rotate_if_oversized(log_path: &Path) {
    if let Ok(meta) = std::fs::metadata(log_path) {
        if meta.len() >= MAX_LOG_SIZE_BYTES {
            let backup_path = log_path.with_file_name("companion.1.log");
            let _ = std::fs::remove_file(&backup_path);
            let _ = std::fs::rename(log_path, &backup_path);
        }
    }
}

fn open_log_file(data_dir: &Path) -> Option<(PathBuf, File)> {
    let logs_dir = data_dir.join("logs");
    std::fs::create_dir_all(&logs_dir).ok()?;
    let log_path = logs_dir.join("companion.log");
    rotate_if_oversized(&log_path);
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok()?;
    Some((log_path, file))
}

/// Initializes tracing to stderr and `<data_dir>/logs/companion.log` with a panic hook.
pub fn init_logging(data_dir: &Path) -> Option<PathBuf> {
    let level = parse_log_level();

    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_writer(io::stderr)
        .with_target(true)
        .with_filter(level);

    let opened = open_log_file(data_dir);
    let log_path = opened.as_ref().map(|(p, _)| p.clone());

    if let Some((_, file)) = opened {
        let file_writer = SharedFileWriter {
            file: Arc::new(Mutex::new(file)),
        };
        let file_layer = tracing_subscriber::fmt::layer()
            .with_writer(file_writer)
            .with_ansi(false)
            .with_target(true)
            .with_filter(level);

        let _ = tracing_subscriber::registry()
            .with(stderr_layer)
            .with(file_layer)
            .try_init();
    } else {
        let _ = tracing_subscriber::registry().with(stderr_layer).try_init();
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("PANIC: {info}");
        default_hook(info);
    }));

    log_path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_open_and_rotate_log_file() {
        let tmp = std::env::temp_dir().join(format!(
            "photocraft_companion_log_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);

        let (log_path, mut file) = open_log_file(&tmp).expect("should open log file");
        assert!(log_path.ends_with("companion.log"));
        writeln!(file, "first run").unwrap();
        drop(file);

        // Write >= MAX_LOG_SIZE_BYTES to trigger rotation on next open
        std::fs::write(&log_path, vec![b'a'; MAX_LOG_SIZE_BYTES as usize]).unwrap();

        let (log_path_2, _file_2) = open_log_file(&tmp).expect("should reopen rotated log file");
        assert_eq!(log_path, log_path_2);
        assert!(log_path.with_file_name("companion.1.log").exists());
        assert_eq!(std::fs::metadata(&log_path).unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
