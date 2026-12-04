use overlay_ui::egui;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PORT_FILE_NAME: &str = "companion.instance.port";
const IPC_TIMEOUT: Duration = Duration::from_millis(250);

/// Command sent by a secondary `photocraft-companion` invocation to the running instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeCommand {
    Show,
    Manager,
}

impl WakeCommand {
    fn as_wire_line(self) -> &'static str {
        match self {
            Self::Show => "SHOW\n",
            Self::Manager => "MANAGER\n",
        }
    }
}

/// Result of attempting to acquire the single-instance lock.
pub enum SingleInstanceStatus {
    Acquired(SingleInstanceGuard),
    AlreadyRunningWoken,
}

/// RAII guard that stops the single-instance listener and removes its port file on drop.
pub struct SingleInstanceGuard {
    port_file: PathBuf,
    port: u16,
    shutdown: Arc<AtomicBool>,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        // Nudge the blocking accept() loop so the listener thread exits promptly.
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(50));

        if let Ok(raw) = fs::read_to_string(&self.port_file) {
            if raw.trim().parse::<u16>().ok() == Some(self.port) {
                let _ = fs::remove_file(&self.port_file);
            }
        }
    }
}

/// Attempt to wake an already-running instance via local IPC, or acquire the single-instance lock.
pub fn try_acquire_or_wake(
    data_dir: &Path,
    command: WakeCommand,
    restore_toolbar_flag: Arc<AtomicBool>,
    open_manager_flag: Arc<AtomicBool>,
    egui_ctx_holder: Arc<Mutex<Option<egui::Context>>>,
) -> SingleInstanceStatus {
    let port_file = data_dir.join(PORT_FILE_NAME);

    if let Some(existing_port) = read_port_file(&port_file) {
        if try_wake_existing(existing_port, command) {
            return SingleInstanceStatus::AlreadyRunningWoken;
        }
    }

    if let Err(e) = fs::create_dir_all(data_dir) {
        tracing::warn!(
            "Failed to create data_dir {} for single-instance lock: {e}",
            data_dir.display()
        );
    }

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("Failed to bind single-instance IPC listener: {e}");
            return SingleInstanceStatus::Acquired(SingleInstanceGuard {
                port_file,
                port: 0,
                shutdown: Arc::new(AtomicBool::new(true)),
            });
        }
    };

    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            tracing::warn!("Failed to query single-instance listener port: {e}");
            0
        }
    };

    if port != 0 {
        if let Err(e) = fs::write(&port_file, format!("{port}\n")) {
            tracing::warn!(
                "Failed to write single-instance port file {}: {e}",
                port_file.display()
            );
        }
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_thread = shutdown.clone();
    std::thread::Builder::new()
        .name("companion-single-instance".to_string())
        .spawn(move || {
            run_listener_loop(
                listener,
                shutdown_thread,
                restore_toolbar_flag,
                open_manager_flag,
                egui_ctx_holder,
            );
        })
        .ok();

    SingleInstanceStatus::Acquired(SingleInstanceGuard {
        port_file,
        port,
        shutdown,
    })
}

/// Block in `--daemon` mode while pumping UI/GTK events until a tray click or IPC wakeup arrives.
/// Returns `true` if the Plugins Manager should be opened upon entering the GUI.
pub fn wait_for_daemon_wakeup(
    restore_toolbar_flag: &Arc<AtomicBool>,
    open_manager_flag: &Arc<AtomicBool>,
    mut pump_events: impl FnMut(),
) -> bool {
    let restore_menu = restore_toolbar_flag.clone();
    let manager_menu = open_manager_flag.clone();
    tray_icon::menu::MenuEvent::set_event_handler(Some(
        move |event: tray_icon::menu::MenuEvent| match event.id.as_ref() {
            "tray_exit" => {
                tracing::info!("Tray exit clicked in daemon mode, terminating.");
                std::process::exit(0);
            }
            "tray_toolbar" => restore_menu.store(true, Ordering::Release),
            "tray_manager" => manager_menu.store(true, Ordering::Release),
            _ => {}
        },
    ));
    let restore_icon = restore_toolbar_flag.clone();
    tray_icon::TrayIconEvent::set_event_handler(Some(move |event: tray_icon::TrayIconEvent| {
        if let tray_icon::TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            restore_icon.store(true, Ordering::Release);
        }
    }));

    loop {
        pump_events();
        if open_manager_flag.swap(false, Ordering::AcqRel) {
            return true;
        }
        if restore_toolbar_flag.swap(false, Ordering::AcqRel) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(75));
    }
}

fn read_port_file(port_file: &Path) -> Option<u16> {
    let raw = fs::read_to_string(port_file).ok()?;
    let port = raw.trim().parse::<u16>().ok()?;
    (port != 0).then_some(port)
}

