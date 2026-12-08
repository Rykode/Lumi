# Lumi

A Dynamic Island for Windows. Native Rust: a raw Win32 window rendered with
DirectComposition + Direct2D/DirectWrite. No UI framework, so every pixel and
every window behaviour is yours.

## Run

```
cargo run            # debug
cargo run --release  # no console window, LTO
```

Needs Rust (MSVC toolchain) and the Visual Studio C++ build tools.

## Controls (starter)

| Action | Result |
|---|---|
| Hover the pill | Expands with a spring animation |
| Left click | Pin open / unpin |
| **Right click** | **Quit** (no taskbar button or tray icon yet) |

## Layout

| File | Job |
|---|---|
| `src/main.rs` | DPI setup, event loop (blocks when idle, vsync'd when animating) |
| `src/window.rs` | Borderless topmost no-focus window, input, click-through region, DPI/monitor changes |
| `src/gfx.rs` | D3D11 device, premultiplied-alpha swap chain, DirectComposition, Direct2D drawing |
| `src/island.rs` | Island state, sizes, targets (pure logic, in DIPs) |
| `src/spring.rs` | Damped spring used for all animation |

## How it works

- **Window**: `WS_POPUP` with `NOREDIRECTIONBITMAP | TOPMOST | TOOLWINDOW | NOACTIVATE`.
  No GDI surface, no taskbar entry, never steals focus.
- **Transparency**: a composition swap chain with `DXGI_ALPHA_MODE_PREMULTIPLIED`
  attached to the window through a DirectComposition visual.
- **Click-through**: the window is fixed-size, but `SetWindowRgn` clips it to the
  animated pill each frame, so clicks outside the pill reach the apps below.
- **Animation**: springs on width and height (slightly under-damped for overshoot).
  The loop uses `GetMessage` while idle, so it uses no CPU at rest.

## Known gaps / next steps

- Click-through, hover and DPI changes were not hand-tested on a live desktop yet.
- Does not draw above exclusive-fullscreen apps; no fullscreen detection yet.
- Topmost is set at start and on each relayout, but not re-asserted when another topmost window covers the island.
- No device-lost recovery (GPU reset / driver update) yet.
- No widgets: replace the placeholder "Lumi" label in `Gfx::draw`.
- Ideas: media (GSMTC), notifications, tray icon, blur/shadow, multi-monitor choice.
