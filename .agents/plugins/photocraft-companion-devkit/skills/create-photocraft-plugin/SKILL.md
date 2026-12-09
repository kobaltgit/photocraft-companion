---
name: create-photocraft-plugin
description: Пошаговое создание нового автономного плагина для PhotoCraft Companion без модификации и пересборки ядра Rust (Zero-Core Hardcoding).
---

# Создание нового плагина для PhotoCraft Companion

Используйте этот сценарий при добавлении нового плагина или инструмента для PhotoCraft.
Ядро PhotoCraft Companion работает по принципу **Zero-Core Hardcoding**: любой плагин подхватывается автоматически на лету без изменения кода и пересборки программы.

## Шаг 1. Создание папки плагина
Создайте директорию в `plugins/<id_плагина>/` (например, `plugins/my_tool/`).

## Шаг 2. Создание манифеста `plugin.json`
В зависимости от типа инструмента выберите подходящий `plugin_type`:

### Вариант А: ИИ-плагин (`native_ai`)
Создайте `plugins/<id_плагина>/plugin.json`. Поддерживаются `sub_actions` (Photoshop-style выпадающие вариации), предварительные `commands` и завершающие `post_commands`:
```json
{
  "id": "ai.photocraft.plugins.my_tool",
  "name": "My Tool Name",
  "name_ru": "Мой инструмент",
  "version": "1.0.0",
  "author": "kobaltGIT",
  "description": "Описание назначения плагина",
  "description_ru": "Русское описание",
  "plugin_type": "native_ai",
  "action_id": "plugin:my_tool",
  "icon": "icon.svg",
  "input": "active_layer",
  "output_mode": "new_layer",
  "post_commands": [],
  "sub_actions": [
    {
      "id": "cutout",
      "name": "Cutout to Layer",
      "name_ru": "Вырезка на слой",
      "icon": "icon.svg",
      "post_commands": [
        {
          "command": "layer.setProps",
          "params": {
            "layer": "$source_layer",
            "visible": false
          },
          "description": "Hide source layer"
        }
      ]
    }
  ],
  "ai": {
    "task": "segmentation_mask",
    "input_size": 1024,
    "normalize": "image_net",
    "output_type": "grayscale_layer",
    "execution_provider": "auto",
    "pad_multiple": 32,
    "blend_strength": 1.0
  },
  "models": [
    {
      "role": "primary",
      "name": "model.onnx",
      "required": true,
      "size_mb": 99,
      "url": "https://huggingface.co/...",
      "sha256": "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c",
      "extra_files": [
        {
          "name": "model.onnx.data",
          "size_mb": 210,
          "url": "https://huggingface.co/...",
          "sha256": "..."
        }
      ]
    }
  ]
}
```

Доступные значения `normalize`: `"zero_to_one"`, `"centered"`, `"minus_one_to_one"`, `"raw_255"`, `"image_net"`.
Доступные значения `execution_provider`: `"auto"` (DirectML с откатом на CPU), `"cpu"`, `"direct_ml"`.
Для крупных моделей с внешним файлом весов используйте `"extra_files"` (основной и дополнительные файлы проверяются и скачиваются вместе в одной папке; `*.onnx` и `*.data` исключаются из `.pcpl` и Git).

### Вариант Б: Алгоритмический плагин (`native_algorithm`)
```json
{
  "id": "algorithm.photocraft.plugins.vector_tracer",
  "name": "Vector Tracer",
  "name_ru": "Векторизация",
  "version": "1.0.0",
  "author": "kobaltGIT",
  "description": "Алгоритмическая векторизация растра",
  "description_ru": "Преобразование в вектор без ИИ",
  "plugin_type": "native_algorithm",
  "action_id": "plugin:vector_tracer",
  "icon": "icon.svg",
  "input": "active_layer",
  "output_mode": "new_layer",
  "algorithm": {
    "task": "vector_trace",
    "mode": "spline",
    "color_mode": "color",
    "copy_clipboard": true,
    "export_file": true
  }
}
```

