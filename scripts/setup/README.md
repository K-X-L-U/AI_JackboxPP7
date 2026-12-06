# Setup scripts

Скрипты подготовки окружения. Пока запускаются вручную.

Порядок:

1. `uv python install 3.12`
2. `uv venv .venv --python 3.12`
3. `uv pip install --python .venv\Scripts\python.exe frida frida-tools websockets aiohttp httpx soundfile numpy pyyaml rich pytest python-dotenv`
4. `cargo check`
5. Скопировать игру в `C:\Games\The Jackbox Party Pack 7 - RU`.
6. Сделать бэкап `games\Quiplash3\content`.
7. Разместить llama.cpp Vulkan, Piper и ffmpeg в `C:\Users\nikit\AppData\Local\ai-jackbox\tools`. Относительно `tools` путь к Piper — `piper/piper/piper.exe`, к модели — `piper/voices/ru_RU-ruslan-medium.onnx`.
8. Скачать Qwen2.5-7B-Instruct Q4_K_M в `C:\Users\nikit\AppData\Local\ai-jackbox\models`.
9. Из корня проекта запустить `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\setup\verify.ps1`. Результаты занести в [журнал спайка](../../docs/spike-results.md).
