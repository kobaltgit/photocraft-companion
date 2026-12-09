# Руководство разработчика плагинов PhotoCraft (Plugin Development Guide)

Добро пожаловать в экосистему расширений графического редактора **PhotoCraft**!

PhotoCraft Companion предоставляет мощный механизм создания и распространения плагинов пяти основных категорий:
1. **No-Code Macro (`no_code`)**: декларативные цепочки команд PhotoCraft с поддержкой движка рабочих процессов (**Workflow Engine**), переменных контекста и условий без компиляции;
2. **Native AI (`native_ai`)**: локальный инференс нейросетей ONNX (DirectML с автоматическим CPU fallback, кэшированием сессий GPU и адаптивным тайлингом), поддержкой предварительных и пост-команд, а также суб-инструментов (**Sub-Actions**);
3. **Native Algorithm (`native_algorithm`)**: скомпилированные высокопроизводительные алгоритмы (векторизация, геометрия) с прямым возвратом результата в холст, буфер обмена и экспортные файлы;
4. **Interactive UI (`interactive_ui`)**: плавающие панели инструментов, палитры и ассистенты в отдельных окнах (Multi-Viewport) на базе декларативных виджетов и безопасного скриптового рантайма Rhai с двунаправленной синхронизацией с PhotoCraft (`session.colors`, `document.selection`, `document.revision`) и защитой от эхо;
5. **Script Pipeline (`script`)**: фоновые многошаговые конвейеры на языке **Rhai** (через `entrypoint`), объединяющие нативные хендлы изображений/масок/тензоров, мультимодельный инференс ONNX (`ai_run_tensors` / `ai_run_image`), CV-операции (якорные детекторы, аффинные трансформации, цветокоррекцию, блендинг) и, при необходимости, интерактивную UI-панель, запускающую фоновый скрипт через IPC `script.execute`.

Ядро компаньона построено по принципу **Zero-Core Hardcoding**: рантайм полностью нейтрален к логике плагинов и декларативно интерпретирует манифесты `plugin.json`.

---

## 1. Структура пакета плагина (`.pcpl`)

Пакет плагина `.pcpl` представляет собой стандартный архив (ZIP-контейнер) со следующей структурой:

```text
my_plugin/
├── plugin.json         # Главный декларативный манифест (обязательно)
├── icon.svg            # Авторская векторная SVG-иконка (обязательно)
├── README.md           # Описание возможностей плагина и документация (обязательно)
├── logic.rhai          # Скрипт UI-логики (для interactive_ui)
├── pipeline.rhai       # Скрипт фонового пайплайна entrypoint (для script)
└── LICENSE             # Лицензия (MIT, Apache-2.0 и т.д.)
```

> [!IMPORTANT]
> **Тяжелые модели (`*.onnx`, внешние веса `*.onnx.data` / `*.data`) СТРОГО ЗАПРЕЩЕНО включать в `.pcpl` архив и коммитить в Git!**  
> Пакет плагина должен быть легковесным (< 50 КБ). Веса моделей и их сопутствующие файлы (`extra_files`) скачиваются автоматически менеджером плагинов по прямым ссылкам `url`, указанным в секции `"models"` манифеста.

---

## 2. Требования к авторским векторным иконкам (`icon.svg`)

Для отображения кнопки вашего плагина на плавающей панели инструментов (`Toolstrip`) и в Менеджере плагинов требуется уникальная авторская векторная иконка.

1. **Формат:** Исключительно чистый векторный `.svg` (Strict SVG). Растровые изображения (`.png`, `.jpg`) не поддерживаются.
2. **Размер холста (ViewBox):** Рекомендуется стандартный размер `viewBox="0 0 24 24"` с пропорциями 1:1.
3. **Адаптивность к теме (Dark / Light):**
   * Используйте `stroke="currentColor"` или `fill="currentColor"` для основных линий и контуров.
   * Движок компаньона автоматически адаптирует `currentColor` под текущую тему оформления:
     - В темной теме (Dark Mode) отображается светлым контрастным оттенком (`#E6E6E6`).
     - В светлой теме (Light Mode) отображается темным контрастным оттенком (`#1E1E1E`).
   * Если вы используете монохромные оттенки (`#FFFFFF` или `#000000`), движок также безопасно инвертирует их для сохранения контраста.
   * Кастомные акцентные цвета (например, `#3186FF`, `#FF5555`) сохраняются неизменными.
4. **Стилистика линий:**
   * Рекомендуемая толщина обводки: `stroke-width="1.75"` или `stroke-width="2"`.
   * Закругления: `stroke-linecap="round"` и `stroke-linejoin="round"`.
   * Прозрачный фон (`fill="none"` для корневого тега `<svg>`).
5. **Запрет на внедренный растр:**
   * **СТРОГО ЗАПРЕЩЕНО** внедрять растровые изображения через base64 (`<image xlink:href="data:image/png;base64,...">`).

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="12" cy="12" r="9"/>
  <path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor"/>
