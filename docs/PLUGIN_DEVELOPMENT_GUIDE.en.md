# PhotoCraft Plugin Development Guide

Welcome to the **PhotoCraft** extension ecosystem!

PhotoCraft Companion provides an extensible framework for creating and distributing plugins across five primary categories:
1. **No-Code Macro (`no_code`)**: Declarative chains of PhotoCraft commands powered by the **Workflow Engine**, featuring context variables, conditionals, and error handling without code compilation;
2. **Native AI (`native_ai`)**: Local ONNX neural inference (DirectML with automatic CPU fallback, warm session caching, and seamless tiling), pre-commands, Photoshop-style tool variations (**Sub-Actions**), and post-commands;
3. **Native Algorithm (`native_algorithm`)**: High-performance compiled algorithms (e.g. vector tracing, geometry) with direct canvas output, system clipboard copying, and file export;
4. **Interactive UI (`interactive_ui`)**: Dedicated Multi-Viewport floating tool palettes, assistants, and color harmony panels powered by declarative widgets and a sandboxed Rhai script engine with bidirectional canvas synchronization (`session.colors`, `document.selection`, `document.revision`) and echo suppression;
5. **Script Pipeline (`script`)**: Background multi-stage orchestrators written in **Rhai** (via `entrypoint`) that operate on native Rust handles for images, masks, tensors, ONNX inference (`ai_run_tensors` / `ai_run_image`), and CV utilities (anchor detection decoding, 2D affine alignment, color matching, feathered blending), optionally paired with an `interactive_ui` window triggering execution via IPC `script.execute`.

The companion core is built upon the **Zero-Core Hardcoding** principle: the runtime remains 100% agnostic to individual plugin semantics and declaratively interprets `plugin.json` manifests.

---

## 1. Plugin Package Structure (`.pcpl`)

A `.pcpl` package is a standard ZIP archive structured as follows:

```text
my_plugin/
├── plugin.json         # Main declarative manifest (mandatory)
├── icon.svg            # Custom vector SVG icon (mandatory)
├── README.md           # Plugin documentation and use cases (mandatory)
├── logic.rhai          # Reactive UI logic script (for interactive_ui)
├── pipeline.rhai       # Background script entrypoint (for script)
└── LICENSE             # License file (MIT, Apache-2.0, etc.)
```

> [!IMPORTANT]
> **Heavy models (`*.onnx`, external `*.onnx.data` / `*.data` weights) are STRICTLY PROHIBITED inside `.pcpl` archives and Git commits!**  
> Plugin packages must remain lightweight (< 50 KB). Primary models and companion files (`extra_files`) are downloaded automatically by the companion manager using direct `url` links declared in the `"models"` section.

---

## 2. Vector Icon Standards (`icon.svg`)

To represent your plugin on the floating **Toolstrip** and in the Plugin Manager, a clean vector icon is required.

1. **Format:** Pure Strict SVG (`.svg`). Embedded bitmaps (`.png`, `.jpg`) are rejected.
2. **ViewBox:** Standard `viewBox="0 0 24 24"` with a 1:1 aspect ratio.
3. **Theme Adaptation (Dark / Light):**
   * Use `stroke="currentColor"` or `fill="currentColor"` for primary shapes.
   * The companion UI engine automatically adapts `currentColor`:
     - Light contrast `#E6E6E6` in Dark Mode.
     - Dark contrast `#1E1E1E` in Light Mode.
   * Monochromatic shades (`#FFFFFF` or `#000000`) are also safely inverted.
   * Custom accent colors (`#3186FF`, `#FF5555`) remain preserved.
4. **Line Styles:** Recommended `stroke-width="1.75"` or `"2"`, with `stroke-linecap="round"` and `stroke-linejoin="round"`.
5. **No Raster Data:** Never embed base64 raster images (`<image xlink:href="data:image/png;base64,...">`).

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="12" cy="12" r="9"/>
  <path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor"/>
