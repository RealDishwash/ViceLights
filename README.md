# ViceLights

A small GTA VI mod that makes Windows Dynamic Lighting devices follow the game: monitors, keyboards, mice and anything
else Windows 11 lists under **Settings > Personalisation > Dynamic Lighting**.

> **Early version.** It works in the game on Windows 11 with one Dynamic Lighting monitor. Other devices have not been
> tried yet.

| In the game | The lights |
|---|---|
| Wanted | Red on the left and blue on the right, taking turns. Faster with more stars |
| Low health | A red pulse |
| Dead | Fade to black |
| Anything else | A soft glow for the time of day: blue at night, pink and orange at sunset |
| Pause menu and loading | A pink and turquoise glow |

When you leave or close the game, Windows takes the lights back.

**Flashing lights:** the police effect goes round at most twice a second. If you are sensitive to flashing, set
`Police=0` and `LowHealth=0`.

## Install

You need Windows 11, GTA VI 1.0.2.1 (the Xbox Series build) in a runner that loads `.asi` plugins, and
[ViceHook](https://github.com/0x000NULL/vicehook) or [VISE](https://github.com/letilav0/VISE) with its ViceHook layer.
Story mode only.

1. Download the zip from [Releases](https://github.com/RealDishwash/ViceLights/releases/latest) and put `ViceLights.asi`
   and `ViceLights.ini` in the folder with your other `.asi` plugins (`plugins` for VISE).
2. In Windows, turn on **Use Dynamic Lighting on my devices** and **Compatible apps in the foreground always control
   lighting**.
3. If the maker's own lighting app is running, let it leave the lights to Windows.

Settings are in `ViceLights.ini` and apply while the game runs. If nothing lights up, look for `[ViceLights]` in
`ViceHook.log` or `vise.log`: it says which devices it found.

## Build

With Rust on Windows:

    cargo build --release

Then rename `target\release\vice_lights.dll` to `ViceLights.asi`.

- `src/scene.rs` has the effects. They are plain functions, and `cargo test` checks them on any system.
- `src/plugin.rs` reads the game. It only reads, and changes nothing in the game or the save.
- `src/lights.rs` drives the lights from a thread of its own, through Windows' `LampArray`.
- `test/` has the stand-in for ViceHook, which plays a short made-up game.

## Credits

Function ids come from [ViceHook](https://github.com/0x000NULL/vicehook)'s `natives.h` (MIT). Most of this code was
written by an AI coding agent. Not connected to Rockstar Games or Take-Two.

MIT licence.
