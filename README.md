# Lumi

A Dynamic Island for Windows, written in Rust. It's a plain Win32 window drawn with DirectComposition and Direct2D, so there's no UI framework in the way.

## Run

```
cargo run              # notch, attached to the top of the screen
cargo run -- --pill    # floating pill
```

Needs Rust (MSVC toolchain) and the Visual Studio C++ build tools.

## Weather

Put your city on the first line of `%APPDATA%\Lumi\city.txt`. It shows in the open notch, in Celsius or Fahrenheit following Windows' regional settings, and refreshes every 30 minutes.

## Controls

- Hover: expand
- Left click: pin open or closed
- Right click: quit

## Source

- `main.rs`: DPI setup and the event loop
- `window.rs`: the window, input, click-through, monitor and DPI changes
- `gfx.rs`: D3D11, swap chain, DirectComposition, drawing
- `island.rs`: island state, sizes and shape
- `clock.rs`: formatted time and date, minute timer maths
- `motion.rs`: the bouncy clock animation
- `weather.rs`: Open-Meteo weather on a background thread (WinHTTP)
- `gfx/icons.rs`: the weather icons
- `spring.rs`: the spring behind every animation

## Not done yet

- Not hand-tested on a live desktop
- Doesn't draw over exclusive-fullscreen apps
- Doesn't re-assert topmost when another topmost window covers it
- No recovery after a GPU reset
- Only widgets are the clock and the weather
- Style is only picked with `--pill`; no settings yet
