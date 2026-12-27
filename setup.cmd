@echo off
setlocal EnableExtensions DisableDelayedExpansion
if not exist "%~dp0bin\skill-router.exe" (
  echo Extract the Windows ZIP before running setup.cmd.
  pause
  exit /b 1
)
"%~dp0bin\skill-router.exe" --setup
set "router_result=%errorlevel%"
pause
exit /b %router_result%
