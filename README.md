# Afterframe

<img src="icon/logo.png" width="112" alt="Afterframe">

Windows x64 instant replay and gameplay recorder derived from [Crust 1.0.4](https://github.com/kleo6647/Crust/tree/893dc9cc5cf081ff23606fd74ff098db513770cc) by kleo6647. MIT license included. This is an independent source build. Upstream releases do not contain the changes here.

## Build on Windows

Extract the entire archive first. Install current stable [Rust via rustup](https://rustup.rs/), then double-click **Build.cmd**. It adds the Windows GNU LLVM target, fetches the locked dependencies and builds **dist/Afterframe.exe**. Keep it in its own writable folder. The build uses Rust's bundled linker. No automatic updates are enabled. To run the Rust tests, open a terminal in the project after the target is installed and run `cargo test --locked`.

## Controls

Open **Settings → Hotkeys**, click a shortcut, press the replacement combination, then save. Esc cancels key capture. Global binds pause while settings has focus. Close settings or switch to the game to test. Duplicate assignments and keys held by other apps trigger warnings. A single unmodified key may become unavailable to other apps.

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
| Ctrl+Shift+F1 | Open settings |

The overlay starts hidden. Moving or changing the layout also opens it. Position and layout are session preferences. Bindings persist in the configuration file. The full view lists configured shortcuts even when recording or microphone controls are inactive. FPS and replay length are configured targets. Use a borderless or windowed game. Exclusive fullscreen can cover the display. Capture exclusion is best effort. Verify with a short test clip. Windows 11 transparency enables the glass backdrop. Other configurations use solid panels.

## Windows checks

Check title bar dragging, resize, minimize, maximize, restore and close. Switch tabs and tray items rapidly. Test all four overlay corners and click through to the game. Save a new shortcut, restart and verify the new combination. Test a duplicate and cancel it. Record a short clip and check the saved file, audio and overlay visibility. Check the Actions tab for current build and test results. Interactive recording checks require a Windows desktop.

## Windows build on GitHub

Select Actions. Open the Afterframe Windows run and download Afterframe-Windows-x64 from Artifacts. Extract it to get Afterframe.exe. Only a completed build produces an artifact. The executable is unsigned.

## Blood component

The shortcut policy is in policy/main.blood. To regenerate it with the experimental Blood toolchain installed, run ./policy/Generate.ps1 in PowerShell, then build as usual. The script tests the policy, checks the ten pairs and writes defaults.in. Rust includes that table at compile time. A manually prepared fallback table is included so a regular build needs no Blood compiler. The Windows capture engine, UI and overlay are Rust. The Blood shortcut policy workflow tests the generator on Linux and compares the result to the checked-in table.