### Вариант В: Макрос / No-Code плагин с Workflow Engine (`no_code`)
Поддерживает динамические контекстные переменные (`$source_layer`, `$result_layer`, `$active_layer`, `$doc_width`, `$has_selection`, `$fg_color`, `$bg_color`), условия (`when`), сохранение промежуточных слоев (`save_as`) и обработку ошибок (`ignore_errors`):
```json
{
  "id": "macro.photocraft.plugins.quick_flatten",
  "name": "Quick Flatten",
  "name_ru": "Быстрое сведение",
  "version": "1.0.0",
  "author": "kobaltGIT",
  "description": "Цепочка команд PhotoCraft без ИИ",
  "description_ru": "Дублирует слой и подгоняет холст",
  "plugin_type": "no_code",
  "action_id": "plugin:quick_flatten",
  "icon": "icon.svg",
  "commands": [
    {
      "command": "layer.duplicate",
      "params": {},
      "save_as": "dup_layer",
      "description": "Duplicate source layer"
    },
    {
      "command": "image.revealAll",
      "params": {},
      "ignore_errors": true,
      "description": "Reveal canvas bounds"
    }
  ]
}
```

### Вариант Г: Интерактивный UI-виджет / Панель (`interactive_ui`)
Манифест `plugin.json` задает декларативную верстку окна (`widgets`), подписки на события IPC (`"document.selection"`, `"session.colors"`, `"active_layer.image"`) и имя скрипта Rhai:
```json
{
  "id": "ui.photocraft.plugins.color_helper",
  "name": "Color Helper",
  "name_ru": "Цветовой помощник",
  "version": "1.0.0",
  "author": "kobaltGIT",
  "description": "Интерактивная панель работы с цветом",
  "description_ru": "Палитра и диагностика контраста",
  "plugin_type": "interactive_ui",
  "action_id": "plugin:color_helper",
  "icon": "icon.svg",
  "interactive_ui": {
    "window_title": "Color Helper",
    "window_title_ru": "Цветовой помощник",
    "default_width": 320.0,
    "default_height": 420.0,
    "script": "logic.rhai",
    "ipc_subscriptions": [
      "session.colors"
    ],
    "widgets": [
      {
        "type": "color_slot",
        "id": "slot_fg",
        "label": "FG Color",
        "label_ru": "Основной цвет",
        "default_hex": "#2563eb",
        "selectable": true,
        "target_binding": "edit_target"
      },
      {
        "type": "slider",
        "id": "red",
        "label": "Red",
        "label_ru": "Красный",
        "min": 0.0,
        "max": 255.0,
        "step": 1.0,
        "default": 37.0
      }
    ]
  }
}
```
Рядом создается скрипт `plugins/<id_плагина>/logic.rhai` с хуками `on_state_changed(state)`, `on_session_colors(fg_hex, bg_hex, state)`, `on_selection_state(has_selection, bounds, state)` и `on_revision(revision, state)`.

Для неразрушающего стека операций доступен виджет `modifier_stack` с шевронами перестановки шагов и автосохранением порядка.

### Вариант Д: Скриптовый ИИ/CV-пайплайн (`script`)
Многошаговые локальные пайплайны на Rhai через поле `"entrypoint"` с нативными Rust-хендлами (`source_img()`, `selection_mask()`, `has_selection()`, `mask_value_at()`, `sub_action()`, `params()`, `has_model(role)`, `ai_run_tensors(role, img_h, opts)`, `ai_run_image(role, img_h, opts)`, `reflect_pad()`, `crop_img()`, `decode_anchors()`, `solve_affine()`, `invert_affine()`, `warp_affine()`, `match_color()`, `blend_affine()`, `set_output_img()`):
```json
{
  "id": "script.photocraft.plugins.multi_stage",
  "name": "Multi-Stage Pipeline",
  "name_ru": "Многошаговый конвейер",
  "version": "1.0.0",
  "author": "kobaltGIT",
  "description": "Multi-stage AI and CV workflow",
  "plugin_type": "script",
  "entrypoint": "pipeline.rhai",
  "icon": "icon.svg",
  "models": [
    {
      "role": "primary",
      "name": "model.onnx",
      "required": true,
      "size_mb": 120,
      "url": "https://huggingface.co/...",
      "sha256": "..."
    }
  ]
}
```
Если плагин типа `"script"` также использует панель `interactive_ui`, вызов фонового скрипта из UI выполняется через `execute_command("script.execute", #{ plugin_id: "...", sub_action_id: (), params: #{} })`. Для таких плагинов с секцией `models` в `README.md` также обязательны ссылки на веса моделей.

