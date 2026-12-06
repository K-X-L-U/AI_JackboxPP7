# Game notes: PP7 / Quiplash 3

> Пробные заметки (trial). Основаны на исследовании файлов, без живого запуска.

## 1. Игра

- Portable RU-сборка с Goldberg.
- Источник: `C:\Users\nikit\Downloads\The Jackbox Party Pack 1-8\The Jackbox Party Pack 7 - RU\The Jackbox Party Pack 7 - RU`.
- Целевая копия: `C:\Games\The Jackbox Party Pack 7 - RU`.
- app id: `1211630`.
- `steam_settings` присутствует.

## 2. Контент Quiplash 3

Путь: `games\Quiplash3\content`.

| Файл | Содержимое |
|---|---|
| `Quiplash3Round1Question.jet` | 431 вопрос |
| `Quiplash3Round2Question.jet` | 410 вопросов |
| `Quiplash3FinalQuestion.jet` | 245 вопросов |
| `Quiplash3SafetyQuips.jet` | 159 safety quips |

- `.jet` — plain JSON.
- Диапазон `>=100000` предложен для теста кастомных ID. Приём этих ID проверяется в игре.
- В bundle `safetyQuips` — массив.
- В per-ID `data.jet` — строка через `|`.
- В per-ID папке: `data.jet`, `prompt.ogg`, иногда `response.ogg`.
- В игре есть лишние per-ID папки сверх bundle (R1 437, R2 420, final 250).
- Кандидат для проверки загрузки — согласованная запись в bundle и per-ID.

### `data.jet`

Поля:

- `B` — вопрос/ответы.
- `S` — safety quips.
- `A` — ответы.
- `HasPromptAudio`.
- `PromptAudio` — `"prompt"`.
- `KeywordResponseAudio` — `"response"`.
- `PromptText`.
- `SafetyQuips`.

### Финальный вопрос и safety quips

Тройки ответов и кратность safety quips трём — гипотезы по структуре файлов. Живой тест должен установить, какой формат финала и какое число safety quips принимает игра.

## 3. Состояния игры

В предварительных заметках зафиксированы метки `Lobby`, `Logo`, `EnterSingleText`, `EnterTextList`, `MakeSingleChoice`, `Gameplay_Logo`. Их соответствие видимым фазам и отдельный сигнал раскрытия ответов предстоит проверить по записи матча.

## 4. FMOD

- `fmod.dll` экспортирует:
  - `FMOD_System_CreateSound`
  - `FMOD_System_PlaySound`
  - `FMOD_System_GetMasterChannelGroup`
  - `FMOD_System_GetVersion`
- `fmodstudio.dll` экспортирует:
  - `FMOD_Studio_System_Create`
  - `FMOD_Studio_System_GetCoreSystem`
  - `FMOD_Studio_System_GetBus`
  - `FMOD_Studio_Bus_GetChannelGroup`
- Банки: `Quiplash3HOST.bank`, `Quiplash3SFX.bank`, `Quiplash3MUSIC.bank`, `Quiplash3MUSIC.strings.bank`.
- Строки: `HOST/`, `MUSIC/`, `DummyHost`, `DuckedByMusic`.
- Приоритет: studio `bus:/`; fallback low-level master.

## 5. Телеметрия

- `websockets.dll` — `lws_write`.
- `libssl-1_1-x64.dll` — `SSL_read`.
- Server -> client WS-фреймы без маски.
- Deflate по `RSV1`.
- Возможна fragmentation.
- `SSL_CERT_FILE` в exe не найден; MITM сложнее.
- Основной путь: native hook DLL.
- Fallback: Frida.

## 6. Ссылки

- [jackbox-custom-content](https://github.com/ambiguousname/jackbox-custom-content) — формат `.jet`.
- [python-quiplash](https://github.com/matchaxnb/python-quiplash) — парсер QL3.
- [johnbox](https://github.com/InvoxiPlayGames/johnbox) — AGPL, только идеи.

## 7. Что проверить в спайке

- [ ] Обязателен ли `prompt.ogg` для кастомного вопроса.
- [ ] Как игра выбирает вопросы: по ID, по порядку, по bundle.
- [ ] Принимает ли игра ID `>=100000`.
- [ ] Нужны ли `response.ogg`.
- [ ] Поля фазы, вопроса и раскрытых ответов в локальном захвате и момент их доступности относительно экрана.
- [ ] Формат финального вопроса и кратность safety quips.
- [ ] FMOD `bus:/` доступен?
- [ ] Громкость master bus применяется?
- [ ] Пауза игры останавливает FMOD-канал?
