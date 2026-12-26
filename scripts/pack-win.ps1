# Compila GameVault Scanner y deja el release listo para subir:
#   dist\GameVault Scanner.exe
#   GameVaultScanner-v<version>-win64.zip
#
# Uso: powershell -ExecutionPolicy Bypass -File scripts/pack-win.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$zip = "GameVaultScanner-v$version-win64.zip"
$exe = 'dist\GameVault Scanner.exe'

Write-Host '==> Compilando'
# Rust guarda en el .exe las rutas de compilacion, con el nombre de usuario de Windows.
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
# --no-bundle: sin instalador. La interfaz queda dentro del .exe.
npx tauri build --no-bundle
if ($LASTEXITCODE -ne 0) { throw 'tauri build fallo' }

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'src-tauri\target' }
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item "$target\release\gamevault-scanner.exe" $exe -Force

Write-Host "==> Comprimiendo $zip"
Compress-Archive -Path $exe -DestinationPath $zip -Force

$mb = [math]::Round((Get-Item $exe).Length / 1MB, 1)
Write-Host "==> Listo: $exe ($mb MB) y $zip"
