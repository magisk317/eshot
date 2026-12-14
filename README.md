# eshot

`eshot` is a native Rust screenshot, pinning, and offline OCR tool for KDE Plasma Wayland.

The project is an independent implementation inspired by the user-facing workflow of
[xushengfeng/eSearch](https://github.com/xushengfeng/eSearch). It is not a GitHub fork and
does not reuse eSearch source code, Vue frontend code, Electron runtime files, branding assets,
or GPL-licensed implementation files. The initial target is KDE/KWin Wayland: screenshots use
KWin `org.kde.KWin.ScreenShot2`, and interactive surfaces use Wayland layer-shell.

The project code is MIT licensed. OCR model archives and other third-party components retain
their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Status

The current MVP includes XDG configuration and retention paths, KWin ScreenShot2 capture,
a layer-shell selection overlay, layer-shell pin surfaces, a KDE tray, KDE global shortcut
registration, PP-OCR v6 small model download and checksum verification, and ONNX Runtime based
det/rec inference with CTC decoding.

## Build on Debian

The runtime target is a KDE Plasma Wayland session with `wlr-layer-shell`, `libxkbcommon-dev`,
Wayland development headers, a Vulkan or OpenGL driver, and Rust 1.95 or newer.

```sh
cargo check --all-targets
cargo test --all-targets
cargo run --bin eshot-wayland-probe
cargo run --bin eshot-kwin-probe
cargo run --bin eshot
```

The KWin probe must be run inside the graphical user session. An SSH shell without the Wayland
and session D-Bus environment is not runtime evidence.
