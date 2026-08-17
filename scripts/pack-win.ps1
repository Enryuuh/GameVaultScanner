# Empaqueta GameVault Scanner para Windows (portable .exe + .zip).
# Workaround para electron-builder, que falla al firmar/generar el asar
# automaticamente en este repo por symlinks de macOS en winCodeSign.
# Ver CLAUDE.md > "Packaging manual (workaround winCodeSign)".
#
# Uso: powershell -ExecutionPolicy Bypass -File scripts/pack-win.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Get-Content package.json | ConvertFrom-Json).version
$zipName = "GameVaultScanner-v$version-win64.zip"

Write-Host "==> Build (electron-vite)"
npx electron-vite build
if ($LASTEXITCODE -ne 0) { throw "electron-vite build fallo" }

Write-Host "==> Empaquetando con electron-builder (--dir)"
if (Test-Path dist) { Remove-Item -Recurse -Force dist }
npx electron-builder --win --dir
if ($LASTEXITCODE -ne 0) { throw "electron-builder fallo" }

Write-Host "==> Generando app.asar con dependencias de produccion"
if (Test-Path .pack) { Remove-Item -Recurse -Force .pack }
New-Item -ItemType Directory -Path .pack | Out-Null
Copy-Item package.json .pack/
Copy-Item -Recurse out .pack/
Push-Location .pack
npm install --omit=dev --ignore-scripts
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "npm install (.pack) fallo" }
Pop-Location

$asarOut = "dist/win-unpacked/resources/app.asar"
if (Test-Path $asarOut) { Remove-Item -Force $asarOut }
npx @electron/asar pack .pack $asarOut
if ($LASTEXITCODE -ne 0) { throw "asar pack fallo" }
Remove-Item -Recurse -Force .pack

Write-Host "==> Comprimiendo release: $zipName"
if (Test-Path $zipName) { Remove-Item -Force $zipName }
$sevenZip = "node_modules/7zip-bin/win/x64/7za.exe"
& $sevenZip a -tzip $zipName "./dist/win-unpacked/*"
if ($LASTEXITCODE -ne 0) { throw "7za fallo" }

Write-Host "==> Listo: $zipName"
