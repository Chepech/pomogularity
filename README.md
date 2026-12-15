# Pomogularity

![Pomogularity black hole](assets/logo.png)

[![CI](https://github.com/Chepech/pomogularity/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Chepech/pomogularity/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Chepech/pomogularity?sort=semver)](https://github.com/Chepech/pomogularity/releases/latest)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-blue.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2B-lightgrey)
![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![UI](https://img.shields.io/badge/UI-Win32%20%2B%20egui-0078D6)
![Idle](https://img.shields.io/badge/idle-0%25%20CPU-blue)

> **Pomodoro meets the singularity.** A tray app that turns the science of short, regular breaks into a black hole on your screen. It grows for 5 minutes before each break, bends your work around it while the break lasts, and collapses when the break ends.

**Pomogularity** is a small native Windows app. It runs in the system tray and follows a break schedule based on research. When a break comes, it shows a gravitational lens over your main screen. The lens does not block anything: clicks and typing go through it, so you can keep working. But you will notice it, and that is the point.

No account, no cloud, no notifications to dismiss. One small executable.

![A black hole bending a scrolling hex dump around it](assets/screenshots/hexdump.jpg)

## How to Install

Pomogularity is **not code-signed**: signing certificates cost money, and this is a free hobby project. Windows warns about any unsigned app the first time it runs. These steps get you past the warning safely.

1. **Download** `pomogularity-vX.Y.Z-windows-x64.exe` and its `.sha256` file from the [latest release](https://github.com/Chepech/pomogularity/releases/latest).
2. **Check the file** (optional, recommended). In PowerShell, in your Downloads folder:

   ```powershell
   Get-FileHash .\pomogularity-vX.Y.Z-windows-x64.exe -Algorithm SHA256
   Get-Content .\pomogularity-vX.Y.Z-windows-x64.exe.sha256
   ```

   The two hashes must be the same. If they are not, delete the file and do not run it.
3. **Unblock it.** Right-click the file, choose **Properties**, tick **Unblock** at the bottom of the General tab, and click **OK**. This removes the "downloaded from the internet" mark.
4. **Run it.** If SmartScreen still shows "Windows protected your PC", click **More info**, then **Run anyway**. Windows remembers this choice.
5. **Find it in the tray.** A small black hole icon appears near the clock (click `^` if it is hidden). Right-click it and choose **Preview black hole (20 s)** to see the effect.
6. **Install it** (optional, recommended). Left-click the tray icon and click **Install for this user** in the **Windows** section. Pomogularity copies itself to `%LOCALAPPDATA%\Programs\Pomogularity\`, adds itself to the Start menu and to **Settings → Apps → Installed apps**, and starts with Windows. No admin rights are needed, and you can delete the downloaded file afterwards. Turn **Start with Windows** off in the same section, or in **Settings → Apps → Startup**.

You can also skip the install and run the exe from any folder. It works the same, but it is not in the Start menu and does not start with Windows.

If **Smart App Control** is on (Windows 11), it blocks unknown unsigned apps, a copy you build yourself included, and has no "Run anyway" button. To run Pomogularity you have to turn Smart App Control off in **Windows Security → App & browser control**. On some Windows 11 versions it cannot be turned back on without resetting Windows, so check before you turn it off.

You do not trust a binary from the internet? Good instinct. See [Security and trust](#security-and-trust): you can prove where the file came from, and check what it does.

To update: download the new version and run it. The settings window opens (the old version is still running), and **Install for this user** replaces the installed copy.

To uninstall: open **Settings → Apps → Installed apps**, find Pomogularity and choose **Uninstall**. It asks whether to keep your settings and override counter. Not installed? Choose **Quit** in the tray menu, then delete the exe and `%APPDATA%\Pomogularity\`.

## Security and trust

An unsigned executable asks for trust. Pomogularity tries to earn it with things you can check yourself, not with promises.

### Prove where the file came from

Every release from v0.1.1 on carries a signed **build provenance attestation**. It proves the exe was built by this repository's public [Publish workflow](.github/workflows/publish.yml), on GitHub's runners, from a specific commit. With the [GitHub CLI](https://cli.github.com/):

```powershell
gh attestation verify .\pomogularity-vX.Y.Z-windows-x64.exe -R Chepech/pomogularity
```

A file that was changed after the build, or built anywhere else, fails this check. The output names the exact commit, so you can read the code it came from.

### What it does, and does not do

| | |
|---|---|
| Network | **None.** No network code, no update check, no telemetry. It never opens a connection |
| Admin rights | Not needed, not asked for |
| Files | Writes only `%APPDATA%\Pomogularity\config.json` and `state.json`. When you click Install, also its own copy and icon in `%LOCALAPPDATA%\Programs\Pomogularity\` and a Start menu shortcut |
| Registry | Nothing, until you click Install. Then only its Installed apps entry and its Start with Windows value, both under `HKEY_CURRENT_USER`. Uninstall removes them |
| Screen | Reads only the pixels under the black hole, to draw the lens. They stay in one memory buffer that each frame overwrites, and are never saved or sent |
| Startup | Starts with Windows only after you click Install, and you can turn it off |
| CPU | 0% between breaks. A hidden miner could not hide behind that: Task Manager shows it |

Check it yourself:

- **Firewall**: block `pomogularity.exe` in Windows Defender Firewall. Nothing changes, because it never uses the network.
- **Process Monitor** (Sysinternals): filter on `pomogularity.exe`. File writes go only to `%APPDATA%\Pomogularity` (plus the install folder and shortcut, once you click Install), and there are no network events.
- **Task Manager**: CPU stays at 0% outside the 5 minutes before a break and the break itself.

### How CI keeps it that way

Every push and pull request runs these checks, in public, with the logs on the Actions tab:

- **[cargo-deny](deny.toml)** fails the build on any known vulnerability or unmaintained crate (RustSec), on a license that is not on the allow list, on any crate from outside crates.io, and on any HTTP, TLS or async networking crate (`reqwest`, `hyper`, `tokio`, `rustls` and others). A network library cannot slip in through a dependency.
- **No network API** in our own code: CI fails if `src/` uses sockets, WinHTTP or WinINet, or if `Cargo.toml` turns on a Windows networking feature.
- **Clippy with warnings as errors**, format check and unit tests.

### Small enough to read

About 2,300 lines of Rust in 9 files, with four direct dependencies: `serde`, `serde_json`, `eframe`/`egui` (the settings window) and `windows-sys` (Windows API bindings). You can read all of it in an afternoon. [Architecture](#architecture) is the map.

Found a problem? Open an issue, or for a security problem, use **Security → Report a vulnerability** on this repository so it stays private until it is fixed.

## Why Pomogularity

I heard the idea of a break reminder that takes over your screen from someone else. I tried the apps that exist, and they were lackluster: a pop-up or a sound that you dismiss without reading, and the break never happens.

The science behind regular breaks is good, and it is simple. What it lacks is a reminder you actually want to see. Pomogularity tries to make taking the break the fun option:

- **A reminder you cannot unsee, that does not stop you.** A growing black hole is hard to ignore, but it never steals focus, blocks a click or eats a keystroke. You finish the sentence, then you take the break.
- **Your meetings stay clean.** The black hole is invisible to screen sharing and recording. Share your screen in Teams, Zoom or Meet during a break and only you see it: nobody in the call sees your screen get swallowed.
- **A warning, not an interruption.** It starts small 5 minutes before the break and grows each minute, so you can wrap up instead of being cut off.
- **Skipping costs something.** You can turn a black hole off, but each override adds 1 to a big red counter that never resets, marks the break red on your day, and brings the break back 1 hour later.
- **Research defaults, your schedule.** Each day starts with the recommended breaks. You can move them around for today, and tomorrow the defaults come back.

### The science

| Finding | Source | What Pomogularity does |
|---|---|---|
| A 5 minute break in each hour, on top of the usual breaks, cut discomfort and eye strain with no loss of output | NIOSH field studies, [Galinsky 2000](https://stacks.cdc.gov/view/cdc/198356) and [2007](https://stacks.cdc.gov/view/cdc/186286) | A 5 minute break near the end of most work hours |
| Breaks of 10 minutes or less give small, real gains in energy and lower fatigue | Meta-analysis of 22 samples, [Albulescu 2022](https://pmc.ncbi.nlm.nih.gov/articles/PMC9432722/) | Breaks are short and frequent, not rare and long |
| Breaks earlier in the day restore more, and frequent short breaks beat rare ones | [Hunter & Wu 2016](https://pubmed.ncbi.nlm.nih.gov/26375961/) | The longest break (15 min) is mid-morning |
| A few minutes of light walking breaks up the harm of long sitting | [Duran 2023](https://pubmed.ncbi.nlm.nih.gov/36921112/) | The hole covers your work during the break: a good moment to stand up and walk |
| The 20-20-20 eye rule has weak evidence | [Talens-Estarelles 2023](https://pubmed.ncbi.nlm.nih.gov/35963776/) | No 20 second eye reminders, only real breaks |

---

## Features

- **Gravitational lens overlay**: a point-mass lens (`β = θ - θE²/θ`) bends the live screen around a black disc with a warm photon ring
- **Grows on a schedule**: appears 5 minutes before a break, grows each minute, peaks at a quarter of the screen width (you can set 5 to 50%), stays for the whole break, then collapses
- **Drifts slowly** around the main screen, so it never parks on the same spot
- **Click-through**: clicks, typing and focus go to the windows below it
- **Invisible to screen sharing**: Teams, Zoom, Meet, OBS, screenshots and Remote Desktop do not see it, so a break never disrupts a meeting or a recording
- **Research-based day**: the recommended breaks come back every day. Move them for today without losing the defaults
- **Office hours only**: work days, work hours and a lunch block (default Monday to Friday, 09:00 to 18:00, lunch 15:00 to 16:00). Nothing happens outside them, and lunch is always quiet
- **Overrides that count**: turn a black hole off from the tray. Each override adds 1 to a red counter, shows the break in red on the timeline, and snoozes it 1 hour
- **Tray-first**: the next break on hover, today's breaks and actions on right click. The settings window is a separate process that exists only while it is open
- **Preview**: see the full effect in 20 seconds, from the tray or with `--preview`
- **Themes**: Dark, Light and **Dwarven Forge**, based on the Anvilmar UI Design System: forge-black panels, purple armature and ember breaks
- **Tiny at rest**: one thread and a 5 second tick between breaks, with no measurable CPU

## A Look Around

### The black hole

Shown at the top of this page over a scrolling hex dump: the straight columns bend around the hole, and the photon ring glows at the Einstein radius. Over real apps it looks like this:

| Over a game launcher | Over a music player |
|---|---|
| ![Black hole over a game launcher](assets/screenshots/launcher.jpg) | ![Black hole over a music player](assets/screenshots/music.jpg) |

These are phone photos of the monitor, and that is not a style choice: no screenshot tool can see the black hole.

### Invisible in meetings

The overlay is excluded from screen capture. Screenshots, screen recordings, Teams, Zoom and Meet screen sharing, OBS and Remote Desktop all see your screen **without** the black hole. A break that starts in the middle of a demo stays between you and your monitor: the people in the call see your normal screen, and you see the reminder.

The effect needs this too: the hole copies the screen under itself each frame, and it must not copy itself.

### Schedule and settings

The red override counter, today's timeline (blue breaks, grey lunch, red overrides, a yellow line for now), the break list, office hours and the black hole size.

![Settings window](assets/screenshots/settings.png)

## Running It

See [How to Install](#how-to-install) for the first run. After that:

- Only one copy runs at a time. Running it again, from the Start menu for example, opens the settings window.
- `pomogularity.exe --preview` shows the effect right away, the same as the Preview menu item.

## Use

### The tray icon

- **Hover**: shows the next break.
- **Left click**: opens the schedule and settings window.
- **Right click**: opens the menu:
  - **Today's breaks**: the list for today. `✔ done`, `▶ now` and `✖ overridden` mark each break.
  - **Override this break (snooze 1 h)**: turns off the black hole that is on screen now. Available only while a black hole is showing. See [Overrides](#overrides).
  - **Preview black hole (20 s)**: the full effect, sped up: 10 s of growth, 10 s at full size, then the collapse. Use Override to stop it early.
  - **Schedule & settings…**: opens the settings window.
  - **Quit**: closes Pomogularity.

### The settings window

- **Red counter**: how many times you have overridden a break, all time. It never resets.
- **Today's timeline**: drag a blue block left or right to move a break. It snaps to 5 minutes. Hover a block to see its times.
- **Break list**: change the start time and length of each break, remove breaks, or add one. Click a time and type `HH:MM`, or drag it left or right.
- **Reset to recommended**: puts back the research-based breaks for today. Overridden breaks stay, in red, and their slot is not added again. Snoozed copies and your own changes are dropped.
- **Office hours**: work days, work hours, lunch, the black hole size and the theme.
- **Windows**: **Install for this user** (Start menu, Installed apps, start with Windows), and once installed, the **Start with Windows** switch.
- **Why these breaks**: the research behind the defaults.

Changes save at once. The tray app picks them up within 5 seconds. A break moved into lunch does not show a black hole.

### Overrides

When you choose **Override this break**:

1. The black hole collapses.
2. The red counter goes up by 1.
3. The break shows in red on today's timeline.
4. The break comes back 1 hour later, with the same length. If that time falls in lunch, it moves to 5 minutes after lunch, so its warning starts when lunch ends. It is dropped if it does not fit before the end of the work day, or if it lands on a break that is already planned (that break counts as the snooze).

## Defaults

The schedule resets to the recommended breaks every day.

| Setting | Default |
|---|---|
| Work days | Monday to Friday |
| Work hours | 09:00 to 18:00 |
| Lunch | 15:00 to 16:00 (no black hole) |
| Breaks | 09:55, 10:55, 11:45 (15 min), 12:55, 13:55, 16:55, 17:25. All others 5 min |
| Black hole size | 25% of the main screen width |
| Theme | Dark |

## Configuration

Settings live in the settings window and in `%APPDATA%\Pomogularity\`:

| File | Holds |
|---|---|
| `config.json` | Work days, work hours, lunch, black hole size, theme |
| `state.json` | Today's breaks and the override counter |

Delete the folder to reset everything, counter included.

Writes go to a temporary file first and then replace the real file, so a crash never leaves half a file. If a file is damaged anyway, Pomogularity renames it to `*.json.bad` and starts with defaults. Fix the `.bad` file by hand and rename it back to keep your counter.

## Architecture

```
pomogularity.exe (one binary, two roles)
├─ tray process (default, always running, one thread)
│  ├─ tray      Shell_NotifyIcon, menu, 5 s tick, frame timer only while a hole is visible
│  ├─ overlay   layered click-through window, excluded from capture, size easing and drift
│  └─ lens      lookup table built once per size, applied to the captured screen
├─ settings process (--settings, only while the window is open)
│  └─ settings  egui window: counter, timeline, break list, office hours, install
├─ uninstall (--uninstall, run by Settings → Apps)
└─ shared
   ├─ install   per-user install: copy, .lnk, .ico, HKCU Uninstall and Run entries
   ├─ model     schedule, phases, day roll, overrides (pure logic, unit tested)
   └─ store     JSON in %APPDATA%, atomic writes, change detection by file time
```

The two processes never talk to each other directly. They share two JSON files, and each one reloads a file when its modified time changes.

```mermaid
flowchart LR
    T[5 s tick] --> R[reload config and state<br/>if a file changed]
    R --> D{new day?}
    D -->|yes| N[reset to recommended breaks<br/>keep the counter]
    D -->|no| P
    N --> P[phase at now]
    P -->|Off| H[collapse and hide]
    P -->|Warning, step 1 to 5| G[grow to step / 6 of max]
    P -->|Break| F[full size]
    G --> A[frame timer on<br/>about 21 fps]
    F --> A
    H --> Z[frame timer off<br/>0 CPU]
```

### How the lens works

Each frame, the overlay copies the screen square under the hole, bends it through a lookup table, and draws the result as a premultiplied BGRA layered window.

```mermaid
flowchart LR
    C[BitBlt the square<br/>under the hole] --> L[lookup table:<br/>source pixel, darkening, glow, alpha]
    L --> O[UpdateLayeredWindow]
    O -.->|excluded from capture| C
```

- **Capture exclusion** makes it possible. The overlay uses `WDA_EXCLUDEFROMCAPTURE`, so `BitBlt` sees the windows under the hole and not the hole itself. It is also what keeps it out of screen sharing and recordings.
- **The lookup table** holds, for each output pixel, the source pixel from the lens equation `β = θ - θE²/θ`, a darkening factor and the photon ring glow. It is built once per size, and the size is rounded to 16 px, so most frames only copy and look up.
- **The edge fades** into the real screen, so there is no visible border.
- **Growth and collapse** use exponential easing with a minimum speed, so the hole always reaches its target and never stalls at a small size.

### Performance

Measured on Windows 11 with the release build, on a 3440 px wide main screen:

| Metric | Result |
|---|---|
| CPU between breaks | 0% over 30 s |
| Memory between breaks | about 5 MB private |
| Threads | 1 |
| CPU while a hole shows | about 6 to 15% of one core |
| Frame cost at 858 px | `BitBlt` 6 to 9 ms, lens 1.7 ms |
| Frame rate | about 21 fps while the hole changes size, about 16 fps at a steady size |
| Settings window | separate process, only while it is open |

Backed by 11 unit tests on the schedule, the overrides, the day roll, the config repair, the themes, the lens, and the shortcut and icon files. CI runs `cargo fmt`, `cargo clippy -D warnings`, the tests and a release build on Windows for every push and pull request.

### What Pomogularity is (and is not)

Pomogularity is a **nudge**, not an enforcer. It never locks the screen, never takes focus, and never stops you from working. The black hole makes the break hard to ignore, and the override counter makes skipping visible. The choice stays yours.

## Limits

- The black hole shows on the main screen only.
- Needs Windows 10 version 2004 or later (capture exclusion).
- You cannot screenshot or record the black hole, not even on purpose (it is the flip side of [Invisible in meetings](#invisible-in-meetings)). Use a phone camera.
- If the settings window is already open, clicking the tray icon does not bring it to the front. Use the taskbar.

## Development

Requirements: Rust (stable, edition 2024). It is built from WSL for Windows. The WSL side needs no Visual Studio, only access to the MSVC and Windows SDK libraries installed on the Windows side.

```bash
rustup target add x86_64-pc-windows-msvc
cargo build --release                           # target and linker set in .cargo/config.toml
cargo test --target x86_64-unknown-linux-gnu    # schedule and lens tests run on Linux
cargo clippy --release --all-targets -- -D warnings
```

`.cargo/config.toml` points `rust-lld` at the MSVC and Windows SDK libraries on the Windows side. Change those paths if your versions differ.

| Module | Role |
|---|---|
| `src/model.rs` | Schedule, phases, overrides, config repair. No Windows code |
| `src/lens.rs` | Lens lookup table and the per-frame apply. No Windows code |
| `src/store.rs` | JSON load and save, atomic writes, change detection |
| `src/tray.rs` | Tray icon, menu, tick and frame timers |
| `src/overlay.rs` | Layered window, capture, easing and drift |
| `src/settings.rs` | The egui settings window |
| `src/win.rs` | Small Win32 helpers: time, single instance, icon pixels |
| `src/install.rs` | Per-user install and uninstall: copy, Start menu shortcut, Installed apps entry, start with Windows |

### CI and releases

Windows only for now. All workflows run on `windows-latest` and build natively, so they remove `.cargo/config.toml` (the WSL cross-compile settings) before building.

| Workflow | Trigger | Does |
|---|---|---|
| [CI](.github/workflows/ci.yml) | Push and pull request to `main` | Branch gate on pull requests; trust checks (cargo-deny, no network API); format check, clippy (`-D warnings`), tests and a release build |
| [Build](.github/workflows/build.yml) | Manual | Builds the exe as a workflow artifact (kept 14 days), to test without a release |
| [Release](.github/workflows/release.yml) | Manual, with a version | Bumps the version through a PR, then tags it (see below) |
| [Publish](.github/workflows/publish.yml) | A `vX.Y.Z` tag, or dispatched by Release | Checks the tag matches `Cargo.toml`, creates a **draft** release with a changelog, tests, builds, attests build provenance, and uploads the exe and its `.sha256` file |

`main` takes pull requests from `hotfix/<slug>` and `release/<slug>` branches only. The CI branch gate rejects any other branch.

To release version `X.Y.Z`:

1. `gh workflow run release.yml -f version=X.Y.Z`. It bumps `Cargo.toml` and opens a `hotfix/release-vX.Y.Z` pull request. Merge it.
2. Run the same command again. Main is at `X.Y.Z` now, so it tags `vX.Y.Z` and starts Publish.
3. Check the draft release assets, write real release notes, then `gh release edit vX.Y.Z --draft=false --notes "..."`.

Release step 1 needs **Settings → Actions → General → Allow GitHub Actions to create and approve pull requests** turned on in the repository.

## Roadmap

### Every monitor

Today the black hole lives on the main screen. Next: show it on the screen you are working on, and handle mixed DPI between screens.

### Faster capture

GDI `BitBlt` is most of the frame cost (6 to 9 ms). DXGI Desktop Duplication would cut it and bring the CPU cost of a full-size hole down further.

### Bring the settings window forward

A second click on the tray icon should raise the settings window that is already open, not do nothing.

## License

[Apache License 2.0](LICENSE)
