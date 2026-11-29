@echo off
setlocal
rem Leonida Buns Menu - first-run setup.
rem Double-click this file. It asks for the folder containing YOUR game files,
rem writes the git-ignored victory.toml, downloads the runtime SDKs, builds the
rem menu, and offers to launch it.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup-leonida.ps1" %*
set "CODE=%ERRORLEVEL%"
echo.
if not "%CODE%"=="0" (
  echo Setup failed with exit code %CODE%.
) else (
  echo Setup finished.
)
pause
exit /b %CODE%