</svg>
```

---

## 3. Plugin Manifest (`plugin.json`)

The manifest specifies the plugin category, metadata, input source, execution pipelines, AI or algorithm configurations, sub-actions, and output integration mode.

### 3.1. No-Code Macro (`plugin_type: "no_code"`)
Declarative sequence of PhotoCraft commands powered by the **Workflow Engine**. For `no_code` plugins, the `commands` array represents the plugin body and executes exactly once:

```json
{
  "id": "macro.photocraft.plugins.black_and_white",
  "name": "B&W Film Pop (No-Code)",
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

### 3.2. Native AI (`plugin_type: "native_ai"`)
Local neural execution using embedded ONNX Runtime (DirectML with CPU fallback, session caching, and tile decomposition). Supports preparatory commands (`commands`), Photoshop-style tool variations (`sub_actions`), and finishing commands (`post_commands`):

```json
{
  "id": "ai.photocraft.plugins.remove_bg",
  "name": "AI Remove Background (RMBG-1.4)",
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

### 3.3. Native Algorithm (`plugin_type: "native_algorithm"`)
Native compiled routines (such as raster-to-SVG vectorization via VTracer):

```json
{
  "id": "algorithm.photocraft.plugins.vectorize",
  "name": "Smart Vectorizer / SVG Trace",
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

### 3.4. Interactive UI (`plugin_type: "interactive_ui"`)
Interactive tool windows, assistants, and palettes in dedicated Viewports with declarative UI widgets and Rhai reactive scripting:

```json
{
  "id": "ui.photocraft.plugins.chromasense",
  "name": "ChromaSense",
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

### 3.5. Script Pipeline (`plugin_type: "script"`)
Enables multi-stage local AI and computer-vision workflows (such as keypoint detection, affine alignment, secondary neural inference, and feathered compositing) directly via `"entrypoint"` using Rhai scripts backed by native Rust image/mask/tensor handles:

```json
{
  "id": "script.photocraft.plugins.multi_stage",
  "name": "Multi-Stage AI Pipeline",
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

A `"script"` plugin may also declare `"interactive_ui"` and trigger its background `entrypoint` from the UI script via IPC:
```rhai
execute_command("script.execute", #{
    plugin_id: "script.photocraft.plugins.multi_stage",
    sub_action_id: (),
    params: #{ strength: state["strength"] }
});
```

### 3.6. Metadata and Parameter Internationalization (i18n)

PhotoCraft Companion automatically detects the active PhotoCraft host language (across all 22 BCP 47 supported languages) and dynamically adapts plugins on the fly.

#### A. Multilingual Plugin Metadata (`locales`):
To localize plugin names and descriptions in Companion Manager and Toolstrip, declare a `locales` map in `plugin.json`. Backward-compatible fields `name_ru` and `description_ru` are also supported:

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

For sub-actions (`sub_actions`), the `locales` dictionary is also supported:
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

#### B. Canonical Parameters and Smart Parameter Retry:
* **The Golden Rule:** Always declare command names and parameter string values using **canonical English** (e.g. `"blend": "Soft Light"`, `"channel": "transparency"`).
* **Smart Parameter Retry Engine:** When PhotoCraft runs with localized UI (e.g. German, French, Russian), certain internal operations expect localized parameters (such as `"Weiches Licht"` instead of `"Soft Light"`). Companion's workflow runner handles this seamlessly:
  1. It first submits the canonical English command (`"Soft Light"`).
  2. If PhotoCraft accepts it, execution proceeds with zero overhead.
  3. If PhotoCraft returns a parameter rejection error, Companion translates the parameter value into the active host locale (among all 22 supported languages) and retries the command automatically.
  Plugin creators do not need to maintain language forks or conditional logic for host locales!

---

## 4. Workflow Engine & Command Pipelines

PhotoCraft Companion includes a declarative **Workflow Engine** enabling multi-step image manipulation pipelines without compiling Rust code.

### 4.1. Runtime Context Variables

During `commands` and `post_commands` execution, the engine automatically resolves context variables:

| Variable | Type | Description |
| :--- | :--- | :--- |
| **`$source_layer`** | integer (`u64`) | ID of the source layer active before the plugin executed. |
| **`$result_layer`** | integer (`u64`) | ID of the newly generated result layer (from AI or algorithm). |
| **`$active_layer`** | integer (`u64`) | ID of the currently selected layer in PhotoCraft. |
| **`$doc_width`** | integer (`u32`) | Canvas width in pixels. |
| **`$doc_height`** | integer (`u32`) | Canvas height in pixels. |
| **`$has_selection`** | boolean (`bool`) | Whether an active selection exists on the canvas. |
| **`$fg_color`** | string | Current brush foreground hex color (e.g. `"#2563eb"`). |
| **`$bg_color`** | string | Current brush background hex color (e.g. `"#ffffff"`). |
| **`$custom_var`** | any | Custom variable saved by a preceding step with `save_as`. |

Variables can be assigned directly to JSON fields:
```json
"params": {
  "layer": "$source_layer",
  "visible": false
}
```
Or interpolated into strings via `{{...}}`:
```json
"params": {
  "name": "Layer copy of {{$source_layer}} ({{$doc_width}}x{{$doc_height}})"
}
```

### 4.2. Command Step Specification (`PluginCommandStep`)

Each step in `commands` or `post_commands` is declared as an object:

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

* **`command`** (mandatory): PhotoCraft action identifier (e.g. `layer.duplicate`, `layer.select`, `layer.delete`, `layer.setProps`, `image.adjustments.desaturate`, `select.loadSelection`, `layer.layerMask.revealSelection`).
* **`params`** (optional): Arguments passed to the command. Defaults to `{}` when empty or null.
* **`save_as`** (optional): Name of the variable to store the resulting layer ID for subsequent steps (`$updated_layer`).
* **`when`** (optional): Boolean expression condition. If false, the step is safely skipped.
* **`ignore_errors`** (optional, default `false`): If `true`, step failure does not abort the workflow (useful for `image.revealAll` or `layer.mergeDown`).
* **`script`** (optional): Inline Rhai script snippet for dynamic evaluations.
* **`description`** (optional): Diagnostic note for logging and debugging.

### 4.3. Execution Lifecycle (Pre vs Post vs No-Code)

1. **`no_code` Plugins:**
   The `commands` array represents the **plugin body** and executes exactly once via `plugin.execute()`. The dispatcher guarantees zero layer duplicates (BUG-074).
2. **`native_ai` and `native_algorithm` Plugins:**
   * Steps in `commands` run **before** AI/algorithm execution (Pre-commands) to prepare the canvas.
   * The core runs inference/algorithm, pastes the result, and sets `$source_layer` and `$result_layer`.
   * Steps in `post_commands` run **after** the result is pasted for masking, compositing, or cleaning up temporary layers.

---

## 5. Photoshop-Style Tool Variations (`sub_actions`)

Plugins can offer multiple tool variations under a single Toolstrip button (e.g. Cutout vs Layer Mask).

### 5.1. Declaring Sub-Actions in `plugin.json`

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

### 5.2. User Interface Interaction

1. **Corner Chevron Indicator:** If `sub_actions` are declared, a subtle vector chevron is rendered at the bottom-right corner of the tool button.
2. **Dedicated Flyout Viewport:**
   * Clicking the chevron or **long-pressing the tool button (> 350 ms)** opens a dedicated floating flyout window displaying all sub-tool variations.
   * Clicking a variation instantly activates it and persists the choice in user settings (`active_sub_actions`).
3. **Execution Routing:**
   * Subsequent single-clicks on the tool button execute the currently selected sub-action.
   * The core dispatcher routes execution through the chosen sub-action's `post_commands`.

---

## 6. Declarative Widgets Specification (`widgets`)

In `interactive_ui`, all window controls are declared inside the `"widgets"` array:

| Widget Type (`type`) | Parameters | Description |
| :--- | :--- | :--- |
| **`color_slot`** | `id`, `label`, `label_ru`, `default_hex`, `read_only`, `selectable`, `target_binding`, `label_binding` | Interactive color swatch. If `selectable: true`, clicking selects this swatch as active target (`target_binding`). When `read_only: true`, displays non-editable results. The `label_binding` parameter enables dynamic binding of the slot label to a Rhai state key for real-time localization and dynamic role labels. |
| **`slider`** | `id`, `label`, `label_ru`, `min`, `max`, `step`, `default`, `enabled_binding` | Numeric slider with vector rendering. Value is accessible in `state[id]`. When `step >= 1.0`, numbers are formatted cleanly as integers (`0 px`, `15 px`); fractional steps format with one decimal (`1.5 px`). The `enabled_binding` parameter enables dynamic disabling (graying out) of the slider based on a boolean in state (e.g. disabling spread angle in monochromatic mode). |
| **`dropdown`** | `id`, `label`, `label_ru`, `options`, `options_ru`, `default_index` | Dropdown combobox with localized option labels. Selected index stored in `state[id]`. |
| **`toggle`** | `id`, `label`, `label_ru`, `default` | Checkbox toggle storing boolean (`true`/`false`). |
| **`button`** | `id`, `label`, `label_ru`, `icon` | Action button. When clicked, sets `action_<id> = true` in state. Supports vector icons (e.g. `"swap"`). |
| **`hue_wheel`** | `id`, `source_color_id`, `show_pointer`, `markers_binding`, `connect_mode_binding` | Vector circular HSL color wheel with pointer indicating current tone. The `markers_binding` parameter accepts a state key holding an array of angle values in degrees `[θ1, θ2, ...]` ($0..360$) to render multiple harmony nodes on the spectral ring. The `connect_mode_binding` parameter configures vector geometric connector lines: `"polygon"` (closed polygon / chords), `"spokes"` (rays from ring center), or `"none"` (markers only). |
| **`banner`** | `id`, `message_binding`, `style_binding` | Dynamic notification banner (`"info"`, `"warning"`, `"error"`, `"success"`). |
| **`label`** | `text_binding` | Text line bound to a state key. |
| **`separator`** | *(none)* | Thin visual dividing line. |
| **`row`** | `items: [ WidgetNode, ... ]` | Horizontal container layout. |
| **`modifier_stack`** | `id`, `label`, `label_ru`, `allow_reordering`, `items: [ ModifierItemConfig, ... ]` | Non-destructive modifier stack with vector up/down reorder chevrons, step toggle checkboxes, adaptive column auto-alignment without stair-stepping (Rule 6.1 Layout Guard), and discrete formatted sliders. Modifier sequence is stored in `state[id + "_order"]`, step toggles in `state[item_id + "_enabled"]`, and radii in `state[item_id + "_value"]`. Reordered state persists across sessions automatically. |
| **`vector_pad`** | `id`, `label`, `label_ru`, `default_angle_deg`, `default_distance`, `max_distance` | Circular vector angle (0..360°) and distance controller with interactive viewfinder crosshair and gradient directional beam. Stores angle in `state[id + "_angle"]` and distance in `state[id + "_distance"]`. |
| **`image_preview`** | `id`, `height` | Interactive live preview canvas rendered by the raster engine with proportional scaling, a vector refresh button to re-fetch the layer from PhotoCraft, and texture memory guard. |

---

## 7. Reactive Scripting with Rhai (`logic.rhai`)

`interactive_ui` plugins are driven by a lightweight, sandboxed script in **Rhai**.

### 7.1. Lifecycle Hooks

#### 1. `on_state_changed(state) -> state`
Fired whenever the user interacts with any widget:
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
Fired automatically when the artist changes colors in PhotoCraft using the **Eyedropper (`I`)**, default reset (**`D`**), or swap (**`X`**):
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
Fired automatically when selection presence or selection contour bounds change in PhotoCraft (requires subscription to `"document.selection"`):
- `has_selection: bool` — whether an active selection exists on the canvas (`true`/`false`);
- `bounds: Array` — selection bounding box coordinates `[x, y, w, h]` (or `()` if no selection);
- `state: Map` — reactive state of the tool window widgets.
```rhai
fn on_selection_state(has_selection, bounds, state) {
    if !has_selection {
        state["base_saved"] = false;
        state["last_bounds"] = ();
    } else {
        let prev_bounds = state["last_bounds"];
        // If the artist redrew the selection contour in PhotoCraft, invalidate cached base
        if prev_bounds != () && bounds != () && prev_bounds != bounds {
            state["base_saved"] = false;
        }
        state["last_bounds"] = bounds;
    }
    return state;
}
```

### 7.2. Built-in Native Functions

* **Editor Control & Raster Engine:**
  - `execute_command(command, params_map)` — send command to PhotoCraft socket;
  - `execute_command(command)` — send command without parameters;
  - `set_colors(fg_hex, bg_hex)` — immediately set brush foreground and background colors;
  - `execute_raster_process(params_map, mode)` — execute high-speed 2.5D extrusion, bevel and shadow generation via native `raster_engine`. Modes: `"merged"` (single flat layer) or `"split"` (layered Shadow + Extrusion + Facade).
* **Localization (i18n):**
  - `t("English text", "Русский текст")` — returns translation for the active app language;
  - `current_language()` — returns `"ru"` or `"en"`.
* **Color Processing & Math:**
  - `rgb_to_hex(r, g, b) -> String` — convert $0..255$ integers to `#rrggbb`;
  - `hex_to_rgb(hex) -> Map` — returns map `#{ r: 255, g: 0, b: 0 }`;
  - `get_named_color(r, g, b) -> String` — returns semantic shade name from a 152-color database in active language;
  - `simulate_cvd(r, g, b, profile_idx) -> String` — Brettel-Vienot LMS color-blindness simulation;
  - `calculate_contrast(r1, g1, b1, r2, g2, b2) -> Float` — W3C WCAG 2.1 symmetric luminance contrast ratio.

### 7.3. Reactive Architecture Patterns & Implementation Examples

The Rhai scripting engine combined with declarative widgets enables developers to construct advanced, responsive interactive plugins without recompiling the Companion runtime. Below are standard reference implementation patterns.

#### 7.3.1. Dynamic Localization Reactivity (Dynamic i18n Reactivity)
When the user switches the application language in Companion Preferences, the runtime dispatches an update into all open plugins via `on_state_changed`. To ensure that dynamically generated strings (such as in `color_slot` with `label_binding` or notification banners) translate immediately without waiting for slider input, track the prior language in state:

```rhai
fn on_state_changed(state) {
    let cur_lang = current_language();
    let lang_changed = false;
    if !state.contains("last_language") || state["last_language"] != cur_lang {
        state["last_language"] = cur_lang;
        lang_changed = true;
    }

    // Refresh dynamic labels if parameters changed or application language changed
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

#### 7.3.2. Echo Suppression Pattern (Echo Guard)
When a plugin modifies the active color in PhotoCraft via `execute_command("tools.setColors", ...)`, the editor updates its foreground tool color. This triggers a `session.colors` event that echoes back into the plugin through `on_session_colors`. Without suppression, this causes feedback loops, slider jitter, and redundant recalculations.

**Solution — record outgoing color:**
```rhai
fn on_state_changed(state) {
    if state["color_changed_by_user"] == true {
        state["color_changed_by_user"] = false;
        let new_fg = state["selected_hex"];
        
        // Cache the dispatched color before triggering PhotoCraft IPC
        state["last_sent_fg"] = new_fg;
        execute_command("tools.setColors", #{
            foreground: new_fg
        });
    }
    return state;
}

fn on_session_colors(fg_hex, bg_hex, state) {
    // If the incoming color matches our recently dispatched color, suppress the echo
    if state.contains("last_sent_fg") && state["last_sent_fg"] == fg_hex {
        return state;
    }

    // Genuine external change by the artist (e.g. Eyedropper on the canvas)
    state["external_brush_color"] = fg_hex;
    state = rebuild_palette_from_brush(state);
    return state;
}
```

#### 7.3.3. Exporting Palettes to PhotoCraft Swatches (`swatches`)
Plugins can create organized swatch groups in PhotoCraft and populate them with color tokens in a single click:

```rhai
fn export_to_swatches(group_name, colors_list) {
    // 1. Create a named swatch group in PhotoCraft's library
    execute_command("swatches.newGroup", #{
        groupName: group_name
    });

    // 2. Add individual swatches into the newly created group
    for item in colors_list {
        execute_command("swatches.add", #{
            groupName: group_name,
            name: item["name"],
            color: item["hex"]
        });
    }
}
```

#### 7.3.4. Drawing Swatch Cards and Graphics on a New Canvas Layer
Plugins can automate drawing graphical elements directly on the PhotoCraft canvas (such as horizontal or vertical swatch cards, layout grids, or rulers) using atomic selection and fill commands:

```rhai
fn draw_palette_card_on_canvas(colors_list, is_horizontal) {
    // 1. Create a dedicated transparent layer for the card
    execute_command("layer.new.layer", #{
        name: "Harmonic Palette Swatches"
    });

    let swatch_w = 64;
    let swatch_h = 64;
    let gap = 8;
    let start_x = 40;
    let start_y = 40;

    // 2. Sequentially select and fill rectangular swatches
    for i in 0..colors_list.len() {
        let x = if is_horizontal { start_x + i * (swatch_w + gap) } else { start_x };
        let y = if is_horizontal { start_y } else { start_y + i * (swatch_h + gap) };

        // Create rectangular selection on canvas
        execute_command("select.rect", #{
            x: x,
            y: y,
            width: swatch_w,
            height: swatch_h
        });

        // Set foreground color and fill selected area
        execute_command("tools.setColors", #{
            foreground: colors_list[i]
        });
        execute_command("edit.fill", #{
            contents: "foreground"
        });
    }

    // 3. Clear selection after drawing
    execute_command("select.deselect");
}
```

#### 7.3.5. Rhai Sandbox Guard & Security Boundaries
To maintain smooth 60 FPS UI rendering and safeguard user host environments, Rhai executes within strict isolation boundaries:
1. **Operations Quota:** Maximum `50,000` operations per `interactive_ui` hook invocation, and `500,000` operations per background `script` entrypoint run. Unbounded loops (`while true`) are aborted automatically.
2. **Expression & Call Stack Depth:** Restricted to `64` (`set_max_expr_depths(64, 64)`) to prevent stack overflow.
3. **OS Isolation:** Rhai scripts have zero access to arbitrary host files, OS processes, or environment variables. Editor side effects go through typed PhotoCraft IPC (`execute_command`), while `script` pipelines operate through safe numeric handles over native Rust buffers.

#### 7.3.6. Window Layout Standards (Rule 6.1 Layout Guard)
* **Precise Dimensions:** Define `default_width` and `default_height` inside `interactive_ui` to snugly wrap declared widgets, preventing empty black gaps at the bottom.
* **Slider Formatting:** For discrete values (pixels, percentages, angles), set `step: 1.0` — the runtime automatically formats values as pure integers (`0 px`, `30°`) with discrete $\pm 1$ mouse-wheel notches. Continuous parameters (radius, contrast) format with a single decimal (`step: 0.1` $\rightarrow$ `1.5 px`).

---

## 8. Bidirectional Sync & Event Subscriptions (`ipc_subscriptions`)

Plugins can subscribe to system editor events via `"ipc_subscriptions"`:
```json
"ipc_subscriptions": [
  "document.selection",
  "session.colors",
  "active_layer.image",
  "document.revision"
]
```
### Supported Subscription Topics:

1. **`"document.selection"` — Selection Bi-Directional Reactivity:**
   - Dispatches selection existence and exact bounding box coordinates `[x, y, w, h]` into `on_selection_state(has_selection, bounds, state)`.
   - Allows plugins to immediately adapt to contour changes made by the artist on the PhotoCraft canvas (Lasso, Marquee, moving selection), implementing a robust non-destructive lifecycle and preventing contour overwrite (**Zero Data-Loss UX**).

2. **`"session.colors"` — Live PhotoCraft Palette Sync:**
   - Dispatches active foreground and background colors into `on_session_colors(fg_hex, bg_hex, state)`.
   - Leverages a smart **Zero-Waste Poller** (180 ms only while at least one plugin window is open, 0% CPU when closed) and **Echo Guard** (suppresses echoed command events to eliminate slider flicker and feedback loops).

3. **`"active_layer.image"` — Live Active Layer Capture:**
   - Asynchronously captures the raster image of the active layer for display in the `image_preview` widget and processing by the local raster engine.

4. **`"document.revision"` — Document Mutation Reactivity:**
   - Triggers `on_revision(revision, state)` whenever the PhotoCraft document revision increments, allowing interactive tools to refresh previews or invalidate caches cleanly.

### Interactive Tool Lifecycle Standards (Lifecycle Best Practices):
- **Zero Data-Loss UX on Reset:** The *Reset* button must reset slider values and checkboxes only in the Companion UI, under no circumstances clearing or destroying the artist's live selection contour on the canvas (`select.loadSelection` is never called). The current canvas contour is committed to the working base as a clean reference point.
- **Commit-on-Uncheck (Bake):** Unchecking an active modifier step must zero its radius and commit (bake) the current altered canvas shape into the working base alpha channel `__pc_companion_base_sel`.

---

## 9. AI Pipeline Specification (`ai` / `AiPipelineConfig`), Model Weights (`models`), and `script` API

For `native_ai` plugins (and `ai_run_image` options in `script` pipelines):

* **`task`** (mandatory):
  - `"segmentation_mask"`: object cutouts, depth maps, surface normals;
  - `"image_to_image"`: pixel-to-pixel transformation (denoising, face restoration, stylization);
  - `"super_resolution"`: upscale resolution (Real-ESRGAN);
  - `"inpainting"`: object deletion and generative fill (LaMa).
* **`input_size`** (optional): model input resolution (e.g. `518` for Depth Anything V2, `1024` for RMBG-1.4). Default `1024`.
* **`normalize`** (optional):
  - `"zero_to_one"`: `[0.0, 1.0]`;
  - `"centered"`: `pixel / 255.0 - 0.5`;
  - `"minus_one_to_one"`: `(pixel / 255.0) * 2.0 - 1.0` (`[-1.0, 1.0]`);
  - `"raw_255"`: `[0.0, 255.0]`;
  - `"image_net"`: ImageNet standardization.
* **`output_type`** (optional):
  - `"alpha_cutout"` (default): transparent cutout pasted in-place;
  - `"grayscale_layer"`: 8-bit grayscale layer (depth maps, saliency).
* **`execution_provider`** (optional):
  - `"auto"` (default): DirectML GPU with automatic CPU fallback;
  - `"cpu"`: force CPU execution (recommended for models with DirectML-incompatible ops such as LaMa FFC);
  - `"direct_ml"`: request DirectML explicitly.
* **`pad_multiple`** (optional): reflection-pad (`reflect_pad_rgba`) inputs to a multiple of `N` before inference and crop `pad * scale` back afterwards (useful for U-Net/transformer architectures requiring dimensions divisible by `8`, `32`, or `64`).
* **`blend_strength`** (optional): RGB blend factor (`0.0..=1.0`) with the source image while preserving source alpha.
* **`scale`** (optional): magnification factor for `super_resolution` (`2` or `4`).
* **`tile_size`** and **`tile_pad`** (optional): tile parameters for large canvas processing (automatically aligned to `pad_multiple` when set). The runtime caches DirectML/CPU sessions across tiles.

### 9.1. Model Weights & External `.onnx.data` Contract (`models`)
Each entry in `"models"` supports:
* **`role`** (recommended for `script` and multi-model plugins): logical role identifier (e.g. `"detector"`, `"refiner"`, `"primary"`). Models are looked up strictly by `role`, never by hardcoded filenames.
* **`name`**, **`required`**, **`size_mb`**, **`url`**, **`sha256`**: safe basename (no `/`, `\`, or `..`), requirement flag, size, HTTPS URL, and 64-char hex SHA-256 checksum. If a plugin declares only `"required": false` models, execution is permitted without them.
* **`extra_files`** (optional): companion weight files (such as `model.onnx.data`) structured as `{ "name", "size_mb", "url", "sha256" }`.
  - Resolution requires the primary file and all `extra_files` to coexist in the same directory (`plugins/<id>/models/`, `PhotoCraftData/plugins/<id>/models/`, etc.).
  - Companion Manager downloads `[main, ...extra_files]` sequentially via `.part` staging with SHA-256 verification and monotonic combined progress.

### 9.2. Native Handle API for `PluginType::Script` (`entrypoint`)
Background `entrypoint` Rhai scripts expose safe native handles without passing raw pixel arrays into Rhai:
* **Context & Buffers:** `source_img()`, `selection_mask()`, `has_selection()`, `mask_value_at(mask_h, x, y)`, `sub_action()`, `params()`, `img_width(h)`, `img_height(h)`, `clone_img(h)`, `set_output_img(h)` (must be called before returning).
* **Role-Based AI:** `has_model(role)`, `ai_run_tensors(role, img_h, opts)` (returns `tensor_h`; accepts `normalize`, `execution_provider`), `ai_run_image(role, img_h, opts)` (returns `img_h`; accepts `task`, `scale`, `tile_size`, `tile_pad`, `normalize`, `execution_provider`, `pad_multiple`, `blend_strength`).
* **Native CV Primitives:** `reflect_pad(img_h, multiple) -> #{ img, pad_left, pad_top }`, `crop_img(img_h, x, y, w, h)`, `decode_anchors(tensor_h, cfg)`, `solve_affine(src_pts, dst_pts)`, `invert_affine(m)`, `warp_affine(img_h, inv_m, w, h)`, `match_color(ref_h, target_h)`, `blend_affine(base_h, patch_h, m, strength, feather, mask_h)`.

