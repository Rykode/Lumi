# Lumi

A Dynamic Island for Windows, written in Rust. It's a plain Win32 window drawn with DirectComposition and Direct2D, so there's no UI framework in the way.

## Run

```
cargo run              # notch, attached to the top of the screen
cargo run -- --pill    # floating pill
```

Needs Rust (MSVC toolchain) and the Visual Studio C++ build tools.

## Weather

Put your city on the first line of `%APPDATA%\Lumi\city.txt`. It shows in the open notch, in Celsius, and refreshes every 30 minutes.

## Controls

- Hover: expand into the dashboard (clock and week, weather, CPU and memory, music)
- Music buttons: previous, play/pause, next for whatever app is playing (any app that shows in Windows' media controls)
- Left click: pin open or closed; on the weather card, set your city
- Right click: quit

## Source

- `main.rs`: DPI setup and the event loop
- `window.rs`: the window, input, click-through, monitor and DPI changes
- `gfx.rs`: D3D11, swap chain, DirectComposition, text drawing (`gfx/dashboard.rs` draws the cards)
- `island.rs`: island state, sizes and shape
- `clock.rs`: formatted time and date, week number, minute timer maths
- `dashboard.rs`: where the three cards sit, greeting, uptime text
- `system.rs`: CPU, memory and uptime readings
- `media.rs`: what's playing (Windows media session), cover art, button presses
- `motion.rs`: the bouncy clock animation
- `weather.rs`: Open-Meteo weather on a background thread (WinHTTP)
- `gfx/icons.rs`: the weather icons
- `spring.rs`: the spring behind every animation

## Not done yet

- Not hand-tested on a live desktop
- Doesn't draw over exclusive-fullscreen apps
- Doesn't re-assert topmost when another topmost window covers it
- No recovery after a GPU reset
- Only the dashboard's cards: clock, weather, system, music
- Style is only picked with `--pill`; no settings yet
