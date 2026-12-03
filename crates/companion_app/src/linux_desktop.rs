#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

/// Ensure a user-local `.desktop` entry and `.svg` icon exist on Linux when running a portable build.
///
/// If `/usr/share/applications/photocraft-companion.desktop` is already installed (e.g. via `.deb`),
/// this is a no-op so system-wide packaging takes precedence.
#[cfg(target_os = "linux")]
pub fn ensure_user_desktop_entry() {
    let system_desktop = PathBuf::from("/usr/share/applications/photocraft-companion.desktop");
    if system_desktop.exists() {
        return;
    }

    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return;
    };

    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe_path.to_string_lossy();

    let apps_dir = home.join(".local/share/applications");
    let icons_dir = home.join(".local/share/icons/hicolor/scalable/apps");

    if let Err(e) = fs::create_dir_all(&apps_dir) {
        tracing::warn!("Failed to create {}: {e}", apps_dir.display());
        return;
    }
    if let Err(e) = fs::create_dir_all(&icons_dir) {
        tracing::warn!("Failed to create {}: {e}", icons_dir.display());
        return;
    }

    let icon_path = icons_dir.join("photocraft-companion.svg");
    if let Err(e) = fs::write(&icon_path, overlay_ui::APP_ICON_SVG) {
        tracing::warn!("Failed to write {}: {e}", icon_path.display());
    }

    let desktop_content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=PhotoCraft Companion\n\
         GenericName=PhotoCraft Plugin System & Floating Toolstrip\n\
         Comment=Cross-platform companion app for PhotoCraft graphics editor\n\
         Exec={exe_str}\n\
         Icon=photocraft-companion\n\
         Terminal=false\n\
         Categories=Graphics;2DGraphics;RasterGraphics;Photography;\n\
         StartupNotify=true\n\
         StartupWMClass=photocraft-companion\n\
         Actions=Manager;Daemon;\n\
         \n\
         [Desktop Action Manager]\n\
         Name=Plugin Manager\n\
         Exec={exe_str} --manager\n\
         \n\
         [Desktop Action Daemon]\n\
         Name=Start in System Tray\n\
         Exec={exe_str} --daemon\n"
    );

    let desktop_path = apps_dir.join("photocraft-companion.desktop");
    if let Err(e) = fs::write(&desktop_path, desktop_content) {
        tracing::warn!("Failed to write {}: {e}", desktop_path.display());
    }
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_user_desktop_entry() {}

/// Pump pending GTK events on the main thread so `libappindicator3` / `tray-icon` stays responsive.
#[cfg(target_os = "linux")]
pub fn pump_gtk_events() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn pump_gtk_events() {}
