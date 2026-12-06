# AGENTS.md — ИИ-ведущий Quiplash 3

[Обзор проекта](README.md) · [Роадмап](ROADMAP.md) · [Архитектура](docs/architecture.md) · [Заметки об игре](docs/game-notes.md) · [Результаты спайка](docs/spike-results.md)

## Границы проекта

В скоупе:

- генерация, валидация и инъекция кастомных вопросов;
- побайтовое восстановление исходного контента;
- телеметрия для контекста ведущего;
- короткие комментарии к раскрытым ответам;
- локальные LLM и TTS;
- FMOD-вывод через микшер игры;
- CLI как первичный companion.

ИИ-игрок вне текущего скоупа.

- LLM и TTS работают локально.
- Обычная сетевая работа самой игры сохраняется: лобби, комнаты и ecast используют интернет.
- Данные матча обрабатываются на компьютере пользователя.

## Жёсткие решения и ограничения

- Язык: русский.
- Тон: взрослый; мат, сексуальный подтекст, чёрный юмор — можно.
- Запрещено: слары, травля реальных людей, незаконное, несовершеннолетние, доксинг.
- `FamilyFriendly=false`, `x=true`.
- Вопросы: предгенерация + `prompt.ogg` заранее.
- Комментарии: рантайм LLM + рантайм TTS.
- TTS: Piper `ru_RU-ruslan-medium`; путь согласован с фактическим окружением и `scripts/setup/verify.ps1`.
- LLM: llama.cpp Vulkan + Qwen2.5-7B-Instruct Q4_K_M, только localhost.
- Аудио: целевой вариант — FMOD master bus через микшер игры. Для первого сквозного сценария допускается отдельный аудиовыход.
- В первом MVP companion работает внутри `jackbox-cli`.
- Контекст ведущего: фаза, текущий вопрос и раскрытые ответы. Голосование и счёт добавляются позже, по необходимости.
- При смене фазы или вопроса companion отменяет просроченную реплику.
- Метрики MVP: время от игрового события до первого слышимого звука и доля просроченных реплик.
- Формат финального вопроса и кратность safety quips проверяются в живом тесте.
- Владелец операций с контентом — `jackbox-cli`. Валидация пакета выполняется до изменения файлов игры.
- Восстановление учитывает прерванную операцию и повторный запуск, идемпотентно и проверяется по контрольным суммам.
- `jackbox-launcher` отвечает за управление процессом игры и инъекцию DLL.
- Граница Windows FFI: платформенный `unsafe` — только в `jackbox-launcher` и `jackbox-hook`. `jackbox-core` остаётся безопасным и платформенно-нейтральным.
- Данные, target, модели, бэкапы и захваты — вне OneDrive.
- Не логировать секреты и токены; не отправлять данные матча в облако.

## Пути

| Что | Путь |
|---|---|
| Проект | `C:\Users\nikit\OneDrive\Desktop\Creative Concepts\AI_JackboxPP7` |
| Игра (цель) | `C:\Games\The Jackbox Party Pack 7 - RU` |
| Игра (источник) | `C:\Users\nikit\Downloads\The Jackbox Party Pack 1-8\The Jackbox Party Pack 7 - RU\The Jackbox Party Pack 7 - RU` |
| Данные | `C:\Users\nikit\AppData\Local\ai-jackbox` |
| Модели | `C:\Users\nikit\AppData\Local\ai-jackbox\models` |
| Инструменты | `C:\Users\nikit\AppData\Local\ai-jackbox\tools` |
| Бэкапы | `C:\Users\nikit\AppData\Local\ai-jackbox\backups` |
| Захваты | `C:\Users\nikit\AppData\Local\ai-jackbox\captures` |
| TTS | `C:\Users\nikit\AppData\Local\ai-jackbox\tts` |
| Rust target | `C:\Users\nikit\AppData\Local\ai-jackbox\target` |
| Python venv | `.venv` в проекте |

## Правила разработки

- Rust edition 2021, stable.
- `unsafe` только в `jackbox-launcher` и `jackbox-hook`, с комментарием, зачем.
- Ошибки: `thiserror` / `anyhow`.
- Логи: `tracing`.
- Сериализация: `serde` / `serde_json`.
- CLI: `clap`.
- HTTP: `reqwest`.
- Не логировать секреты и токены.
- Не коммитить `.venv`, `target`, модели, аудио, бэкапы, захваты и `config/config.toml`.
- Файлы игры меняются только через CLI с бэкапом, журналом и `restore`.
- Не запускать игру в рамках документационных проходов.
- Наблюдения об игре и результаты экспериментов — в `docs/`, а не в этом файле.
- Исторические результаты снятых гипотез сохранять с явной пометкой статуса.

## Команды

```powershell
# Python
uv python install 3.12
uv venv .venv --python 3.12
uv pip install --python .venv\Scripts\python.exe frida frida-tools websockets aiohttp httpx soundfile numpy pyyaml rich pytest python-dotenv

# Rust
cargo build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Проверка окружения
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\setup\verify.ps1

# llama.cpp server (пример)
C:\Users\nikit\AppData\Local\ai-jackbox\tools\llama.cpp\llama-server.exe `
  -m C:\Users\nikit\AppData\Local\ai-jackbox\models\qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf `
  --host 127.0.0.1 --port 8080 -ngl 99 -c 4096
```

Первые тесты должны покрыть валидацию пакета, план restore, парсер контекста и отмену просроченной реплики.

## Границы взрослого контента

Разрешено:

- Мат, сексуальный подтекст, чёрный юмор, абсурд, самоирония.

Запрещено:

- Слары и дегуманизация.
- Травля реальных людей.
- Доксинг и личные данные.
- Несовершеннолетние в сексуальном контексте.
- Инструкции по незаконному.
- Контент, который может привести к бану игры/аккаунта.

Применять правила в промпте и проверять результат генерации. При срабатывании — безопасная замена.
