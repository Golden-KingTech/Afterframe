@echo off
setlocal
cd /d "%~dp0"
where rustup >nul 2>&1 || (echo Install Rust from https://rustup.rs and reopen this file. & pause & exit /b 1)
rustup target add x86_64-pc-windows-gnullvm || goto fail
rustup component add rust-mingw --target x86_64-pc-windows-gnullvm || goto fail
cargo build --locked --release || goto fail
if not exist dist mkdir dist
copy /Y target\x86_64-pc-windows-gnullvm\release\Afterframe.exe dist\Afterframe.exe || goto fail
copy /Y LICENSE dist\LICENSE.txt >nul
echo Built dist\Afterframe.exe
start "" explorer.exe "%CD%\dist"
exit /b 0
:fail
echo Build failed. See the error above.
pause
exit /b 1
