# Afterframe

<img src="icon/logo.png" width="112" alt="Afterframe">

Windows x64 instant replay and gameplay recorder derived from [Crust 1.0.4](https://github.com/kleo6647/Crust/tree/893dc9cc5cf081ff23606fd74ff098db513770cc) by kleo6647. MIT license included. This is an independent source build. Upstream releases do not contain the changes here.

The 1.2 dashboard uses a custom frameless window with a floating glass control cluster. Drag the top area to move it. Hover over the left rail to see each label. Gradient edge masks adapted from [Liquid CSS](https://github.com/electrikmilk/liquid-css) under MIT, see ui/Liquid-CSS-LICENSE.txt.

## Start here

Extract to a writable folder and open Afterframe.exe. The unsigned x64 build needs Edge WebView2. Enable Windows 11 transparency for acrylic. If WebView2 fails to initialize, native advanced settings remain available. The splash waits ten seconds before the fluid logo animation. Esc skips it. Close hides the dashboard to the tray. Quit app stops capture.

Try Capture → Low impact for 720p at 30 fps. Review system audio and microphone before capturing. Applying settings discards the current replay buffer. Existing clips are preserved. The capture engine records the monitor, including other apps. Game detection does not isolate the picture. The game-only option applies to audio.

Mouse bindings work in recognized foreground games. Select an action, hold one or more of left, middle, right, X1 and X2 together, then release. Add Ctrl, Alt or Shift if desired. Chords are sampled every 16 ms and may miss very quick taps. Single clicks still reach the game. Automatic detection uses window titles and executable names, including windowed Roblox and CS2. Unknown fullscreen apps can be mistaken for games.

## Highlights and sharing

In Highlights, export the CS2 config, copy it into the game's game/csgo/cfg directory and enable Counter-Strike 2. Apply and restart CS2. The loopback listener uses port 37941 and a local token. Keep the config and token private. Only increases in your own reported match kills count after the first sample. Use the manual shortcut in Roblox and games without integration. Reset when starting another session. Clip each kill is optional and waits two seconds after the final mark in a burst.

Clips displays MP4s from the recording directory and game subfolders. Play opens a local preview. Unsupported codecs can use Open externally. Trash moves the clip and matching audio tracks into .Afterframe-Trash beside the original. This uses disk space until you remove those files in Explorer. Use the Trash tab to restore clips. Existing files are never overwritten. Share asks before uploading the selected file to Litterbox for a public 24-hour link. Anyone with the link can copy it. Review video, voices and personal information before uploading. No account or automatic uploads. Service availability varies. Files over 1 GB need a smaller copy. Keep the app running while uploading.

Overlay displays measured encoding FPS. Network RTT is an optional TCP connection to 1.1.1.1 port 443 every five seconds. Neither measurement comes from a game's internal counters.

## Build on Windows

Extract the entire archive first. Install Visual Studio C++ Build Tools with a Windows SDK and current stable [Rust via rustup](https://rustup.rs/), then double-click **Build.cmd**. It adds the Windows MSVC target, fetches the locked dependencies and builds **dist/Afterframe.exe**. Keep it in its own writable folder. The build uses Microsoft's linker. No automatic updates are enabled. To run the Rust tests, open a terminal in the project after the target is installed and run `cargo test --locked`.

## Controls

Open **Keybinds**, click a shortcut, press the replacement combination, then save. Esc cancels key capture. Keyboard shortcuts pause while listening. Close settings or switch to the game to test. Duplicate assignments and keys held by other apps trigger warnings. A single unmodified key may become unavailable to other apps.

| Default | Action |
|---|---|
| Ctrl+F10 | Save replay |
| Ctrl+F9 | Start or stop recording |
| Ctrl+F8 | Turn recorder on or off |
| Ctrl+F7 | Make a Discord copy |
| Ctrl+F6 | Mute or unmute the enabled microphone |
| Ctrl+Shift+F5 | Show or hide overlay |
| Ctrl+Shift+F4 | Move clockwise between primary display corners |
| Ctrl+Shift+F3 | Switch compact and expanded overlay |
| Ctrl+Shift+F2 | Open recordings folder |
| Ctrl+Shift+F1 | Open dashboard |
| Ctrl+Shift+F11 | Mark a kill |
| Ctrl+Shift+F12 | Reset session kills |

The overlay starts hidden. Moving or changing the layout also opens it. Position and layout are session preferences. Bindings persist in the configuration file. The full view lists configured shortcuts even when recording or microphone controls are inactive. FPS and replay length are configured targets. Use a borderless or windowed game. Exclusive fullscreen can cover the display. Capture exclusion is best effort. Verify with a short test clip. Windows 11 transparency enables the glass backdrop. Other configurations use solid panels.

## Windows checks

Check title bar dragging, resize, minimize, maximize, restore and close. Switch tabs and tray items rapidly. Test all four overlay corners and click through to the game. Save a new shortcut, restart and verify the new combination. Test a duplicate and cancel it. Record a short clip and check the saved file, audio and overlay visibility. Check the Actions tab for current build and test results. Interactive recording checks require a Windows desktop.

## Windows build on GitHub

Select Actions. Open the Afterframe Windows run and download Afterframe-Windows-x64 from Artifacts. Extract it to get Afterframe.exe. Only a completed build produces an artifact. The executable is unsigned.


## Clip editor in 1.4

Select the pencil on any active clip, choose Edit clip in the player, or choose Edit first when sharing. Use Ctrl+K to find controls and Alt+1 through Alt+7 to change pages.

- Trim with the timeline handles, enter exact seconds, or press I and O at the playhead. Space previews the selection. Undo and redo work before export.
- Crop by dragging the frame or its corners. Presets include landscape, vertical, portrait and square. The shaded region is discarded.
- Audio controls the embedded mix. The volume slider goes from mute to 200%. Preview gain stops at 100%. Fades are measured in seconds. External microphone and game tracks remain untouched.
- Size sets the short side, frame rate, bitrate ceiling and maximum decimal MB. Zero MB disables the cap. The estimate includes an audio allowance. A capped export retries at a lower bitrate if needed and reports failure if it cannot meet the limit. Lowering the frame rate reduces motion detail. A higher frame rate cannot create missing source frames.
- Export uses Windows Media Foundation and saves a separate H.264 MP4 beside the original. Supported audio is mono or stereo AAC output. Close other intensive applications when exporting long recordings. Review the copy before confirming a public upload.

## Replay duration in 1.4.1

Choose 1, 3, 5 or 15 minutes in Studio. This takes effect immediately and persists. Decreasing the length discards older buffered frames. Increasing it keeps available frames while the remaining time fills. Changes to other capture options may restart capture. A short restart with the same encoder format and a continuous clock now retains the buffer.

- Save last and Ctrl+F10 save available history, including a partial replay during warm-up. The timer shows what is actually available. Files may include part of an extra keyframe interval.
- Record next starts a new recording and stops after the chosen duration from the first encoded keyframe. Stay in capture mode and keep Afterframe running until the recording finishes. Record toggles normal manual recording and also lets you stop early.
- The editor has Keep last presets for clips with enough source material. Existing short recordings cannot recover footage that was never captured.
- At 20 Mbps, a 15-minute replay can use roughly 2.25 GB for video alone. Afterframe switches video to temporary files in your output folder once encoded frames reach 32 MiB. Choose Advanced → Always buffer on disk to start writing immediately. Leave enough free disk space. If disk writes fail, the recorder shortens history at keyframes to limit RAM.
- Lossless replay audio packing comes from [Crust 1.0.8](https://github.com/kleo6647/Crust/commit/728781596a96bf124e8fcd7dac77b444a126b176). Audio, decoder and encoder resources, application UI and temporary queues still use memory. Close Studio to release its WebView while capture runs in the tray. Open players, edits and active transfers keep Studio alive.

## In-app updates from 1.5.0

Keep Afterframe.exe in its own writable folder. To upgrade an older build, quit through the tray and replace only Afterframe.exe in the same folder. From 1.5.0, open Advanced → App updates → Check for updates. Review the release notes, apply pending settings and save any replay you want to keep. Update & restart downloads the next stable Windows build from Golden-KingTech/Afterframe and verifies its size and SHA-256 against GitHub before replacing the program. The executable is unsigned.

Afterframe checks on startup and daily when outside a detected game. Version 1.5 requires a click to download. From 1.6 automatic updates are enabled by default. Finish any recording, clip save, export or upload before updating. Restarting clears unsaved replay history. Saved clips, keybinds and settings stay in their existing locations.

## Automatic updates and HUD in 1.6

- Advanced → App updates → Automatic updates. The background check downloads a newer stable release and verifies its size and GitHub SHA-256. Quit normally through the tray to install it, or choose Restart now. With capture off and Studio closed, Afterframe can update and return to standby automatically. Active recording, saves, exports and uploads block the automatic install. Turning off automatic updates discards a queued download and returns to notifications. Force closing or shutting down may require another download.
- Overlay → Minimal, Compact or Expanded. Pick a corner, top center or bottom center, then Apply HUD. Show HUD displays it now. Show on startup and Only show during detected games are independent. The HUD remains click-through.
- FILLING and READY use actual replay history. REC shows remaining time for timed recordings. SAVED confirms a successful save. The bar tracks replay history. FPS is capture FPS and optional RTT is to 1.1.1.1. The kill counter uses manual marks or supported game events.
- Capture shows encoded replay video bytes held in the buffer and an estimate of the full video size. These exclude audio and other process memory.
