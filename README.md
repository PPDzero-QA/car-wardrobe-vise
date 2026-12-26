# Car Trunk Wardrobe for VISE

Standalone `.asi` port of **Car Trunk Wardrobe** from [`fxceless/bbc-mods`](https://github.com/fxceless/bbc-mods) (`mods/car-wardrobe`) for **VISE** (tested on **Darner** + game build `1.0.2.1`).

Stand behind your Personal Vehicle or last-driven car to see a native 3D **`Wardrobe`** prompt (`INPUT_CONTEXT_X`, works on keyboard/mouse, Xbox, and DualSense). Pressing it opens the game's real Safehouse Wardrobe right at the back of your car.

## Features

- Native 3D floating **`Wardrobe`** prompt behind your Personal Vehicle or last-driven vehicle.
- Opens the game's real Safehouse Wardrobe UI with full savegame persistence.
- **Darner startup safe** — waits until the player ped exists before placing the hook at `+0x4d9dab0`, so Darner's startup allocator lock check runs on untouched bytes.
- **Automatic TLS discovery** — reads the static TLS index from the PE TLS directory and falls back to scanning TLS slots `0..63` for the freeroam script VM context.
- **Live INI reload** — toggle `enabled = 1/0` in `car_wardrobe_vise.ini` without restarting (checked every 2 seconds).

## Installation

1. Copy `car_wardrobe_vise.asi` and `car_wardrobe_vise.ini` into your VISE `plugins/` folder (e.g. `Game\native\plugins\`).
2. Start the game and walk up to the trunk of your personal or last-driven car.
3. Log is written to `plugins\car_wardrobe_vise.log`.

## Configuration (`car_wardrobe_vise.ini`)

```ini
enabled = 1
```

## Building from Source

Requires Rust (`x86_64-pc-windows-msvc`) and MSVC Build Tools.

```powershell
cargo build --release
```

The compiled plugin is written to `target\release\car_wardrobe_vise.dll`. Rename it to `car_wardrobe_vise.asi`.

## Compatibility

- Tested with **Darner** + standalone **VISE** on `game_scarlett_master.exe` build **`1.0.2.1`** (`SizeOfImage = 184995840`, `TimeDateStamp = 0x6AF783D4`).
- Does not require `bbc_mods.dll` or `BBCVIHook`.

## Credits & License

- Ported from [`fxceless/bbc-mods`](https://github.com/fxceless/bbc-mods) (`mods/car-wardrobe`).
- Licensed under **GPL-3.0-or-later** — see [LICENSE](LICENSE).
