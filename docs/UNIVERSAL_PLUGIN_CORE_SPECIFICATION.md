# Спецификация универсального ядра плагинов (Universal Plugin Core Specification)

Настоящий документ определяет техническую спецификацию универсальных форматов расширения PhotoCraft Companion: **встроенных безопасных скриптов Rhai (`PluginType::Script` — реализовано)**, а также перспективных контрактов **внешних консольных процессов (`ExternalCli`)** и **динамически загружаемых библиотек (C-ABI DynLib)**.

Документ дополняет [`docs/PLUGIN_DEVELOPMENT_GUIDE.md`](file:///d:/Projects/active/photocraft-plugins/docs/PLUGIN_DEVELOPMENT_GUIDE.md) и генеральный регламент [`docs/AGENTS_MASTER_GUIDE.md`](file:///d:/Projects/active/photocraft-plugins/docs/AGENTS_MASTER_GUIDE.md).

---

## 1. Архитектурная матрица форматов плагинов

```mermaid
flowchart TD
    subgraph Discovery ["1. Обнаружение и пакеты (Discovery & Distribution)"]
        Scanner["PluginRegistry::scan_and_load()"]
        Manifest["plugin.json (в папке plugins/ или архиве .pcpl)"]
        Manifest --> Scanner
    end

    subgraph Current ["2. Текущее ядро (Implemented)"]
        NoCode["No-Code Macro Runner (JSON-RPC)"]
        NativeAi["Native AI Runner (ONNX / DirectML / CPU)"]
        NativeAlgo["Native Algorithm Runner (VTracer / Raster)"]
        Rhai["Rhai Script Pipeline (GenericScriptPlugin + Native Handles)"]
        Scanner -->|plugin_type: no_code| NoCode
        Scanner -->|plugin_type: native_ai| NativeAi
        Scanner -->|plugin_type: native_algorithm| NativeAlgo
        Scanner -->|plugin_type: script| Rhai
    end

    subgraph UniversalFuture ["3. Перспективные расширения (Backlog Specification)"]
        Cli["External CLI Runner (Асинхронный процесс subprocess)"]
        DynLib["C-ABI DynLib Loader (libloading / .dll / .so)"]
        Scanner -.->|plugin_type: external_cli| Cli
        Scanner -.->|plugin_type: dynamic_lib| DynLib
    end

    subgraph HostBridge ["4. Единый мост PhotoCraft"]
        Ctx["PluginContext (Document, Params, SubAction, Bridge Socket 18492)"]
        NoCode --> Ctx
        NativeAi --> Ctx
        NativeAlgo --> Ctx
        Rhai --> Ctx
        Cli -.-> Ctx
        DynLib -.-> Ctx
    end
```

---

## 2. Формат 1: Встроенный скриптовый конвейер Rhai (`PluginType::Script` — Реализовано)

### 2.1. Концепция и архитектура (Handle-Based Native Runtime)
Для многошаговых локальных ИИ- и CV-сценариев без модификации и пересборки ядра Rust в `crates/companion_app/src/script_runtime/` реализован рантайм `GenericScriptPlugin`:
- **Песочница Rhai (`rhai::Engine`):** чистый безопасный Rust без доступа к произвольным файлам ОС и сети; квоты `set_max_expr_depths(64, 64)` и `set_max_operations(500_000)`.
- **Лёгкие числовые хендлы (`ScriptSessionStore`):** сырые RGBA-буферы, маски и тензоры никогда не маршалятся поэлементно в Rhai — скрипт передаёт только `i64`-хендлы, а вся математика исполняется нативно в `ai_engine::cv_ops` в фоновом потоке `tokio::task::spawn_blocking`.
- **Гибрид с UI:** плагин `plugin_type: "script"` может дополнительно объявлять секцию `interactive_ui` и запускать фоновый сценарий из UI-скрипта через IPC `execute_command("script.execute", #{ plugin_id: "...", sub_action_id: ..., params: ... })`.

### 2.2. Манифест скриптового плагина (`plugin.json`)
```json
{
  "id": "script.photocraft.multi_stage_fx",
  "name": "Multi-Stage Pipeline",
  "version": "1.0.0",
  "description": "Two-stage neural detection and affine enhancement pipeline.",
  "author": "kobaltGIT",
  "plugin_type": "script",
  "entrypoint": "pipeline.rhai",
  "icon": "icon.svg",
  "models": [
    {
      "role": "detector",
      "name": "detector.onnx",
      "required": true,
      "size_mb": 12,
      "url": "https://huggingface.co/...",
      "sha256": "..."
    },
    {
      "role": "enhancer",
      "name": "enhancer.onnx",
      "required": false,
      "size_mb": 200,
      "url": "https://huggingface.co/...",
      "sha256": "...",
      "extra_files": [
        {
          "name": "enhancer.onnx.data",
          "size_mb": 400,
          "url": "https://huggingface.co/...",
          "sha256": "..."
        }
      ]
    }
  ]
}
```

### 2.3. Пример файла скрипта (`pipeline.rhai`)
```rhai
let src = source_img();
let pad = reflect_pad(src, 32);
let out_h = if has_model("enhancer") {
    ai_run_image("enhancer", pad.img, #{
        task: "image_to_image",
        normalize: "minus_one_to_one",
        blend_strength: 0.85
    })
} else {
    clone_img(pad.img)
};
let cropped = crop_img(out_h, pad.pad_left, pad.pad_top, img_width(src), img_height(src));
set_output_img(cropped);
```

### 2.4. Зарегистрированный нативный API в `script_runtime::host_api` / `cv_api`
- **Контекст и буферы:** `source_img()`, `selection_mask()`, `has_selection()`, `mask_value_at(mask_h, x, y)`, `sub_action()`, `params()`, `img_width(h)`, `img_height(h)`, `clone_img(h)`, `set_output_img(h)`.
- **ИИ-инференс по роли:** `has_model(role)`, `ai_run_tensors(role, img_h, opts)` (возвращает `tensor_h`), `ai_run_image(role, img_h, opts)` (возвращает `img_h`).
- **Нативные CV-примитивы:** `reflect_pad(img_h, multiple)`, `crop_img(img_h, x, y, w, h)`, `decode_anchors(tensor_h, cfg)`, `solve_affine(src_pts, dst_pts)`, `invert_affine(m)`, `warp_affine(img_h, inv_m, w, h)`, `match_color(ref_h, target_h)`, `blend_affine(base_h, patch_h, m, strength, feather, mask_h)`.
- **Интеграция с холстом:** по завершении скрипта `GenericScriptPlugin` извлекает результат `take_output_image()`, разворачивает смещение слоя `bake_layer_offset_onto_canvas`, при необходимости вызывает `deselect()`, вставляет слой через `paste_image_in_place` и переименовывает его; далее выполняются `post_commands`.

---

## 3. Формат 2: Внешние консольные утилиты (`PluginType::ExternalCli`)

### 3.1. Концепция
Позволяет пользователям и разработчикам подключать любые готовые консольные утилиты (`.exe`, `.bat`, `.cmd`, `.py`, `.sh`), такие как ImageMagick (`magick.exe`), OptiPNG, ffmpeg, кастомные Python-пайплайны со Stable Diffusion или Go/C++ утилиты.

### 3.2. Манифест CLI-плагина (`plugin.json`)
```json
{
  "id": "cli.photocraft.optimize_png",
  "name": "OptiPNG Compression",
  "version": "1.0.0",
  "description": "Оптимизация активного растра через внешнюю утилиту OptiPNG.",
  "author": "kobaltGIT",
  "plugin_type": "external_cli",
  "entrypoint": "bin/optipng.exe",
  "cli_args": [
    "-o5",
    "{input_file}"
  ],
  "io_mode": "temp_file_in_place",
  "default_hotkey": "Ctrl+Alt+O",
  "icon": "film"
}
```

### 3.3. Режимы ввода-вывода (`CliIoMode`)
1. **`JsonArgs`:**
   - Параметры документа и слоя передаются в утилиту в виде аргументов командной строки (`--doc-width 1920 --doc-height 1080 --doc-name "Art"`).
2. **`StdinStdout`:**
   - Пиксели активного слоя в формате PNG/RGBA передаются в `stdin` дочернего процесса.
   - Результат считывается из `stdout` и вставляется обратно на холст через `BridgeOperations::paste_image_in_place`.
3. **`TempFileInPlace`:**
   - Компаньон сохраняет растр активного слоя во временный файл во временной папке проекта (`scratch/temp_layer.png`).
   - Путь подставляется в шаблон `{input_file}`.
   - После завершения процесса компаньон считывает обновленный файл и вставляет его обратно в активный документ.

### 3.4. Исполнение в Rust (`CliProcessRunner`)
- Использование `tokio::process::Command`.
- Подстановка шаблонов: `{doc_name}`, `{width}`, `{height}`, `{active_layer_id}`, `{input_file}`, `{output_file}`.
- Защита от зависания процесса через `tokio::time::timeout` (по умолчанию таймаут 60 секунд).
- Сбор `stdout` и `stderr`, форматирование кода завершения процесса (Exit Status Code 0 — успех, иначе возврат `CompanionError::Plugin`).

---

## 4. Формат 3: Динамически загружаемые библиотеки (`PluginType::DynamicLib`)

### 4.1. Концепция
Для разработчиков высокопроизводительных плагинов на C, C++, Rust, Zig, Go или C# (AOT), которым необходима максимальная скорость вычислений без ограничений скриптов и без необходимости пересборки основного бинарника `companion_app.exe`.
Плагин компилируется в динамическую библиотеку (`.dll` на Windows, `.so` на Linux, `.dylib` на macOS) и распространяется в виде файла или архива `.pcpl`.

### 4.2. Стабильный C-ABI контракт v1 (`photocraft_c_abi.h`)

Чтобы избежать проблем с нестабильностью vtable Rust при разных версиях компилятора, интерфейс между хостом и библиотекой строится строго по стандарту **C-ABI**:

```c
#ifndef PHOTOCRAFT_PLUGIN_ABI_H
#define PHOTOCRAFT_PLUGIN_ABI_H

#include <stdint.h>
#include <stddef.h>

#define PHOTOCRAFT_API_VERSION 1

// Контекст вызова плагина
typedef struct {
    uint32_t api_version;
    uint32_t doc_width;
    uint32_t doc_height;
    uint64_t active_layer_id;
    const char* doc_name_utf8;
    const char* plugin_dir_utf8;
    
    // Callback хоста для вызова 851 команды PhotoCraft
    int32_t (*execute_command)(
        const char* command_utf8,
        const char* params_json_utf8,
        char* out_response_json,
        size_t out_response_size
    );
} PhotoCraftContextC;

// Экспортируемая функция плагина
// Возвращает: 0 = УСПЕХ, ненулевое значение = КОД ОШИБКИ
#if defined(_WIN32)
  #define PHOTOCRAFT_EXPORT __declspec(dllexport)
#else
  #define PHOTOCRAFT_EXPORT __attribute__((visibility("default")))
#endif

PHOTOCRAFT_EXPORT int32_t photocraft_plugin_execute(
    const PhotoCraftContextC* ctx,
    char* out_message_buf,
    size_t out_message_size
);

#endif // PHOTOCRAFT_PLUGIN_ABI_H
```

### 4.3. Реализация хост-загрузчика на Rust (`DynLibRunner`)
- Загрузка библиотеки через `libloading::Library::new(dll_path)`.
- Поиск символа:
  ```rust
  let execute_fn: Symbol<unsafe extern "C" fn(*const PhotoCraftContextC, *mut c_char, usize) -> i32> = 
      lib.get(b"photocraft_plugin_execute\0")?;
  ```
- Формирование структуры `PhotoCraftContextC` с замыканием обратного вызова `execute_command`.
- Вызов внешней функции с обработкой SEH / паники и буферизацией результирующего сообщения.

---

## 5. Интеграция с пакетным менеджером `.pcpl`

Все 5 форматов плагинов (No-Code, Native AI, Rhai Script, External CLI, C-ABI DynLib) используют единый унифицированный формат пакета **`.pcpl`** (PhotoCraft Plugin Package):

```text
my_plugin.pcpl (ZIP-архив)
├── plugin.json              # Манифест с типом плагина (no_code / native_ai / script / external_cli / dynamic_lib)
├── icon.svg                 # Векторная иконка для плавающей панели инструментов
├── main.rhai                # (для script плагинов)
├── README.md                # (обязательно) Двуязычное описание, сценарии и ссылки на веса
├── tool.exe                 # (для external_cli плагинов — в перспективе)
└── plugin.dll               # (для dynamic_lib плагинов — в перспективе)
```

> Тяжёлые веса моделей (`*.onnx`, `*.onnx.data`, `*.data`) в публичные `.pcpl`-архивы **не включаются** и скачиваются Менеджером плагинов по `url` из секции `models` (в том числе в `PhotoCraftData/plugins/<id>/models/`).

При установке через Менеджер плагинов ([crates/overlay_ui/src/manager/mod.rs](file:///d:/Projects/active/photocraft-plugins/crates/overlay_ui/src/manager/mod.rs)) распаковщик `install_pcpl`:
1. Автоматически извлекает манифест, иконки и скрипты.
2. Инициализирует соответствующий раннер согласно полю `plugin_type`.
3. Добавляет кнопку на плавающую панель инструментов с мгновенным динамическим ресайзом.