### Интернационализация (i18n): словарь `locales` и канонические параметры
1. **Словарь `locales` в `plugin.json`:**
   Для перевода названия и описания на другие языки (de, fr, es, ja, zh-hans и т.д.) используйте секцию `locales`:
   ```json
   "locales": {
     "de": { "name": "...", "description": "..." },
     "fr": { "name": "...", "description": "..." },
     "ja": { "name": "...", "description": "..." }
   }
   ```
   В `sub_actions` вариации также поддерживают `"locales": { "de": { "name": "..." } }`.
2. **Канонические параметры команд (Smart Parameter Retry):**
   Всегда указывайте команды и параметры на английском языке (`"blend": "Soft Light"`, `"channel": "transparency"`).
   Движок Компаньона автоматически определит язык PhotoCraft и, если локализованный редактор отклонит каноническую команду, на лету переведет параметр и повторит выполнение без ошибки.

## Шаг 3. Векторная иконка и веса модели
1. Создайте адаптивную векторную иконку `icon.svg` (`viewBox="0 0 24 24"`, `stroke="currentColor"`).
2. Веса моделей (`*.onnx`, `*.onnx.data`, `*.data`) никогда не коммитятся в Git (строго в `.gitignore`) и не пакуются в `.pcpl`. Проверьте доступность `url` и SHA-256 в `models` и `extra_files`.

## Шаг 4. Обязательное создание `README.md` плагина (Mandatory)
Каждый плагин **обязан** содержать `plugins/<id_плагина>/README.md` со следующей структурой:

```markdown
# <Название Плагина>

[![Plugin: <Название>](https://img.shields.io/badge/Plugin-<Название>-blue.svg)](plugin.json)
[![Model: <Модель>](https://img.shields.io/badge/Model-<Модель>-purple.svg)](<Ссылка на модель>)
[![Type: Native AI](https://img.shields.io/badge/Type-Native_AI_(ONNX)-green.svg)](plugin.json)

**English:**
<Краткое и точное описание плагина, что он делает и на базе какой модели/алгоритма работает.>

### Use Cases:
- **<Сценарий 1>:** <Пошаговое применение в PhotoCraft, слои, эффекты, назначение.>
- **<Сценарий 2>:** <Применение в дизайне/ретуши.>

---

**Русский:**
<Русскоязычное подробное описание назначения плагина и алгоритма.>

### Практическое применение:
- **<Сценарий 1>:** <Пошаговое описание использования в PhotoCraft, как комбинировать с инструментами редактора.>
- **<Сценарий 2>:** <Второй пример практической пользы.>
```

## Шаг 5. Локальная валидация и упаковка
```powershell
cargo run --package plugin_validator -j 1 -- --validate plugins --build-registry --package-plugins --update-readme README.md --update-readme README.ru.md
```

## Шаг 6. Завершение и коммит
Закоммитьте манифест `plugin.json`, иконку `icon.svg`, документацию `README.md` и ОБНОВЛЕННЫЕ каталоги `README.md` / `README.ru.md` вместе, чтобы избежать конфликтов с GitHub Actions.
Код ядра приложения при этом **НЕ ТРОГАЕТСЯ**.