</svg>
```

---

## 3. Манифест плагина (`plugin.json`)

Манифест определяет тип плагина, его метаданные, входные данные, цепочки команд, конфигурацию ИИ или алгоритмов, суб-инструменты и способ возврата результата в холст PhotoCraft.

### 3.1. No-Code Macro плагин (`plugin_type: "no_code"`)
Декларативная цепочка команд PhotoCraft с поддержкой движка рабочих процессов (**Workflow Engine**). Для плагинов типа `no_code` массив `commands` является телом плагина и исполняется ровно один раз:

```json
{
  "id": "macro.photocraft.plugins.black_and_white",
  "name": "B&W Film Pop (No-Code)",
  "name_ru": "Черно-белое кино (No-Code)",
  "version": "1.0.0",
  "description": "Duplicates active layer, converts to grayscale with auto-contrast adjustment.",
  "author": "kobaltGIT",
  "plugin_type": "no_code",
  "icon": "icon.svg",
  "commands": [
    {
      "command": "layer.duplicate",
      "params": {},
      "save_as": "monochrome_layer",
      "description": "Duplicate source layer"
    },
    {
      "command": "image.adjustments.desaturate",
      "params": {},
      "description": "Desaturate layer pixels"
    }
  ]
}
```

### 3.2. Native AI плагин (`plugin_type: "native_ai"`)
Локальный запуск нейросетей через встроенный в ядро ONNX Runtime (DirectML с автоматическим fallback на CPU, кэшированием сессий GPU и адаптивным тайлингом). Поддерживает предварительные команды (`commands`), суб-инструменты в стиле Photoshop (`sub_actions`) и завершающие команды (`post_commands`):

```json
{
  "id": "ai.photocraft.plugins.remove_bg",
  "name": "AI Remove Background (RMBG-1.4)",
  "name_ru": "Удаление фона ИИ (RMBG-1.4)",
  "version": "1.1.0",
  "description": "High-fidelity neural background removal for PhotoCraft using Bria AI RMBG-1.4 model via local ONNX Runtime.",
  "author": "kobaltGIT",
  "plugin_type": "native_ai",
  "action_id": "plugin:remove_bg",
  "icon": "icon.svg",
  "input": "active_layer",
  "output_mode": "new_layer",
  "post_commands": [],
  "sub_actions": [
    {
      "id": "cutout",
      "name": "Remove Background (Cutout)",
      "name_ru": "Удаление фона (Вырезка)",
      "icon": "icon.svg",
      "post_commands": [
        {
          "command": "layer.setProps",
          "params": {
            "layer": "$source_layer",
            "visible": false
          },
          "description": "Hide source layer to avoid visual duplicate"
        }
      ]
    },
    {
      "id": "mask",
      "name": "Create Layer Mask",
      "name_ru": "Создать маску слоя",
      "icon": "icon_mask.svg",
      "post_commands": [
        {
          "command": "select.loadSelection",
          "params": {
            "channel": "transparency",
            "layer": "$result_layer"
          },
          "description": "Load alpha channel of AI result into active selection"
        },
        {
          "command": "layer.delete",
          "params": {
            "layer": "$result_layer"
          },
          "description": "Clean up temporary AI result layer"
        },
        {
          "command": "layer.select",
          "params": {
            "layer": "$source_layer"
          },
          "description": "Switch focus back to original layer"
        },
        {
          "command": "layer.layerMask.revealSelection",
          "params": {},
          "description": "Create non-destructive layer mask on source layer"
        }
      ]
    }
  ],
  "ai": {
    "task": "segmentation_mask",
    "input_size": 1024,
    "normalize": "centered",
    "output_type": "alpha_cutout"
  },
  "models": [
    {
      "name": "rmbg-1.4.onnx",
      "required": true,
      "size_mb": 168,
      "url": "https://huggingface.co/briaai/RMBG-1.4/resolve/main/onnx/model.onnx",
      "sha256": "4733475c754d9c727ebc4c81b953d6ab1bf55eecdfca692289659341496a77d2"
    }
  ]
}
```

### 3.3. Native Algorithm плагин (`plugin_type: "native_algorithm"`)
Высокоскоростная обработка нативными скомпилированными алгоритмами (например, векторная трассировка растра в SVG через VTracer):

```json
{
  "id": "algorithm.photocraft.plugins.vectorize",
  "name": "Smart Vectorizer / SVG Trace",
  "name_ru": "Умная векторизация / SVG",
  "version": "1.0.0",
  "description": "High-fidelity vectorization and SVG tracing of raster layers with Bezier curve fitting.",
  "author": "kobaltGIT",
  "plugin_type": "native_algorithm",
  "action_id": "plugin:vectorize",
  "icon": "icon.svg",
  "input": "active_layer",
  "output_mode": "new_layer",
  "algorithm": {
    "task": "vector_trace",
    "mode": "spline",
    "color_mode": "color",
    "filter_speckle": 4,
    "corner_threshold": 60,
    "copy_clipboard": true,
    "export_file": true
  },
  "models": []
}
```

### 3.4. Interactive UI плагин (`plugin_type: "interactive_ui"`)
Интерактивные окна, ассистенты, палитры и диагностические инструменты. Позволяют строить богатый пользовательский интерфейс из декларативных виджетов в изолированных окнах Viewport и программировать реактивную логику на языке Rhai:

```json
{
  "id": "ui.photocraft.plugins.chromasense",
  "name": "ChromaSense",
  "name_ru": "ChromaSense",
  "version": "1.0.0",
  "description": "Accessibility Color Assistant for artists with color vision deficiencies",
  "author": "PhotoCraft Community",
  "plugin_type": "interactive_ui",
  "icon": "icon.svg",
  "commands": [],
  "interactive_ui": {
    "ipc_subscriptions": [
      "session.colors"
    ],
    "window_title": "ChromaSense A11y",
    "window_title_ru": "ChromaSense Доступность",
    "default_width": 350.0,
    "default_height": 570.0,
    "script": "logic.rhai",
    "widgets": [
      {
        "type": "color_slot",
        "id": "color_fg",
        "label": "Active Color",
        "label_ru": "Выбранный цвет",
        "default_hex": "#2563eb",
        "selectable": true,
        "target_binding": "edit_target"
      },
      {
        "type": "button",
        "id": "swap_colors",
        "label": "Swap Colors",
        "label_ru": "Поменять цвета",
        "icon": "swap"
      },
      {
        "type": "color_slot",
        "id": "color_sim",
        "label": "Vision Simulation",
        "label_ru": "Как видит зритель",
        "default_hex": "#2563eb",
        "read_only": true
      },
      {
        "type": "color_slot",
        "id": "color_bg",
        "label": "Background",
        "label_ru": "Цвет фона",
        "default_hex": "#ffffff",
        "selectable": true,
        "target_binding": "edit_target"
      },
      {
        "type": "dropdown",
        "id": "vision_profile",
        "label": "Vision Profile",
        "label_ru": "Профиль зрения",
        "options": [
          "Normal Vision",
          "Deuteranopia (Green-blind)",
          "Protanopia (Red-blind)",
          "Tritanopia (Blue-blind)"
        ],
        "options_ru": [
          "Обычное зрение",
          "Дейтеранопия (зелёная слепота)",
          "Протанопия (красная слепота)",
          "Тританопия (синяя слепота)"
        ],
        "default_index": 0
      },
      {
        "type": "hue_wheel",
        "id": "compass",
        "source_color_id": "edit_target",
        "show_pointer": true
      },
      {
        "type": "banner",
        "id": "wcag_status",
        "message_binding": "collision_warning",
        "style_binding": "collision_style"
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

### 3.5. Script Pipeline плагин (`plugin_type: "script"`)
Позволяет создавать сложные многошаговые локальные ИИ- и CV-пайплайны (например, двухэтапную детекцию по опорным точкам, аффинное выравнивание, повторный инференс и бесшовное сведение) целиком на языке Rhai через поле `entrypoint`. Тяжёлые буферы остаются в памяти нативного Rust, а скрипт оперирует лёгкими числовыми хендлами:

```json
{
  "id": "script.photocraft.plugins.multi_stage",
  "name": "Multi-Stage AI Pipeline",
  "name_ru": "Многошаговый ИИ-конвейер",
  "version": "1.0.0",
  "description": "Two-stage neural detector and affine refinement pipeline.",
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
      "role": "refiner",
      "name": "refiner.onnx",
      "required": false,
      "size_mb": 200,
      "url": "https://huggingface.co/...",
      "sha256": "...",
      "extra_files": [
        {
          "name": "refiner.onnx.data",
          "size_mb": 420,
          "url": "https://huggingface.co/...",
          "sha256": "..."
        }
      ]
    }
  ]
}
```

Плагин типа `"script"` также может объявлять блок `"interactive_ui"` (панель настроек с виджетами) и запускать свой фоновый `entrypoint` из UI-скрипта через IPC-команду:
```rhai
execute_command("script.execute", #{
    plugin_id: "script.photocraft.plugins.multi_stage",
    sub_action_id: (),
    params: #{ strength: state["strength"] }
});
```

### 3.6. Интернационализация метаданных и параметров команд (i18n)

PhotoCraft Companion поддерживает автоматическое определение активного языка PhotoCraft (среди всех 22 языков стандарта BCP 47) и динамическую адаптацию плагинов на лету.

#### А. Мультиязычные метаданные плагина (`locales`):
Для локализации имени и описания плагина в Companion Manager и Toolstrip добавьте словарь `locales`. Также поддерживаются поля обратной совместимости `name_ru` и `description_ru`:

```json
{
  "id": "macro.photocraft.plugins.dodge_and_burn",
  "name": "Pro Dodge & Burn (50% Gray)",
  "name_ru": "Pro Dodge & Burn (50% Серый)",
  "description": "Creates a non-destructive 50% Gray Soft Light layer...",
  "description_ru": "Создает недеструктивный слой 50% серого...",
  "locales": {
    "de": {
      "name": "Pro Dodge & Burn (50% Grau)",
      "description": "Erstellt eine zerstörungsfreie 50% Grau Weiches Licht-Ebene..."
    },
    "fr": {
      "name": "Pro Dodge & Burn (Gris 50%)",
      "description": "Crée un calque non destructif Gris 50% en Lumière tamisée..."
    },
    "ja": {
      "name": "プロ Dodge & Burn (50% グレー)",
      "description": "プロの輪郭強調のための..."
    },
    "zh-hans": {
      "name": "专业双曲线加深减淡 (50% 中性灰)",
      "description": "创建非破坏性50%柔光中性灰图层..."
    }
  }
}
```

Для вариаций и суб-действий (`sub_actions`) секция `locales` также поддерживается:
```json
"sub_actions": [
  {
    "id": "mask",
    "name": "Create Layer Mask",
    "name_ru": "Создать маску слоя",
    "locales": {
      "de": { "name": "Ebenenmaske erstellen" },
      "fr": { "name": "Créer un masque de fusion" },
      "ja": { "name": "レイヤーマスクを作成" }
    }
  }
]
```

#### Б. Канонические параметры и Smart Parameter Retry:
* **Золотое правило:** Всегда объявляйте команды и строковые параметры на **каноническом английском языке** (например `"blend": "Soft Light"`, `"channel": "transparency"`).
* **Умный повтор (Smart Parameter Retry):** PhotoCraft в некоторых языковых локалях (например, немецкой или французской) ожидает переведённые имена параметров (например `"Weiches Licht"` вместо `"Soft Light"`). Движок Companion автоматически:
  1. Сначала отправляет каноническую команду (`"Soft Light"`).
  2. Если PhotoCraft отвечает успехом — продолжается пайплайн.
  3. Если PhotoCraft отклоняет команду с ошибкой параметра — движок переводит значение на активный язык PhotoCraft (все 22 официальных языка PhotoCraft) и бесшовно повторяет команду.
  Разработчику плагина не нужно писать отдельные ветвления под разные языки PhotoCraft!

---

## 4. Движок рабочих процессов (Workflow Engine)

PhotoCraft Companion оснащен декларативным движком рабочих процессов (**Workflow Engine**), который позволяет создавать сложные многошаговые сценарии без компиляции Rust-кода.

### 4.1. Контекстные переменные рантайма

При выполнении шагов в `commands` и `post_commands` движок автоматически интерполирует системные и пользовательские переменные:

| Переменная | Тип | Описание |
| :--- | :--- | :--- |
| **`$source_layer`** | целое число (`u64`) | ID исходного слоя, на котором был запущен плагин. |
| **`$result_layer`** | целое число (`u64`) | ID нового созданного слоя (слой с результатом работы ИИ или алгоритма). |
| **`$active_layer`** | целое число (`u64`) | ID текущего активного слоя в документе PhotoCraft. |
| **`$doc_width`** | целое число (`u32`) | Ширина активного холста в пикселях. |
| **`$doc_height`** | целое число (`u32`) | Высота активного холста в пикселях. |
| **`$has_selection`** | булево (`bool`) | Флаг наличия активного выделения (`true` / `false`). |
| **`$fg_color`** | строка | Текущий шестнадцатеричный цвет переднего плана (например, `"#2563eb"`). |
| **`$bg_color`** | строка | Текущий шестнадцатеричный цвет фона (например, `"#ffffff"`). |
| **`$имя_переменной`** | произвольный | Пользовательская переменная, сохраненная шагом с параметром `save_as`. |

Переменные можно подставлять как отдельные значения в JSON:
```json
"params": {
  "layer": "$source_layer",
  "visible": false
}
```
А также интерполировать внутрь текстовых строк с помощью шаблона `{{...}}`:
```json
"params": {
  "name": "Layer copy of {{$source_layer}} ({{$doc_width}}x{{$doc_height}})"
}
```

### 4.2. Спецификация шага команды (`PluginCommandStep`)

Каждый шаг в массиве `commands` или `post_commands` описывается объектом:

```json
{
  "command": "layer.setProps",
  "params": {
    "layer": "$source_layer",
    "visible": false
  },
  "save_as": "updated_layer",
  "when": "$has_selection == true",
  "ignore_errors": true,
  "description": "Hide source layer non-destructively"
}
```

* **`command`** (обязательно): идентификатор команды PhotoCraft (например, `layer.duplicate`, `layer.select`, `layer.delete`, `layer.setProps`, `image.adjustments.desaturate`, `select.loadSelection`, `layer.layerMask.revealSelection`).
* **`params`** (опционально): объект аргументов, передаваемый команде. Автоматически нормализуется до `{}` при пустом значении.
* **`save_as`** (опционально): имя переменной, в которую будет сохранен ID созданного или возвращенного слоя для использования в последующих шагах (`$updated_layer`).
* **`when`** (опционально): строковое логическое условие выполнения шага. Если условие ложно, шаг безопасно пропускается.
* **`ignore_errors`** (опционально, по умолчанию `false`): если `true`, ошибка выполнения команды не прерывает пайплайн (полезно для шагов вроде `image.revealAll` или `layer.mergeDown`, если холст уже расширен или слоев для слияния нет).
* **`script`** (опционально): строка встроенного скрипта Rhai для сложных математических вычислений на данном шаге.
* **`description`** (опционально): поясняющий текст для системного лога и отладки.

### 4.3. Разделение жизненного цикла (Pre vs Post vs No-Code)

1. **Плагины `no_code`:**
   Массив `commands` является **телом самого плагина** и выполняется ровно один раз через `plugin.execute()`. Диспетчер ядра гарантирует защиту от дублирования слоев (BUG-074).
2. **Плагины `native_ai` и `native_algorithm`:**
   * Шаги в `commands` выполняются **до** запуска вычислений (Pre-commands) для подготовки холста или слоев.
   * Ядро выполняет инференс нейросети или алгоритм, вставляет результат на холст и определяет `$source_layer` и `$result_layer`.
   * Шаги в `post_commands` выполняются **после** возврата результата для недеструктивного монтажа, маскирования или очистки временных слоев.

---

## 5. Вариативные суб-инструменты в стиле Photoshop (`sub_actions`)

Плагины могут предоставлять несколько альтернативных вариантов выполнения одной и той же задачи (например, как в Photoshop: вырезка на новый слой vs создание маски слоя, или различные пресеты апскейла).

### 5.1. Декларация суб-инструментов в `plugin.json`

```json
"sub_actions": [
  {
    "id": "cutout",
    "name": "Remove Background (Cutout)",
    "name_ru": "Удаление фона (Вырезка)",
    "icon": "icon.svg",
    "post_commands": [
      {
        "command": "layer.setProps",
        "params": { "layer": "$source_layer", "visible": false },
        "description": "Hide source layer"
      }
    ]
  },
  {
    "id": "mask",
    "name": "Create Layer Mask",
    "name_ru": "Создать маску слоя",
    "icon": "icon_mask.svg",
    "post_commands": [
      {
        "command": "select.loadSelection",
        "params": { "channel": "transparency", "layer": "$result_layer" }
      },
      { "command": "layer.delete", "params": { "layer": "$result_layer" } },
      { "command": "layer.select", "params": { "layer": "$source_layer" } },
      { "command": "layer.layerMask.revealSelection", "params": {} }
    ]
  }
]
```

### 5.2. Интерактивное поведение в UI

1. **Индикатор-шеврон:** Если плагин декларирует массив `sub_actions`, в правом нижнем углу кнопки инструмента в Toolstrip автоматически рисуется векторный шеврон.
2. **Выпадающее меню (Flyout Viewport):**
   * Клик по шеврону или **долгое удержание кнопки мыши (Long-Press > 350 мс)** открывает отдельное плавающее выпадающее окно со списком всех поддействий.
   * Клик по варианту мгновенно делает его активным и сохраняет выбор в пользовательский конфиг (`active_sub_actions`).
3. **Исполнение выбранного варианта:**
   * При обычном клике по кнопке инструмента запускается именно активный суб-инструмент.
   * Диспетчер ядра подставляет в пайплайн специализированные `post_commands` выбранного суб-инструмента.

---

## 6. Спецификация декларативных виджетов (`widgets`)

Все элементы окна в `interactive_ui` объявляются в массиве `"widgets"`. Каждый виджет имеет обязательное поле `"type"`:

| Тип (`type`) | Параметры манифеста | Описание |
| :--- | :--- | :--- |
| **`color_slot`** | `id`, `label`, `label_ru`, `default_hex`, `read_only`, `selectable`, `target_binding`, `label_binding` | Интерактивная плашка цвета. Если `selectable: true`, клик по плашке переключает фокус редактирования (записывает `id` слота в ключ `target_binding`). При `read_only: true` служит для отображения цвета. Параметр `label_binding` позволяет динамически связывать подпись слота с ключом в состоянии Rhai (для реактивного перевода или изменения роли цвета на лету). |
| **`slider`** | `id`, `label`, `label_ru`, `min`, `max`, `step`, `default`, `enabled_binding` | Ползунок числового значения с плавной векторной отрисовкой. Значение автоматически доступно в состоянии по ключу `id`. При `step >= 1.0` автоматически форматируется чистыми целыми числами (`0 px`, `15 px`), при дробном шаге — с одним знаком (`1.5 px`). Параметр `enabled_binding` позволяет динамически блокировать/разблокировать ползунок по булеву флагу из состояния (например, блокировка разброса угла в монохромном режиме). |
| **`dropdown`** | `id`, `label`, `label_ru`, `options`, `options_ru`, `default_index` | Выпадающий список с поддержкой локализованных вариантов `options_ru`. Выбранный индекс хранится в `state[id]`. |
| **`toggle`** | `id`, `label`, `label_ru`, `default` | Логический переключатель-чекбокс (хранит `true`/`false`). |
| **`button`** | `id`, `label`, `label_ru`, `icon` | Кнопка действия. При клике выставляет флаг `action_<id> = true` в состоянии, доступный для обработки в скрипте. Поддерживает векторные иконки (например, `"swap"` для смены мест). |
| **`hue_wheel`** | `id`, `source_color_id`, `show_pointer`, `markers_binding`, `connect_mode_binding` | Векторный круговой цветовой спектр HSL (цветовой круг). Поддерживает динамическое связывание `source_color_id`: если указан ключ `edit_target`, круг автоматически читает hex-код текущего активного слота. Параметр `markers_binding` принимает имя ключа состояния с массивом углов в градусах `[θ1, θ2, ...]` ($0..360$) для отображения нескольких гармонических маркеров. Параметр `connect_mode_binding` задает режим векторных соединительных линий: `"polygon"` (замкнутый многоугольник), `"spokes"` (лучи к центру спектра) или `"none"` (только маркеры). |
| **`banner`** | `id`, `message_binding`, `style_binding` | Информационный баннер статуса с автопереносом длинного текста. `style_binding` принимает стили: `"info"`, `"warning"`, `"error"`, `"success"`. Текст читается из ключа состояния `message_binding`. |
| **`label`** | `text_binding` | Текстовая строка, связанная со строковым значением в состоянии плагина. |
| **`separator`** | *(без параметров)* | Тонкая визуальная горизонтальная черта для разделения логических блоков. |
| **`row`** | `items: [ WidgetNode, ... ]` | Горизонтальный контейнер для размещения нескольких виджетов в одну строку. |
| **`modifier_stack`** | `id`, `label`, `label_ru`, `allow_reordering`, `items: [ ModifierItemConfig, ... ]` | Неразрушающий стек операций с векторными кнопками изменения порядка вверх/вниз, чекбоксами активации, адаптивным автовыравниванием колонок без «лесенки» (Rule 6.1 Layout Guard) и слайдерами с дискретным форматированием. Порядок операций хранится в `state[id + "_order"]`, активность шагов — в `state[item_id + "_enabled"]`, значения — в `state[item_id + "_value"]`. Порядок автоматически сохраняется в конфигурации пользователя. |
| **`vector_pad`** | `id`, `label`, `label_ru`, `default_angle_deg`, `default_distance`, `max_distance` | Круговой векторный контроллер направления угла (0..360°) и дистанции с интерактивным видоискателем, перекрестием и градиентным лучом. Сохраняет угол в `state[id + "_angle"]` и дистанцию в `state[id + "_distance"]`. |
| **`image_preview`** | `id`, `height` | Интерактивный холст живого предпросмотра растрового движка с пропорциональным масштабированием, векторной кнопкой обновления слоя из PhotoCraft и защитой от переполнения текстурной памяти. |

---

## 7. Скриптовая логика Rhai (`logic.rhai`)

Плагины типа `interactive_ui` управляются легковесным, безопасным скриптом на языке **Rhai** (песочница без доступа к произвольным файлам ОС).

### 7.1. Хуки жизненного цикла

#### 1. `on_state_changed(state) -> state`
Вызывается ядром при любом взаимодействии пользователя с виджетами (передвижение слайдера, клик по кнопке, переключение слота, выбор пункта меню):
```rhai
fn on_state_changed(state) {
    if state["action_swap_colors"] == true {
        state["action_swap_colors"] = false;
        let temp = state["color_fg"];
        state["color_fg"] = state["color_bg"];
        state["color_bg"] = temp;
    }

    state = recalculate_diagnostics(state);

    execute_command("tools.setColors", #{
        foreground: state["color_fg"],
        background: state["color_bg"]
    });

    return state;
}
```

#### 2. `on_session_colors(fg_hex, bg_hex, state) -> state`
Вызывается автоматически, когда художник в PhotoCraft меняет цвет внешними инструментами (**Пипетка `I`**, сброс на **`D`**, инверсия на **`X`**):
```rhai
fn on_session_colors(fg_hex, bg_hex, state) {
    state["color_fg"] = fg_hex;
    state["color_bg"] = bg_hex;

    let active_hex = state[state["edit_target"]];
    let rgb = hex_to_rgb(active_hex);
    state["red"] = rgb["r"];
    state["green"] = rgb["g"];
    state["blue"] = rgb["b"];

    state = recalculate_diagnostics(state);
    return state;
}
```

#### 3. `on_selection_state(has_selection, bounds, state) -> state`
Вызывается автоматически при изменении наличия выделения или координат контура выделения в PhotoCraft (требует подписку на `"document.selection"`):
- `has_selection: bool` — активно ли выделение на холсте (`true`/`false`);
- `bounds: Array` — координаты границ выделения `[x, y, w, h]` (или `()`, если выделения нет);
- `state: Map` — реактивное состояние виджетов окна плагина.
```rhai
fn on_selection_state(has_selection, bounds, state) {
    if !has_selection {
        state["base_saved"] = false;
        state["last_bounds"] = ();
    } else {
        let prev_bounds = state["last_bounds"];
        // Если художник перевыделил контур в PhotoCraft, инвалидируем базовый слепок
        if prev_bounds != () && bounds != () && prev_bounds != bounds {
            state["base_saved"] = false;
        }
        state["last_bounds"] = bounds;
    }
    return state;
}
```

### 7.2. Встроенные нативные функции Rhai

* **Управление редактором и растровым движком:**
  - `execute_command(command, params_map)` — отправить команду в сокет PhotoCraft;
  - `execute_command(command)` — отправить команду без параметров;
  - `set_colors(fg_hex, bg_hex)` — мгновенно выставить цвет переднего плана и фона в PhotoCraft;
  - `execute_raster_process(params_map, mode)` — запустить обработку нативного 2.5D растрового движка (`raster_engine`) для субпиксельной экструзии, фаски и теней (режимы `"merged"` или `"split"`).
* **Локализация (i18n):**
  - `t("English text", "Русский текст")` — возвращает перевод в зависимости от активного языка приложения;
  - `current_language()` — возвращает `"ru"` или `"en"`.
* **Работа с цветом и математика:**
  - `rgb_to_hex(r, g, b) -> String` — конвертирует числа $0..255$ в `#rrggbb`;
  - `hex_to_rgb(hex) -> Map` — возвращает ассоциативный массив `#{ r: 255, g: 0, b: 0 }`;
  - `get_named_color(r, g, b) -> String` — возвращает художественное название оттенка из базы 152 цветов на активном языке;
  - `simulate_cvd(r, g, b, profile_idx) -> String` — колориметрическая симуляция восприятия цвета дальтоником по матрицам Бреттла-Вьено;
  - `calculate_contrast(r1, g1, b1, r2, g2, b2) -> Float` — вычисляет строгий симметричный коэффициент контрастности по стандарту W3C WCAG 2.1.

### 7.3. Архитектурные паттерны реактивности и примеры разработки

Скриптовый движок Rhai в связке с декларативными виджетами позволяет создавать богатые интерактивные плагины без перекомпиляции ядра Компаньона. Ниже приведены проверенные эталонные шаблоны реализации.

#### 7.3.1. Паттерн динамической реактивности локализации (Dynamic i18n Reactivity)
Когда пользователь меняет язык интерфейса в меню настроек Companion App, движок отправляет уведомление во все открытые плагины через вызов `on_state_changed`. Чтобы динамически сгенерированные строки интерфейса (например, в виджетах `color_slot` с `label_binding` или информационных баннерах `banner`) мгновенно переводились без необходимости двигать слайдеры, сохраняйте предыдущий язык в состоянии:

```rhai
fn on_state_changed(state) {
    let cur_lang = current_language();
    let lang_changed = false;
    if !state.contains("last_language") || state["last_language"] != cur_lang {
        state["last_language"] = cur_lang;
        lang_changed = true;
    }

    // Если изменились параметры или сменился язык приложения — обновляем локализованные строки
    if lang_changed || state["params_dirty"] == true {
        state["params_dirty"] = false;
        state = recalculate_ui_labels(state);
    }

    return state;
}

fn recalculate_ui_labels(state) {
    state["slot_base_label"] = t("Base Dominant (60%)", "Базовый доминирующий (60%)");
    state["slot_secondary_label"] = t("Secondary Harmony (30%)", "Вторичная гармония (30%)");
    state["slot_accent_label"] = t("Focal Accent (10%)", "Фокусный акцент (10%)");
    state["status_message"] = t("Ready for painting", "Готово к рисованию");
    return state;
}
```

#### 7.3.2. Паттерн подавления обратного эха (Echo Guard)
Когда плагин меняет цвет в PhotoCraft через `execute_command("tools.setColors", ...)`, графический редактор обновляет рабочий цвет кисти. Это порождает событие `session.colors`, которое возвращается в плагин через хук `on_session_colors`. Без защиты это приведет к ложным повторным расчетам и мерцанию интерфейса.

**Решение — фиксация исходящего цвета:**
```rhai
fn on_state_changed(state) {
    if state["color_changed_by_user"] == true {
        state["color_changed_by_user"] = false;
        let new_fg = state["selected_hex"];
        
        // Запоминаем отправленный цвет перед вызовом редактора
        state["last_sent_fg"] = new_fg;
        execute_command("tools.setColors", #{
            foreground: new_fg
        });
    }
    return state;
}

fn on_session_colors(fg_hex, bg_hex, state) {
    // Если цвет совпадает с только что отправленным плагином — подавляем эхо
    if state.contains("last_sent_fg") && state["last_sent_fg"] == fg_hex {
        return state;
    }

    // Внешнее изменение пользователем (например, пипетка на холсте)
    state["external_brush_color"] = fg_hex;
    state = rebuild_palette_from_brush(state);
    return state;
}
```

#### 7.3.3. Экспорт палитры в системные образцы PhotoCraft (`swatches`)
Плагин может создавать именованные группы палитр в PhotoCraft и наполнять их образцами цветов одним нажатием кнопки:

```rhai
fn export_to_swatches(group_name, colors_list) {
    // 1. Создаем именованную группу образцов в библиотеке PhotoCraft
    execute_command("swatches.newGroup", #{
        groupName: group_name
    });

    // 2. Добавляем образцы цветов в созданную группу
    for item in colors_list {
        execute_command("swatches.add", #{
            groupName: group_name,
            name: item["name"],
            color: item["hex"]
        });
    }
}
```

#### 7.3.4. Отрисовка плашек и графики на новом слое холста
Плагины могут автоматизировать рисование графических элементов на холсте PhotoCraft (например, горизонтальной или вертикальной карточки палитры, рамок или сеток), используя атомарные IPC-команды выделения и заливки:

```rhai
fn draw_palette_card_on_canvas(colors_list, is_horizontal) {
    // 1. Создаем отдельный прозрачный слой для палитры
    execute_command("layer.new.layer", #{
        name: "Harmonic Palette Swatches"
    });

    let swatch_w = 64;
    let swatch_h = 64;
    let gap = 8;
    let start_x = 40;
    let start_y = 40;

    // 2. Последовательно выделяем и заливаем прямоугольные плашки
    for i in 0..colors_list.len() {
        let x = if is_horizontal { start_x + i * (swatch_w + gap) } else { start_x };
        let y = if is_horizontal { start_y } else { start_y + i * (swatch_h + gap) };

        // Задаем прямоугольное выделение на холсте
        execute_command("select.rect", #{
            x: x,
            y: y,
            width: swatch_w,
            height: swatch_h
        });

        // Назначаем цвет переднего плана и заливаем выделенную область
        execute_command("tools.setColors", #{
            foreground: colors_list[i]
        });
        execute_command("edit.fill", #{
            contents: "foreground"
        });
    }

    // 3. Снимаем выделение после завершения отрисовки
    execute_command("select.deselect");
}
```

#### 7.3.5. Ограничения и безопасность песочницы Rhai (Rhai Sandbox Guard)
Для обеспечения абсолютной стабильности интерфейса, отзывчивости UI (60 FPS) и защиты пользовательской системы рантайм Rhai в PhotoCraft Companion работает в строго изолированной песочнице со следующими ограничениями:
1. **Квота операций:** Максимум `50 000` операций на один вызов UI-хука (`interactive_ui`) и `500 000` операций на выполнение фонового пайплайна (`script` / `entrypoint`). Запрещены бесконечные циклы `while true` без выхода.
2. **Глубина стека вызовов и выражений:** Ограничена значением `64` (`set_max_expr_depths(64, 64)`). Избегайте глубокой или неконтролируемой рекурсии.
3. **Изоляция от ОС:** Скрипты Rhai не имеют доступа к произвольным файлам ОС, процессам или переменным окружения. Взаимодействие с редактором происходит через типизированный IPC (`execute_command`), а в `script` — через безопасные числовые хендлы нативных буферов Rust.

#### 7.3.6. Стандарты адаптивной верстки окон (Rule 6.1 Layout Guard)
* **Калибровка габаритов:** Задавайте `default_width` и `default_height` в `interactive_ui` точно под размер содержимого виджетов, не допуская появления пустой полосы внизу окна.
* **Форматирование слайдеров:** Для дискретных шагов (пиксели, проценты, углы) всегда используйте `step: 1.0` — рантайм автоматически отформатирует вывод как чистое целое число (`0 px`, `30°`) и обеспечит дискретный шаг прокрутки колесика мыши $\pm 1$. Для непрерывных параметров (растушевка, контраст) используйте дробный шаг (`step: 0.1` $\rightarrow$ `1.5 px`).

---

## 8. Двунаправленная синхронизация и подписки на события (`ipc_subscriptions`)

Плагины могут подписываться на системные события редактора через массив `"ipc_subscriptions"`:
```json
"ipc_subscriptions": [
  "document.selection",
  "session.colors",
  "active_layer.image",
  "document.revision"
]
```
### Поддерживаемые топики подписки:

1. **`"document.selection"` — Двусторонняя реактивность выделения:**
   - Передает факт наличия выделения и точные координаты границ `[x, y, w, h]` в хук `on_selection_state(has_selection, bounds, state)`.
   - Позволяет плагинам мгновенно адаптироваться к изменениям контура, сделанным художником на холсте PhotoCraft (лассо, прямоугольное выделение, перемещение контура), реализуя надежный жизненный цикл и защиту от затирания данных (**Zero Data-Loss UX**).

2. **`"session.colors"` — Синхронизация палитры PhotoCraft:**
   - Передает цвета переднего плана и фона в хук `on_session_colors(fg_hex, bg_hex, state)`.
   - Задействует умный **Zero-Waste поллер** (180 мс только при открытых окнах, 0% CPU при закрытых) и **Echo Guard** (подавление обратного эхо команд для исключения мерцания и циклов).

3. **`"active_layer.image"` — Живой захват активного слоя:**
   - Асинхронно считывает растровое изображение активного слоя для отображения в виджете `image_preview` и обработки локальным растровым движком.

4. **`"document.revision"` — Реакция на правки документа:**
   - Вызывает хук `on_revision(revision, state)` при увеличении счётчика ревизии документа в PhotoCraft, позволяя обновлять превью или сбрасывать кэш в интерактивном окне только при реальном изменении холста.

### Регламент жизненного цикла интерактивных инструментов (Lifecycle Best Practices):
- **Zero Data-Loss UX для Reset:** Кнопка «Сбросить» (Reset) обязана сбрасывать только слайдеры и чекбоксы в UI панели Companion, ни при каких обстоятельствах не затирая ручной контур художника на холсте (`select.loadSelection` не вызывается). Текущий контур на холсте запекается в базу как чистая точка отсчета.
- **Commit-on-Uncheck (Bake):** Снятие чекбокса активного шага обязано обнулять его радиус и фиксировать (запекать) текущую форму холста в альфа-канале рабочей базы `__pc_companion_base_sel`.

---

## 9. Спецификация секции ИИ (`ai` / `AiPipelineConfig`), весов (`models`) и `script`-API

Для плагинов типа `native_ai` (и параметров `ai_run_image` в `script`):

* **`task`** (обязательно): тип задачи инференса:
  - `"segmentation_mask"`: вырезание объектов или создание карт глубины/нормалей (RMBG, Depth Anything);
  - `"image_to_image"`: преобразование пикселей 1:1 (шумоподавление, реставрация, стилизация);
  - `"super_resolution"`: апскейл разрешения (Real-ESRGAN);
  - `"inpainting"`: контекстное удаление объектов и генеративная заливка по выделению (LaMa).
* **`input_size`** (опционально): разрешение входа модели в пикселях (например, `518` для Depth Anything V2, `1024` для RMBG-1.4). По умолчанию `1024`.
* **`normalize`** (опционально): режим нормализации входного тензора:
  - `"zero_to_one"`: приведение диапазона к `[0.0, 1.0]`;
  - `"centered"`: центрирование `pixel / 255.0 - 0.5` (RMBG);
  - `"minus_one_to_one"`: симметричное масштабирование `(pixel / 255.0) * 2.0 - 1.0` к `[-1.0, 1.0]`;
  - `"raw_255"`: "сырые" значения `[0.0, 255.0]` (LaMa);
  - `"image_net"`: стандартизация по ImageNet `(pixel/255.0 - mean) / std` (ViT, Depth Anything V2).
* **`output_type`** (опционально): формат интерпретации выхода нейросети:
  - `"alpha_cutout"` (по умолчанию): наложение вырезанного объекта с прозрачным альфа-каналом;
  - `"grayscale_layer"`: вывод результата в виде 8-битного полутонового слоя `Rgba([d, d, d, 255])` (для карт глубины, салиентности, карт нормалей).
* **`execution_provider`** (опционально): явный выбор бэкенда инференса:
  - `"auto"` (по умолчанию): DirectML (GPU) с автоматическим откатом на CPU при ошибке;
  - `"cpu"`: принудительный инференс на CPU (полезно для моделей с операторами, несовместимыми с DirectML, например LaMa FFC);
  - `"direct_ml"`: приоритетный запрос DirectML.
* **`pad_multiple`** (опционально): отражающий паддинг (`reflect_pad_rgba`) входного изображения до кратности `multiple` перед инференсом с точной обратной обрезкой `pad * scale` после выхода модели (полезно для U-Net и трансформеров, требующих размерности кратные `8`, `32` или `64`).
* **`blend_strength`** (опционально): сила смешивания RGB-результата с исходным изображением (`0.0..=1.0`) с сохранением исходного альфа-канала.
* **`scale`** (опционально): коэффициент увеличения для `super_resolution` (например, `2` или `4`).
* **`tile_size`** и **`tile_pad`** (опционально): параметры тайлинга для обработки гигантских холстов без исчерпания видеопамяти GPU (автоматически выравниваются под `pad_multiple` при необходимости). Движок кэширует сессию DirectML/CPU на всё время обработки.

### 9.1. Контракт весов моделей (`models` и внешние веса `.onnx.data`)
Каждый элемент массива `"models"` поддерживает:
* **`role`** (рекомендуется для `script` и мультимодельных плагинов): логическая роль модели (например, `"detector"`, `"refiner"`, `"primary"`). Внутри `script` и ядра модели ищутся строго по `role`, без привязки к имени файла.
* **`name`**, **`required`**, **`size_mb`**, **`url`**, **`sha256`**: имя основного файла (только безопасное имя файла без `/`, `\`, `..`), обязательность, размер, прямая HTTPS-ссылка и SHA-256 (64 hex-символа). Если у плагина заданы только модели с `"required": false`, он считается готовым к запуску без них.
* **`extra_files`** (опционально): массив сопутствующих файлов весов (например, `model.onnx.data`) формата `{ "name", "size_mb", "url", "sha256" }`.
  - Ядро проверяет наличие основного файла и всех `extra_files` **в одной и той же директории** (`plugins/<id>/models/`, `PhotoCraftData/plugins/<id>/models/` и общих каталогах).
  - Менеджер плагинов скачивает `[main, ...extra_files]` последовательно через `.part` с проверкой SHA-256 и суммарным прогрессом.

### 9.2. Нативный Handle API для `PluginType::Script` (`entrypoint`)
В фоновом Rhai-скрипте доступны безопасные функции поверх нативных хендлов Rust:
* **Контекст и изображения:** `source_img()`, `selection_mask()`, `has_selection()`, `mask_value_at(mask_h, x, y)`, `sub_action()`, `params()`, `img_width(h)`, `img_height(h)`, `clone_img(h)`, `set_output_img(h)` (обязательно вызвать перед завершением скрипта).
* **ИИ по ролям манифеста:** `has_model(role)`, `ai_run_tensors(role, img_h, opts)` (возвращает `tensor_h`, поддерживаются `normalize`, `execution_provider`), `ai_run_image(role, img_h, opts)` (возвращает `img_h`, поддерживаются `task`, `scale`, `tile_size`, `tile_pad`, `normalize`, `execution_provider`, `pad_multiple`, `blend_strength`).
* **CV-операции:** `reflect_pad(img_h, multiple) -> #{ img, pad_left, pad_top }`, `crop_img(img_h, x, y, w, h)`, `decode_anchors(tensor_h, cfg)`, `solve_affine(src_pts, dst_pts)`, `invert_affine(m)`, `warp_affine(img_h, inv_m, w, h)`, `match_color(ref_h, target_h)`, `blend_affine(base_h, patch_h, m, strength, feather, mask_h)`.

---

## 10. Спецификация секции алгоритмов (`algorithm` / `AlgorithmConfig`)

Для плагинов типа `native_algorithm`:

* **`task`**: тип встроенного алгоритма ядра (`"vector_trace"`).
* **`mode`**: режим аппроксимации кривых (`"spline"`, `"polygon"`).
* **`color_mode`**: цветовая модель (`"color"`, `"binary"`).
* **`filter_speckle`**: фильтрация мелкого шума в пикселях (например, `4`).
* **`corner_threshold`**: угол сглаживания угловых точек (например, `60`).
* **`copy_clipboard`**: автокопирование готового SVG-кода в системный буфер обмена (для вставки в Figma / Illustrator).
* **`export_file`**: сохранение `.svg` файла во временную папку экспорта.

---

## 11. Обязательная документация плагина (`README.md`)

Каждый плагин в каталоге `plugins/<id>/` **обязан содержать файл `README.md`**. Без качественной документации плагин не принимается в экосистему и отклоняется автоматическим валидатором Definition of Done (`plugin_validator`).

> [!TIP]
> **Интерактивное отображение в Компаньоне:** Содержимое `README.md` отображается напрямую в интерфейсе **PhotoCraft Companion Manager**! В карточке плагина пользователь может нажать иконку документа и открыть стилизованное окно с переключателем языков `[ Русский | English ]` и кликабельными ссылками на веса моделей.

### Требования к `README.md`:
1. **Двуязычность:** Обязательное синхронное описание на **английском** и **русском** языках.
2. **Практические сценарии использования (Use Cases / Практическое применение):**
   * Минимум 2 конкретных примера того, как дизайнер или художник применяет результат в PhotoCraft (комбинация с фильтрами, масками, режимами наложения слоев).
3. **Ссылки на веса моделей:** Обязательно для `native_ai` и `script` (если объявлены `models`): прямые ссылки на Hugging Face / GitHub Releases для всех моделей и файлов `extra_files` (`.onnx.data`).

---

## 12. Валидация и упаковка плагина (`.pcpl`)

Для проверки плагина на соответствие стандартам экосистемы, компиляции каталога и генерации пакетов `.pcpl` запустите системный валидатор:

```powershell
cargo run --package plugin_validator -j 1 -- --validate plugins --build-registry --package-plugins --update-readme README.md --update-readme README.ru.md
```

Валидатор автоматически:
- Проверит синтаксис `plugin.json`, корректность ссылок/хешей в `models` и `extra_files` (HTTP HEAD и 64-символьный SHA-256);
- Скомпилирует Rhai-скрипты (`interactive_ui.script` и `entrypoint` для `script`-плагинов) с ограничением глубины выражений `(64, 64)`;
- Проверит чистоту векторной иконки `icon.svg` (отсутствие внедренного растра);
- Проверит структуру, двуязычность `README.md` и наличие ссылок на веса и `extra_files`;
- Упакует плагин в легковесный архив `.pcpl` в папке `dist/` (автоматически исключая `.onnx`, `.bin`, `.safetensors`, `.data`);
- Обновит общие таблицы каталога плагинов в корневых файлах проекта.
