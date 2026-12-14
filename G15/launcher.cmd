@echo off
setlocal
set "G15_APP=%~dp0g15-play.exe"
set "G15_TRAY=0"
if /I "%~1"=="--minimized" set "G15_TRAY=1"
powershell.exe -NoProfile -NonInteractive -Command "if(Get-Process -Name g15-play,g15-dashboard,DellG15FanControl -ErrorAction SilentlyContinue){Write-Host 'A G15 controller is already running. Open G15 Play from the tray.';exit 1}; $options=@{FilePath=$env:G15_APP;WorkingDirectory=(Split-Path -Parent $env:G15_APP);Verb='RunAs';ErrorAction='Stop'}; if($env:G15_TRAY -eq '1'){$options.ArgumentList='--minimized'}; Start-Process @options"
if errorlevel 1 if "%G15_TRAY%"=="0" pause
