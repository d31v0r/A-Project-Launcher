@echo off
setlocal
cd /d "%~dp0"
echo Testing and building A-Project Launcher 0.4.2...
cargo test --all-targets
if errorlevel 1 (
  echo.
  echo Tests failed. Review the error above.
  pause
  exit /b 1
)
cargo build --release
if errorlevel 1 (
  echo.
  echo Build failed. Review the error above.
  pause
  exit /b 1
)
echo.
echo Build complete: target\release\a-project-launcher.exe
pause
