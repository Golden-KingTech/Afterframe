# Afterframe · Blood desktop preview

Extract the ZIP to a new writable folder. Keep Afterframe.ico alongside Afterframe.exe. Double-click Get-FFmpeg.cmd once with internet access. It downloads Gyan's FFmpeg 8.1.1 Essentials Windows archive, checks its SHA-256 against the pinned WinGet manifest and copies the encoder and license here. Alternatively supply your own compatible ffmpeg.exe. Afterframe is unsigned.

Start Afterframe.exe. The 10-second splash can be skipped with Esc or a click, or disabled under App. Choose a preset before enabling replay. The default is silent 720p desktop capture at 30 fps. Select a DirectShow microphone and a Stereo Mix or loopback input in Sound if available. Hardware encoder options depend on your drivers. Try libx264 if a hardware preset fails. Windows capture exclusion may not be honored by all capture paths. Check a short clip before playing. Store personal content outside the recorded desktop.

## Controls

Ctrl+F10 saves the replay. Ctrl+F9 starts or ends recording. Ctrl+F8 toggles capture. Ctrl+F7 makes a 720p copy of up to the last two minutes and copies it to the clipboard. Ctrl+F6 switches the microphone and restarts the replay buffer outside recordings. Ctrl+Shift+F1 through F5 open settings, open the folder, change overlay size, move the overlay and toggle it. Ctrl+Shift+F7 marks a highlight, F8 and F9 with the same modifiers save 15 or 30 seconds, and Ctrl+Shift+F10 saves a screenshot. Change any shortcut in Hotkeys. Avoid binding ordinary typing keys without modifiers.

The marker saves up to 15 seconds and writes a timestamp to Afterframe.ini. Clips includes playback, favorites, a smaller share copy, GIF export and last-15-second trimming. Completed segments are saved at approximately one-second boundaries. Press Record again to finish a long recording before closing. Minimize to keep running. The optional 256 MiB RAM cache still stages segments on disk. Temporary media in Replay uses disk space. Keep enough free space for long recordings and delete leftovers only while the app is closed.

Capture FPS comes from FFmpeg progress. Ping is optional and sends one ICMP request to 1.1.1.1 every five seconds. It may show N/A. Neither measurement is a game's internal statistic.

## Implementation

The app's native code under native is Blood, built with the Windows Blood 0.0.24 compiler. Win32 supplies windows, graphics, hotkeys, files and processes. FFmpeg is a separate media executable. The previous Rust source is retained for reference and is not linked or invoked. See .github/workflows/blood.yml. Run the tests in a clean disposable directory with FFmpeg installed because they create synthetic videos.

This preview does not isolate game audio, detect kills or upload clips. Desktop audio requires an available DirectShow loopback input. No video leaves your computer through Afterframe.

## Extra options

Display cycles between primary, the entire desktop, and the monitor containing Afterframe when capture starts. Click + to expand the window or - to restore it. Right-click the tray icon for quick controls. Selecting separate audio with two different devices saves standalone M4A tracks alongside the mixed MP4.

Roblox auto replay is optional. It starts desktop capture when a window titled Roblox is focused and continues until that window closes or you turn capture off. Other visible applications and selected audio sources can be captured. It does not hook the game. Grouping adds hard links to the same saved videos in the Roblox or Desktop folder when supported. These refer to the same data. Deleting from the app deletes the grouped link too. Start with Windows is opt-in, for the current user only. Turn it off before moving or removing the app.

Help includes an optional low-load preset for older laptops. Share copies target a small file size without guaranteeing a particular upload limit. A quick highlight uses the last completed seconds, so it can lag live play by a segment. Replay shuts down with the app. The native window uses rounded translucent layers and gradient highlights. The output folder is fixed at Clips next to the executable. This version does not close other recording apps.
