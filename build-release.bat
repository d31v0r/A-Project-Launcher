@echo off
setlocal
cd /d "%~dp0"
echo Building signed A-Project Launcher installer and updater artifacts...
where cargo-tauri >nul 2>nul
if errorlevel 1 (
  echo Tauri CLI is missing. Install it with:
  echo cargo install tauri-cli --version "^2" --locked
  pause
  exit /b 1
)
if "%TAURI_SIGNING_PRIVATE_KEY%"=="" (
  echo TAURI_SIGNING_PRIVATE_KEY is not set.
  echo Generate and configure a Tauri signing key first. See README.md.
  pause
  exit /b 1
)
if "%TAURI_UPDATER_PUBLIC_KEY%"=="" (
  echo TAURI_UPDATER_PUBLIC_KEY is not set.
  echo Set it to the full contents of the .pub file. See README.md.
  pause
  exit /b 1
)
if "%TAURI_UPDATER_ENDPOINT%"=="" (
  echo TAURI_UPDATER_ENDPOINT is not set.
  echo Set it to the GitHub Releases latest.json URL. See README.md.
  pause
  exit /b 1
)
if "%APROJECT_DISTRIBUTION_PUBLIC_KEY%"=="" (
  echo APROJECT_DISTRIBUTION_PUBLIC_KEY is not set.
  echo Set it to the full 64-character hex public key for signed Distribution metadata. See README.md.
  pause
  exit /b 1
)
cargo tauri build --bundles nsis
if errorlevel 1 (
  echo.
  echo Release build failed. Review the error above.
  pause
  exit /b 1
)
echo.
echo Release artifacts are in target\release\bundle\nsis\
pause
