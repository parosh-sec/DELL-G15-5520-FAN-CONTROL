# G15 Play

**Thermal monitoring and cooling controls for the Dell G15 5520.** See CPU and GPU temperatures, watch both fans, and switch cooling profiles without opening a terminal. The Windows app also handles the physical G key.

[Download v2.1.0](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/releases/tag/v2.1.0) · [Detailed controls](G15/README.md) · [Hardware tests](G15/SWITCH-TEST.md) · [Build checks](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/actions)

## Pick your installer

| Platform | Download | Compatibility |
| --- | --- | --- |
| Windows x64 | [G15 Play setup (.msi)](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/releases/download/v2.1.0/G15-Play-2.1.0-x64.msi) | Dell G15 5520 with BIOS **1.43.0** for hardware control |
| Ubuntu / Debian amd64 | [G15 Play (.deb)](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/releases/download/v2.1.0/g15-play_2.1.0_amd64.deb) | Experimental. Requires glibc 2.35+, OpenGL and X11 or Wayland |

Each installer includes the dashboard, hardware helper and a menu shortcut. You only need the installer for your platform. No separate CLI download, launcher scripts, Rust or Python installation is required.

> [!IMPORTANT]
> **Linux support is experimental.** Monitoring depends on available kernel sensors. Preset changes require an advertised, writable ACPI platform profile on a Dell G15 5520. Game Shift, physical G-key handling, Smart, manual boost, active fan curves, the tray and automatic startup are unavailable. Linux has not been tested on a physical G15.

## Install on Windows

1. **Upgrading from the portable version?** Turn off **Details → Settings → Start in tray at Windows sign-in** in the old copy. Exit it from the tray. Close other fan controllers too.
2. Download and double-click **G15-Play-2.1.0-x64.msi**. Follow the setup wizard. Windows installs the app in `C:\Program Files\G15 Play`.
3. Search for **G15 Play** in Start and open it. Approve the administrator prompt for access to Dell's WMI interface. The app requests permission automatically at launch. Declining closes the app. The installer and app are unsigned, so Windows may display an unknown publisher warning.
4. Wait for live readings. Open **Details → Overview** to confirm the model, BIOS and active profile before changing cooling. If you want background operation, select **Run in tray** or enable startup in **Details → Settings**.

Use the Start menu entry from now on. A portable copy can remain on disk. Avoid starting both. The installed version uses the same saved curve for the same Windows account.

## Install on Linux

Open the downloaded Debian package with your software installer. On Ubuntu or Debian you can also run this from the download directory to resolve dependencies automatically.

```sh
sudo apt install ./g15-play_2.1.0_amd64.deb
```

Open **G15 Play** from the applications menu or run `g15-play` as your normal user. If a preset is read-only, use system power settings. The installer leaves kernel permissions unchanged.

## Using the dashboard

| Goal | What to do |
| --- | --- |
| Monitor temperatures | Hover over History to inspect the last two minutes. Switch between temperatures and fan speeds. |
| Choose a preset | Select Battery, Quiet, Balanced or Performance. On the tested BIOS, Performance selects Dell's balanced-performance preset. |
| Play a game on Windows | Connect AC power and press **G** or click G Mode. Check confirmation in Activity. Press again to return. Firmware controls the actual clocks and fan speeds. |
| Automate cooling on Windows | Choose **Smart** to add cooling as temperatures rise. |
| Tune each fan on Windows | Open **Custom → Curve** or **Fixed**. Link the fixed sliders or adjust them separately. Save stores the curve. **Apply cooling** activates the draft. Select a preset to stop custom control. |
| Keep monitoring on Windows | Select **Run in tray**. Left-click the lime G to reopen. Right-click for Open, Game Shift or Exit. Closing the window exits the app. |
| Inspect a reading | Open **Details** for processor load, sensors, settings and activity. **Esc** returns to controls. **F11** toggles full screen. |

## How it works

The Rust dashboard runs a local helper for sensor reads and control requests. Windows uses Dell WMI and system processor counters. The helper checks the laptop model, BIOS and controller state before allowing writes. It checks firmware responses after changes. Smart and Custom add boost on top of Dell cooling. Zero boost leaves the firmware in control. Fan percentages use measured RPM relative to the reported maximum.

Linux reads procfs and sysfs, including hwmon sensors and ACPI profiles. The helper checks available profile choices and reads the result back. Linux does not write raw fan registers.

## Troubleshooting

- **A GPU temperature is missing.** Dell sometimes returns 30 °C when the GPU may be asleep. The dashboard temporarily labels a previous sample as Last. On AC power, **Details → Sensors → Check NVIDIA** makes a one-time request that may wake the GPU.
- **Modes are unavailable.** Confirm the model, BIOS, administrator approval and any competing control software. Check Activity for the latest result. After BIOS or driver changes, recheck compatibility.
- **Cooling looks wrong after an interrupted session.** Stop heavy workloads. Select Balanced and verify fan speeds. If the helper cannot confirm restoration, restart and check Dell settings before resuming.
- **A shortcut launches the old copy.** Exit the portable app, disable its startup option and open the installed app through Start. Enable sign-in again from the installed version.

## Update or uninstall

Exit the running app first. Install a newer MSI or Debian package over the previous installed version. On Windows, disable startup before uninstalling via **Settings → Apps → Installed apps → G15 Play**. On Linux use your software manager or `sudo apt remove g15-play`. Saved curves remain in `%LOCALAPPDATA%\.g15-play-curve.json` or `~/.g15-play-curve.json`.

## Verify the download

Download [SHA256SUMS.txt](https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL/releases/download/v2.1.0/SHA256SUMS.txt) and compare the matching line with the result for your installer.

```powershell
Get-FileHash .\G15-Play-2.1.0-x64.msi -Algorithm SHA256
```

```sh
sha256sum g15-play_2.1.0_amd64.deb
```

## Build and test

Install stable Rust with rustfmt and Clippy. Windows MSVC needs the Windows SDK with `rc.exe` on PATH. GNU builds use MinGW with `windres`. See the [CI workflow](.github/workflows/build.yml) for Ubuntu dependencies and installation tests.

```sh
cd G15
cargo fmt --check
rustfmt --edition 2021 --check src/session.rs
cargo clippy --locked --all-targets --features desktop -- -D warnings
cargo test --locked --features desktop
cargo build --release --locked --features desktop
```

From `G15`, run `./packaging/windows.ps1` in PowerShell 7 on Windows or `bash packaging/debian.sh` on Debian/Ubuntu amd64. Packages appear in `target/packages`. The Windows script downloads WiX 3.14.1 and verifies its SHA-256 digest. The CLI remains available for [diagnostics](G15/README.md#diagnostics).

Independent project, unaffiliated with Dell. [MIT license](LICENSE).
