# Python-спайк

Рабочая зона экспериментов перед реализацией в Rust. [Роадмап](../ROADMAP.md) задаёт порядок проверок и их критерии.

1. Проверить загрузку кастомного вопроса с аудио и побайтовое восстановление исходного контента.
2. Сопоставить локальный захват телеметрии с экраном игры и определить момент раскрытия ответов к текущему вопросу.
3. Проверить комментарий на раскрытые ответы с локальной озвучкой и отменой при смене фазы. Отдельно проверить FMOD и OBS.

Окружение описано в [инструкции по подготовке](../scripts/setup/README.md). Результаты экспериментов записываются в [журнал спайка](../docs/spike-results.md).

## Сверка контента

Из корня проекта в PowerShell 7:

```powershell
$data = Join-Path $env:LOCALAPPDATA 'ai-jackbox'
$source = Join-Path $HOME 'Downloads\The Jackbox Party Pack 1-8\The Jackbox Party Pack 7 - RU\The Jackbox Party Pack 7 - RU\games\Quiplash3\content'
$backup = Join-Path $data 'backups\Quiplash3-content-original'
$manifest = Join-Path $data 'captures\content-spike\source-manifest.json'
cargo run --quiet -p jackbox-cli -- verify $manifest $source
cargo run --quiet -p jackbox-cli -- verify $manifest $backup --backup
```

`manifest <каталог>` выводит новый JSON-манифест в стандартный вывод. `verify <манифест> <каталог>` перечисляет расхождения и возвращает ненулевой код при несовпадении хотя бы одного пути или хеша. `--backup` пропускает служебный `BACKUP_MANIFEST.txt` в корне бэкапа. Обе команды только читают каталог контента.

## Применение на отдельной копии

Продолжение примера для пробного пакета из спайка. Закройте игру перед применением и восстановлением.

```powershell
$spike = Split-Path -Parent $manifest
$package = Join-Path $spike 'r1-package-nlvye3qn'
$ffmpeg = Join-Path $data 'tools\ffmpeg\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe'
$sandbox = Join-Path $spike ('content-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $sandbox | Out-Null
Get-ChildItem -LiteralPath $backup |
    Where-Object Name -ne 'BACKUP_MANIFEST.txt' |
    Copy-Item -Destination $sandbox -Recurse

$reference = @('--baseline', $manifest, '--backup', $backup)
cargo run --quiet -p jackbox-cli -- validate $package @reference --ffmpeg $ffmpeg
cargo run --quiet -p jackbox-cli -- inject $package $sandbox @reference --ffmpeg $ffmpeg
cargo run --quiet -p jackbox-cli -- restore $sandbox @reference
cargo run --quiet -p jackbox-cli -- verify $manifest $sandbox
```

Для повторной попытки восстановления используйте те же пути бэкапа, манифеста и контента. `restore` работает с сохранённым журналом даже при отсутствии исходного пакета. В текущем формате поддерживаются пакеты R1/R2 с Vorbis `prompt.ogg`. Приём добавленных ID игрой проверяется отдельно.