fn try_wake_existing(port: u16, command: WakeCommand) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, IPC_TIMEOUT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(IPC_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IPC_TIMEOUT));

    if stream.write_all(command.as_wire_line().as_bytes()).is_err() {
        return false;
    }
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    if reader.read_line(&mut reply).is_err() {
        return false;
    }

    reply.trim() == "OK"
}

fn run_listener_loop(
    listener: TcpListener,
    shutdown: Arc<AtomicBool>,
    restore_toolbar_flag: Arc<AtomicBool>,
    open_manager_flag: Arc<AtomicBool>,
    egui_ctx_holder: Arc<Mutex<Option<egui::Context>>>,
) {
    for stream_res in listener.incoming() {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut stream) = stream_res else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(IPC_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IPC_TIMEOUT));

        let mut line = String::new();
        {
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
        }

        let cmd = match line.trim() {
            "SHOW" => Some(WakeCommand::Show),
            "MANAGER" => Some(WakeCommand::Manager),
            _ => None,
        };

        let Some(cmd) = cmd else {
            continue;
        };

        match cmd {
            WakeCommand::Show => {
                restore_toolbar_flag.store(true, Ordering::Release);
            }
            WakeCommand::Manager => {
                open_manager_flag.store(true, Ordering::Release);
            }
        }

        let _ = stream.write_all(b"OK\n");
        let _ = stream.flush();

        if let Ok(guard) = egui_ctx_holder.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("photocraft_si_{name}_{nanos}"))
    }

    #[test]
    fn test_single_instance_acquire_wake_and_release() {
        let dir = unique_temp_dir("acquire_wake");
        let restore1 = Arc::new(AtomicBool::new(false));
        let manager1 = Arc::new(AtomicBool::new(false));
        let ctx1 = Arc::new(Mutex::new(None));

        let guard = match try_acquire_or_wake(
            &dir,
            WakeCommand::Show,
            restore1.clone(),
            manager1.clone(),
            ctx1,
        ) {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunningWoken => {
                panic!("First instance should acquire the lock")
            }
        };

        assert!(dir.join(PORT_FILE_NAME).is_file());

        let restore2 = Arc::new(AtomicBool::new(false));
        let manager2 = Arc::new(AtomicBool::new(false));
        let ctx2 = Arc::new(Mutex::new(None));
        assert!(matches!(
            try_acquire_or_wake(&dir, WakeCommand::Show, restore2, manager2, ctx2),
            SingleInstanceStatus::AlreadyRunningWoken
        ));
        assert!(restore1.load(Ordering::Acquire));
        assert!(!manager1.load(Ordering::Acquire));

        let restore3 = Arc::new(AtomicBool::new(false));
        let manager3 = Arc::new(AtomicBool::new(false));
        let ctx3 = Arc::new(Mutex::new(None));
        assert!(matches!(
            try_acquire_or_wake(&dir, WakeCommand::Manager, restore3, manager3, ctx3),
            SingleInstanceStatus::AlreadyRunningWoken
        ));
        assert!(manager1.load(Ordering::Acquire));

        drop(guard);
        assert!(!dir.join(PORT_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_single_instance_recovers_from_stale_port() {
        let dir = unique_temp_dir("stale_port");
        fs::create_dir_all(&dir).unwrap();

        // Bind and immediately drop a listener to obtain a closed port.
        let dead_port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        fs::write(dir.join(PORT_FILE_NAME), format!("{dead_port}\n")).unwrap();

        let restore = Arc::new(AtomicBool::new(false));
        let manager = Arc::new(AtomicBool::new(false));
        let ctx = Arc::new(Mutex::new(None));

        let guard = match try_acquire_or_wake(&dir, WakeCommand::Show, restore, manager, ctx) {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunningWoken => {
                panic!("Stale port must not be treated as running instance")
            }
        };

        assert_ne!(guard.port, dead_port);
        drop(guard);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_single_instance_recovers_from_foreign_port() {
        let dir = unique_temp_dir("foreign_port");
        fs::create_dir_all(&dir).unwrap();

        let foreign_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let foreign_port = foreign_listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = foreign_listener.accept() {
                let _ = stream.write_all(b"NOT_COMPANION\n");
                let _ = stream.flush();
            }
        });

        fs::write(dir.join(PORT_FILE_NAME), format!("{foreign_port}\n")).unwrap();

        let restore = Arc::new(AtomicBool::new(false));
        let manager = Arc::new(AtomicBool::new(false));
        let ctx = Arc::new(Mutex::new(None));

        let guard = match try_acquire_or_wake(&dir, WakeCommand::Show, restore, manager, ctx) {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunningWoken => {
                panic!("Foreign server must not be treated as running instance")
            }
        };

        assert_ne!(guard.port, foreign_port);
        let _ = handle.join();
        drop(guard);
        let _ = fs::remove_dir_all(&dir);
    }
}
