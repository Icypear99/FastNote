param([switch]$Lite)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $PSScriptRoot "dist"
$Requirements = if ($Lite) { "requirements-lite.txt" } else { "requirements.txt" }
python -m pip install -r (Join-Path $PSScriptRoot $Requirements)
python -m PyInstaller --noconfirm --clean --onefile --name "knowledge-engine-x86_64-pc-windows-msvc" --distpath $Dist --workpath (Join-Path $PSScriptRoot "build") --specpath $PSScriptRoot (Join-Path $PSScriptRoot "engine.py")
$BinaryDir = Join-Path $Root "src-tauri\binaries"
New-Item -ItemType Directory -Force $BinaryDir | Out-Null
Copy-Item -Force (Join-Path $Dist "knowledge-engine-x86_64-pc-windows-msvc.exe") (Join-Path $BinaryDir "knowledge-engine-x86_64-pc-windows-msvc.exe")
