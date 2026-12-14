# G15 Play

A portable Rust dashboard and command-line helper for the **Dell G15 5520**. Track temperatures and fan speeds, switch cooling profiles and review the last two minutes of thermal history.

[User guide](G15/README.md) · [Hardware validation](G15/SWITCH-TEST.md) · [Downloads](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/releases) · [Build checks](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/actions)

## Compatibility

| Feature | Windows x64 | Linux x86-64 (experimental) |
| --- | --- | --- |
| Temperatures, RPM and processor load | Dell WMI and Windows counters | Available hwmon and procfs data |
| Battery, Quiet, Balanced, Performance | Dell firmware presets | Writable profiles advertised by the kernel |
| Game Shift and physical G key | AC power, F17 on the tested laptop | Unavailable |
| Smart, custom fan curves and fixed boost | Supported | Preview only |
| Tray and launch at sign-in | Optional | Unavailable |

Windows control targets **BIOS 1.43.0** on the G15 5520. Other firmware may expose different controls. Linux hardware support has not been validated on a physical laptop. This is an independent project with no Dell affiliation.

## Get started

When binary packages are available, download the archive for your system and extract it completely. Keep the dashboard and helper together. Quit any other fan controller before starting.

**Windows** — Run `Start G15 Play.cmd` and accept the administrator prompt for Dell WMI access. Check the readings before selecting a mode. Press **G** on AC power to start Game Shift and again to return. Use **Run in tray** to keep monitoring in the background. Left-click the lime G to reopen or right-click for the menu. Enable startup in **Details → Settings**. Disable it before moving or deleting the folder.

**Linux** — Use an X11 or Wayland session with OpenGL and glibc 2.35 or newer. Run `./g15ctl status`, then `./g15-play` as a regular user. Check `./g15ctl profiles` for available settings. If the ACPI profile is read-only, use the desktop power settings. The app does not change system permissions.

## Choosing cooling

- **Balanced** is a good starting point. **Performance** selects Dell's balanced-performance preset on the tested BIOS. Firmware decides actual RPM and clocks.
- **Smart** adds cooling on top of Balanced as temperatures rise. **Custom** allows independent curves or fixed boost with optional linked sliders. Saving a curve stores the draft. **Apply cooling** activates it.
- **Details** includes hardware, processors, sensors, activity and settings. System CPU reports the whole computer. A missing GPU temperature can indicate an ambiguous Dell reading. **Check NVIDIA** makes an explicit request that may briefly wake the GPU.
- To end app-controlled cooling, select a firmware preset and verify the result. If a crash interrupts restoration, stop heavy workloads and check cooling after a restart.

## Build from source

Install stable Rust with rustfmt and Clippy. Windows MSVC builds require the Windows SDK with `rc.exe` on PATH. Windows GNU builds use MinGW with `windres`. On Ubuntu install the development tools, pkg-config, X11 and OpenGL libraries. See the [workflow](.github/workflows/build.yml) for automated checks.

```sh
cd G15
cargo fmt --check
rustfmt --edition 2021 --check src/session.rs
cargo clippy --locked --all-targets --features desktop -- -D warnings
cargo test --locked --features desktop
cargo build --release --locked --features desktop
```

The executables are in `target/release`. For Windows, copy `launcher.cmd` and `tray.cmd` alongside them as `Start G15 Play.cmd` and `Start in tray.cmd`. For a CLI-only build omit `--features desktop`.

The desktop process handles rendering, hotkeys and history. It communicates with a local helper over pipes. The helper reads sensors and checks control requests. Hardware-free tests cover policy and simulated devices. A live NVIDIA test is opt-in. CI builds archives for review without publishing a release.

## License

[MIT](LICENSE). Use the controller only on supported hardware. Recheck profile changes and fan readings after BIOS, driver or OS updates.
