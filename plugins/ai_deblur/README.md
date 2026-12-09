# AI Deblur (NAFNet)

[![Plugin: AI Deblur](https://img.shields.io/badge/Plugin-AI_Deblur-blue.svg)](plugin.json)
[![Model: NAFNet](https://img.shields.io/badge/Model-NAFNet-purple.svg)](https://huggingface.co/opencv/deblurring_nafnet)
[![Type: Native AI](https://img.shields.io/badge/Type-Native_AI_(ONNX)-green.svg)](plugin.json)

**English:**
Neural image deblurring plugin for PhotoCraft powered by **NAFNet** (`deblurring_nafnet_2025may.onnx`) via local ONNX Runtime.
Restores crisp edges and fine textures from handheld camera shake, motion blur, and slight out-of-focus softness using tiled inference (`512×512`, `tile_pad: 64`, `pad_multiple: 32`) while preserving the original alpha channel. Supports one-click **Deblur In-Place** and non-destructive **Deblur to New Layer** via `sub_actions`.

### Use Cases:
- **Handheld Camera Shake Recovery:** Clean up motion blur on street, night, or low-shutter-speed photos in one click with **Deblur In-Place**.
- **Portrait & Text Sharpness Restoration:** Recover fine facial details, eyelashes, hair strands, or blurred signage and scanned text without introducing harsh halo artifacts.
- **Non-Destructive Selective Sharpening:** Run **Deblur to New Layer** and paint a layer mask in PhotoCraft to apply deblurring only to the subject while keeping natural background bokeh untouched.

### Model Weights:
- **Direct Download:** [deblurring_nafnet_2025may.onnx](https://huggingface.co/opencv/deblurring_nafnet/resolve/main/deblurring_nafnet_2025may.onnx) (88 MB)
- **Hugging Face Repository:** [opencv/deblurring_nafnet](https://huggingface.co/opencv/deblurring_nafnet)

---

**Русский:**
Плагин нейросетевого устранения смаза для PhotoCraft на базе модели **NAFNet** (`deblurring_nafnet_2025may.onnx`) через локальный ONNX Runtime.
Восстанавливает чёткие контуры и мелкие текстуры при смазе от съёмки с рук, движении объекта и лёгком расфокусе благодаря тайловому инференсу (`512×512`, `tile_pad: 64`, `pad_multiple: 32`) с сохранением исходного альфа-канала. Поддерживает быстрый режим в один клик **Устранить смаз (текущий слой)** и неразрушающий режим **Устранить смаз (новый слой)** через `sub_actions`.

### Практическое применение:
- **Спасение кадров со смазом от рук:** Устранение шевелёнки на ночных снимках и фото с длинной выдержкой в один клик через **Deblur In-Place**.
- **Восстановление резкости портретов и текста:** Возвращение чёткости чертам лица, волосам, вывескам и отсканированным документам без грубых ореолов классического Unsharp Mask.
- **Локальная резкость с маской слоя:** Запуск **Deblur to New Layer** с последующей маской в PhotoCraft позволяет вернуть резкость только главному объекту, сохранив естественное боке фона.

### Ссылки на веса модели:
- **Прямое скачивание:** [deblurring_nafnet_2025may.onnx](https://huggingface.co/opencv/deblurring_nafnet/resolve/main/deblurring_nafnet_2025may.onnx) (88 МБ)
- **Репозиторий Hugging Face:** [opencv/deblurring_nafnet](https://huggingface.co/opencv/deblurring_nafnet)
