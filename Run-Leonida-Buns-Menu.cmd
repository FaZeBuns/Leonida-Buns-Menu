@echo off
setlocal
rem Leonida Buns Menu - launch with the game folder saved during setup.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\run-leonida.ps1" %*
set "CODE=%ERRORLEVEL%"
if not "%CODE%"=="0" (
  echo.
  echo Leonida Buns Menu exited with code %CODE%.
  pause
)
exit /b %CODE%
