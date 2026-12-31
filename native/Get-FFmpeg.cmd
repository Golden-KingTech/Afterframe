@echo off
setlocal
cd /d "%~dp0"
if exist ffmpeg.exe exit /b 0
echo Downloading FFmpeg 8.1.1 Essentials for Windows from Gyan's GitHub release.
echo This installs the encoder in this folder only.
set "PSModulePath="
powershell.exe -NoProfile -Command "$ErrorActionPreference='Stop'; $temp=Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()); New-Item -ItemType Directory -Path $temp | Out-Null; try { $pkg=Join-Path $temp 'ffmpeg.zip'; curl.exe -fsSL --retry 3 https://github.com/GyanD/codexffmpeg/releases/download/8.1.1/ffmpeg-8.1.1-essentials_build.zip -o $pkg; if ((Get-FileHash $pkg).Hash -ne '6F58CE889F59C311410F7D2B18895B33C03456463486F3B1EBC93D97A0F54541') { throw 'FFmpeg verification failed' }; Expand-Archive $pkg $temp; $dir=Join-Path $temp 'ffmpeg-8.1.1-essentials_build'; Copy-Item (Join-Path $dir 'LICENSE') FFmpeg-LICENSE.txt; Copy-Item (Join-Path $dir 'bin\ffmpeg.exe') .; Write-Host 'Verified. You can open Afterframe.exe now.' } finally { Remove-Item -Recurse -Force -LiteralPath $temp }"
if errorlevel 1 (
 echo Could not install FFmpeg. See the error above.
 if not defined CI pause
 exit /b 1
)
