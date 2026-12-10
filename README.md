# Pomogularity

Pomodoro meets the singularity. Pomogularity is a small Windows tray app that tells you when to take a break by growing a black hole on your screen.

- 5 minutes before a break, a small black hole appears on the main screen. It bends the screen around it like a lens, and it slowly drifts around.
- It grows each minute until the break starts. At that point it is at full size (a quarter of the screen width by default).
- It stays for the whole break.
- When the break ends, it collapses and disappears.

The black hole does not block anything. Clicks and typing go through it to the windows below, so you can keep working. But you will notice it.

## Start It

1. Run `pomogularity.exe`. A small black hole icon appears in the system tray (click `^` near the clock if it is hidden).
2. Optional, to start with Windows: press `Win + R`, type `shell:startup`, and put a shortcut to `pomogularity.exe` in that folder.

Only one copy runs at a time. Running it again does nothing.

To see the effect right away, start it with `pomogularity.exe --preview`. This is the same as the Preview menu item.

## The Tray Icon

- **Hover**: shows the next break.
- **Left click**: opens the schedule and settings window.
- **Right click**: opens the menu:
  - **Today's breaks**: the list for today. `✔ done`, `▶ now` and `✖ overridden` mark each break.
  - **Override this break (snooze 1 h)**: turns off the black hole that is on screen now. Available only while a black hole is showing. See [Overrides](#overrides).
  - **Preview black hole (20 s)**: shows the full effect now, sped up: 10 s of growth, 10 s at full size, then the collapse. Use Override to stop it early.
  - **Schedule & settings…**: opens the settings window.
  - **Quit**: closes Pomogularity.

## The Settings Window

- **Red counter** at the top: how many times you have overridden a break, all time. It never resets.
- **Today's timeline**: your office day. Blue blocks are breaks, the grey block is lunch, red blocks are breaks you overrode, and the yellow line is now.
  - Drag a blue block left or right to move a break. It snaps to 5 minutes.
  - Hover a block to see its times.
- **Break list**: change the start time and length of each break, remove breaks, or add one.
  - Click a time and type `HH:MM`, or drag it left or right.
  - **Reset to recommended** puts back the research-based breaks for today. Overridden breaks stay, in red, and their slot is not added again. Snoozed copies and your own changes are dropped.
- **Office hours**: work days, work hours, lunch, and the black hole size.
- **Why these breaks**: the research behind the defaults.

Changes save at once. The tray app picks them up within 5 seconds.

A break moved into lunch does not show a black hole: lunch always stays quiet.

## Defaults

The schedule resets to the recommended breaks every day.

| Setting | Default |
|---|---|
| Work days | Monday to Friday |
| Work hours | 09:00 to 18:00 |
| Lunch | 15:00 to 16:00 (no black hole) |
| Breaks | 09:55, 10:55, 11:45 (15 min), 12:55, 13:55, 16:55, 17:25. All others 5 min |
| Black hole size | 25% of the main screen width |

Why these breaks: NIOSH studies found that a 5 minute break each hour lowers discomfort and eye strain without lowering output, and breaks earlier in the day restore more, so the longest break is mid-morning. See the research note in the project documentation.

Outside work days and work hours, Pomogularity does nothing.

## Overrides

You can turn off a black hole with **Override this break**. When you do:

1. The black hole collapses.
2. The red counter goes up by 1.
3. The break shows in red on today's timeline.
4. The break comes back 1 hour later, with the same length. If that time falls in lunch, it moves to 5 minutes after lunch, so its warning starts when lunch ends. It is dropped if it does not fit before the end of the work day, or if it lands on a break that is already planned (that break counts as the snooze).

## Where Your Data Is

`%APPDATA%\Pomogularity\`:

- `config.json`: office hours and black hole size.
- `state.json`: today's breaks and the override counter.

Delete the folder to reset everything, counter included.

If a file is damaged (for example after a crash), Pomogularity renames it to `*.json.bad` and starts with defaults. Fix the `.bad` file by hand and rename it back to keep your counter.

## Limits

- The black hole shows on the main screen only.
- Needs Windows 10 version 2004 or later (it uses capture exclusion so the black hole can see what is under it).
- Screenshots and screen sharing do not show the black hole. That is how it can see the screen under itself.
- If the settings window is already open, clicking the tray icon does not bring it to the front. Use the taskbar.
- While a black hole shows, it uses about 6 to 15% of one CPU core. Between breaks it uses no CPU and about 5 MB of memory.

## Build From Source

Built from WSL for Windows, with no Visual Studio install needed on the WSL side:

```bash
rustup target add x86_64-pc-windows-msvc
cargo build --release        # target and linker are set in .cargo/config.toml
cargo test --target x86_64-unknown-linux-gnu
```

`.cargo/config.toml` points `rust-lld` at the MSVC and Windows SDK libraries installed on the Windows side. Change those paths if your versions differ.
