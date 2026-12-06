$ErrorActionPreference = "Continue"
$ok = $true

function Check-Path($name, $path, $kind = "Any") {
    $exists = switch ($kind) {
        "Leaf" { Test-Path -LiteralPath $path -PathType Leaf }
        "Container" { Test-Path -LiteralPath $path -PathType Container }
        default { Test-Path -LiteralPath $path }
    }
    if ($exists) {
        Write-Host "[OK]   $name -> $path"
    } else {
        Write-Host "[FAIL] $name -> $path"
        $script:ok = $false
    }
}

$project = "C:\Users\nikit\OneDrive\Desktop\Creative Concepts\AI_JackboxPP7"
$data = "C:\Users\nikit\AppData\Local\ai-jackbox"
$game = "C:\Games\The Jackbox Party Pack 7 - RU"

Check-Path "Project" $project "Container"
Check-Path "Game" $game "Container"
Check-Path "Game exe" "$game\The Jackbox Party Pack 7.exe" "Leaf"
Check-Path "Content" "$game\games\Quiplash3\content" "Container"
Check-Path "Backup" "$data\backups\Quiplash3-content-original" "Container"
Check-Path "Python venv" "$project\.venv\Scripts\python.exe" "Leaf"
Check-Path "llama-server" "$data\tools\llama.cpp\llama-server.exe" "Leaf"
Check-Path "Piper" "$data\tools\piper\piper\piper.exe" "Leaf"
Check-Path "Piper voice" "$data\tools\piper\voices\ru_RU-ruslan-medium.onnx" "Leaf"
Check-Path "ffmpeg" "$data\tools\ffmpeg\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe" "Leaf"
Check-Path "Model part 1" "$data\models\qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf" "Leaf"
Check-Path "Model part 2" "$data\models\qwen2.5-7b-instruct-q4_k_m-00002-of-00002.gguf" "Leaf"

if (Test-Path -LiteralPath "$project\.venv\Scripts\python.exe") {
    & "$project\.venv\Scripts\python.exe" -c "import frida, websockets, aiohttp, httpx, soundfile, numpy; print('python deps OK')"
    if ($LASTEXITCODE -ne 0) { $ok = $false }
}

if (Test-Path -LiteralPath "$data\tools\llama.cpp\llama-server.exe") {
    & "$data\tools\llama.cpp\llama-server.exe" --version 2>$null | Select-Object -First 1 | Out-Host
}

if (Test-Path -LiteralPath "$data\tools\ffmpeg\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe") {
    & "$data\tools\ffmpeg\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe" -version 2>$null | Select-Object -First 1 | Out-Host
}

if ($ok) {
    Write-Host "`nENVIRONMENT_OK"
    exit 0
} else {
    Write-Host "`nENVIRONMENT_INCOMPLETE"
    exit 1
}