---

## 10. Algorithm Specification (`algorithm` / `AlgorithmConfig`)

For `native_algorithm` plugins:

* **`task`**: core algorithm (`"vector_trace"`).
* **`mode`**: curve fitting (`"spline"`, `"polygon"`).
* **`color_mode`**: color model (`"color"`, `"binary"`).
* **`filter_speckle`**: speckle filter size in pixels (e.g. `4`).
* **`corner_threshold`**: corner smoothing angle in degrees (e.g. `60`).
* **`copy_clipboard`**: auto-copy clean SVG to clipboard.
* **`export_file`**: save standalone `.svg` to export directory.

---

## 11. Mandatory Plugin Documentation (`README.md`)

Every plugin directory in `plugins/<id>/` **must contain a `README.md`**.

> [!TIP]
> **In-App Display:** Plugin `README.md` files are displayed directly inside the **PhotoCraft Companion Manager**! Users can view documentation with a language toggle `[ Russian | English ]` and clickable model weight links.

### `README.md` Requirements:
1. **Bilingual:** Synchronous English and Russian sections.
2. **Practical Use Cases:** At least 2 practical workflows in PhotoCraft.
3. **Weight Links:** Mandatory for `native_ai` and `script` plugins declaring `models`: direct Hugging Face / GitHub Releases links for primary weights and any `extra_files` (`.onnx.data`).

---

## 12. Validation and Packaging (`.pcpl`)

To validate plugins and package `.pcpl` archives:

```powershell
cargo run --package plugin_validator -j 1 -- --validate plugins --build-registry --package-plugins --update-readme README.md --update-readme README.ru.md
```

The validator automatically:
- Validates `plugin.json` syntax, mandatory fields, `models`, and `extra_files` URLs/SHA-256 hashes;
- Compiles Rhai scripts (`interactive_ui.script` and `entrypoint` for `script` plugins) with depth limit `(64, 64)`;
- Verifies pure vector `icon.svg` compliance;
- Verifies bilingual `README.md` structure and weight/auxiliary links;
- Compiles lightweight `.pcpl` packages into `dist/` (excluding `.onnx`, `.bin`, `.safetensors`, `.data`);
- Synchronizes plugin catalog tables in `README.md` and `README.ru.md`.
