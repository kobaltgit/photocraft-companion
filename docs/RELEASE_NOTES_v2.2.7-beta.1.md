# PhotoCraft Companion v2.2.7-beta.1 (Pre-release)

[![GitHub Release](https://img.shields.io/badge/Release-v2.2.7--beta.1-orange.svg?style=flat-square)](https://github.com/kobaltgit/photocraft-companion/releases/tag/v2.2.7-beta.1)
[![License](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-blue.svg?style=flat-square)](LICENSE)

> [!NOTE]
> **Universal AI/CV Pipelines (`PluginType::Script`), External `.onnx.data` Weights, Safe ONNX Runtime Loader for Linux/macOS, Single-Instance IPC & Native Wayland Fixes:**
> This pre-release introduces the universal `PluginType::Script` runtime with native Rust CV/AI handles, support for multi-file `.onnx` + `.onnx.data` model weights, and major Linux/macOS platform fixes (safe ONNX Runtime discovery without `SIGABRT`, bundled `libonnxruntime` packaging, single-instance IPC wakeup, Linux GTK tray pumping, and native Wayland fixes).
>
> *В этом пререлизе добавлена универсальная среда выполнения `PluginType::Script` с нативными Rust-хендлами для CV/AI, поддержка внешних весов `.onnx` + `.onnx.data`, а также крупные платформенные исправления для Linux и macOS (безопасный загрузчик ONNX Runtime без `SIGABRT`, упаковка `libonnxruntime`, Single-Instance IPC, системный трей на Linux и исправления нативного Wayland).*

---

## 🇬🇧 English: What's New in v2.2.7-beta.1

### 1. Universal AI/CV Pipelines & External `.onnx.data` Weights (`SPEC-008` / BUG-132)
* **External `.onnx.data` Companion Weights (`core_contracts`, `ai_engine`, `overlay_ui`, `plugin_validator`):**
  * Added `ModelAuxFile` and `extra_files` with safe filename validation (`is_safe_model_filename`), co-located file resolution (`resolve_model_with_aux`, `PhotoCraftData/plugins/<id>/models`), and atomic sequential downloads (`[main, ...extra_files]`) with `.part` staging, SHA-256 verification, and unified progress/speed tracking.
  * Fixed `required_models_installed()` for manifests containing only optional models (`required: false`).
  * Excluded `.data` weights from `.pcpl` packages and Git (`.gitignore`).
* **Extended AI/CV Primitives (`ai_engine`):**
  * Added `cv_ops/{mod,tensor,anchors,affine}.rs`: unified tensor normalization (`NormalizationMode::MinusOneToOne` for `[-1, 1]`), `reflect_pad_rgba`, `crop_rgba`, `blend_rgb_preserving_alpha`, multi-stride `decode_anchor_detections` with NMS, 2D affine solvers/warping/blending, and `match_color_stats`.
  * Added `run_named_tensors` with DirectML → CPU fallback, zero-dimension guards in `tiling.rs`, `pad_multiple`, and `blend_strength`.
* **`PluginType::Script` Runtime (`companion_app`):**
  * Added `script_runtime/` (`GenericScriptPlugin`, `ScriptSessionStore`, `host_api.rs`, `cv_api.rs`, `ipc.rs`) passing lightweight integer handles instead of raw pixel buffers across Rhai, plus non-blocking `script.execute` IPC dispatch with guaranteed `set_busy(false)` cleanup.
  * Added `PluginContext::params`, `#sub_action` normalization in `overlay_ui`, `PluginType::Script` badges/filters in Store UI, and updated developer guides (`PLUGIN_DEVELOPMENT_GUIDE.md` / `.en.md`, `UNIVERSAL_PLUGIN_CORE_SPECIFICATION.md`).

### 2. Linux/macOS ONNX Runtime, Single-Instance IPC & Native Wayland (`SPEC-009` / BUG-133)
* **Safe ONNX Runtime Loader & Packaging (`ai_engine/src/loader.rs`, `scripts/package_release.sh`):**
  * Extracted `onnxruntime_search_candidates()` and `find_onnxruntime_in_candidates()` checking `ORT_DYLIB_PATH`, `exe_dir`, macOS `Contents/Frameworks`, `/usr/share/photocraft-companion`, Linux system library paths (`libonnxruntime.so`, `libonnxruntime.so.1`), and `LD_LIBRARY_PATH` / `DYLD_LIBRARY_PATH` / `PATH`.
  * Removed blind `ort::init()` fallback when no library is found on disk, returning a structured `CompanionError::AiEngine` with all checked paths instead of `SIGABRT`.
  * Updated `package_release.sh` to bundle compatible `Microsoft.ML.OnnxRuntime` (`1.24.4` for `ort = "2.0.0-rc.13"`) into Linux (`.deb` / portable) and macOS (`.app` / `.dmg` / portable) packages while stripping any local `*.onnx` weights.
* **Single-Instance IPC & Linux System Tray (`companion_app`):**
  * Added local TCP IPC (`single_instance.rs`, `SHOW\n` / `MANAGER\n` → `OK\n` on `127.0.0.1:<port>`) before GTK/tray/plugin initialization, plus smooth `--daemon` → GUI wakeup transitions.
  * Added `pump_gtk_events()` (`linux_desktop.rs`) in `--daemon` and via `main_thread_tick` in `eframe::App::logic`, plus automatic `.desktop` and `.svg` registration for portable Linux builds (`StartupWMClass=photocraft-companion`).
* **Native Wayland UI Fixes (`overlay_ui`):**
  * Added `OverlayLaunchExtras` / `launch_companion_overlay_with_extras` and `.with_app_id("photocraft-companion")` across all 7 `ViewportBuilder` sites.
  * Fixed Linux minimize-to-tray (`Minimized(true)` before `Visible(false)`) and automatic state sync when restored from the KDE Taskbar (`hidden_to_tray_at`), eliminating ghost shadow windows.
  * Switched the Plugin Manager window to `ctx.show_viewport_deferred` so minimizing it on Wayland no longer stalls the main toolbar's `swap_buffers`.

---

## 🇷🇺 Русский: Что нового в версии 2.2.7-beta.1

### 1. Универсальные конвейеры ИИ/CV и внешние веса `.onnx.data` (`SPEC-008` / BUG-132)
* **Поддержка внешних весов `.onnx.data` (`core_contracts`, `ai_engine`, `overlay_ui`, `plugin_validator`):**
  * Добавлены `ModelAuxFile` и `extra_files` с проверкой безопасных имён (`is_safe_model_filename`), паритетным поиском `.onnx` + `.onnx.data` (`resolve_model_with_aux`, `PhotoCraftData/plugins/<id>/models`) и атомарной последовательной загрузкой (`[main, ...extra_files]`) через `.part` с проверкой SHA-256 и единым прогресс-баром.
  * Исправлен `required_models_installed()` для манифестов с исключительно опциональными моделями (`required: false`).
  * Веса `.data` исключены из `.pcpl`-архивов и защищены в `.gitignore`.
* **Расширенные примитивы ИИ/CV (`ai_engine`):**
  * Реализован пакет `cv_ops/{mod,tensor,anchors,affine}.rs`: нормализация `NormalizationMode::MinusOneToOne` (`[-1, 1]`), `reflect_pad_rgba`, `crop_rgba`, `blend_rgb_preserving_alpha`, декодер детекций `decode_anchor_detections` с NMS, 2D-аффинные преобразования и `match_color_stats`.
  * Добавлены `run_named_tensors` с откатом DirectML → CPU, защита от нулевых размеров в `tiling.rs`, `pad_multiple` и `blend_strength`.
* **Среда выполнения `PluginType::Script` (`companion_app`):**
  * Добавлена подсистема `script_runtime/` (`GenericScriptPlugin`, `ScriptSessionStore`, `host_api.rs`, `cv_api.rs`, `ipc.rs`) с передачей лёгких числовых хендлов вместо сырых буферов через Rhai, а также неблокирующий обработчик `script.execute` с гарантированным сбросом `set_busy(false)`.
  * Добавлены `PluginContext::params`, нормализация `#sub_action` в `overlay_ui`, бейджи/фильтры `PluginType::Script` в Store UI и актуализированы руководства разработчика плагинов (`PLUGIN_DEVELOPMENT_GUIDE.md` / `.en.md`, `UNIVERSAL_PLUGIN_CORE_SPECIFICATION.md`).

### 2. ONNX Runtime для Linux/macOS, Single-Instance IPC и нативный Wayland (`SPEC-009` / BUG-133)
* **Безопасный загрузчик ONNX Runtime и упаковка (`ai_engine/src/loader.rs`, `scripts/package_release.sh`):**
  * Выделены `onnxruntime_search_candidates()` и `find_onnxruntime_in_candidates()` с проверкой `ORT_DYLIB_PATH`, `exe_dir`, macOS `Contents/Frameworks`, `/usr/share/photocraft-companion`, системных путей Linux (`libonnxruntime.so`, `libonnxruntime.so.1`) и `LD_LIBRARY_PATH` / `DYLD_LIBRARY_PATH` / `PATH`.
  * Исключён слепой вызов `ort::init()` при отсутствии библиотеки на диске — вместо `SIGABRT` возвращается структурированная ошибка `CompanionError::AiEngine` со списком проверенных путей.
  * В `package_release.sh` добавлена упаковка совместимой библиотеки `Microsoft.ML.OnnxRuntime` (`1.24.4` для `ort = "2.0.0-rc.13"`) в пакеты Linux (`.deb` / portable) и macOS (`.app` / `.dmg` / portable) с исключением локальных весов `*.onnx`.
* **Single-Instance IPC и системный трей на Linux (`companion_app`):**
  * Добавлен локальный TCP IPC (`single_instance.rs`, `SHOW\n` / `MANAGER\n` → `OK\n` поверх `127.0.0.1:<port>`) до инициализации GTK, трея и реестра плагинов, а также пробуждение из `--daemon` в полноценный GUI.
  * Добавлена прокачка событий GTK (`pump_gtk_events()` в `linux_desktop.rs`) в `--daemon` и из `eframe::App::logic` (`main_thread_tick`), а также авторегистрация `.desktop` и `.svg` для portable-сборок на Linux (`StartupWMClass=photocraft-companion`).
* **Исправления нативного Wayland в интерфейсе (`overlay_ui`):**
  * Добавлены `OverlayLaunchExtras` / `launch_companion_overlay_with_extras` и `.with_app_id("photocraft-companion")` на всех 7 `ViewportBuilder`.
  * Исправлено сворачивание тулбара в трей на Linux (`Minimized(true)` перед `Visible(false)`) и автосинхронизация при разворачивании из панели задач KDE (`hidden_to_tray_at`), устранены «окна-тени».
  * Окно Менеджера плагинов переведено на `ctx.show_viewport_deferred` — сворачивание Менеджера на Wayland больше не блокирует тулбар.
