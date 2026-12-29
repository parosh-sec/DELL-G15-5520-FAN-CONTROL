# G15 Play

## Windows quick start

Install the Windows MSI, open **G15 Play** from Start and approve the administrator prompt. Quit the old tray controller first. Opening the window reads the current settings. Choose **Run in tray** to hide the window while keeping cooling and the physical G key active. Left-click the G15 tray icon to return. Closing the window exits the app.

## Tray and sign-in

Select **Run in tray** for a single background session. The app hides once sensor readings, the G key and tray are ready. The lime G icon opens the dashboard with a left click. Right-click for Open, Toggle Game Shift or Exit.

For future sign-ins, go to **Details → Settings** and enable **Start in tray at Windows sign-in**. Windows still asks for administrator permission. Clear the checkbox before uninstalling. If you used portable startup, turn it off there before enabling it in the installed app.

## Device details

- **Overview** shows the hardware, cooling profile, Game Shift and physical key status. Hover over either temperature trace to inspect a sample. Each fan bar uses measured RPM and its reported maximum.
- **Processors** shows the load and reported frequency for each logical processor. Load is calculated over the same roughly three-second interval for every thread using changes in Windows user and privileged CPU time. The first interval is needed before load appears. MHz is a Windows-reported counter, which may differ from the instantaneous clock. The thread numbers are display labels. The smaller IDs come from Windows.
- **Sensors** opens on Thermals for live temperatures, fan RPM and boost levels. Profiles explains the cooling presets. Raw data contains firmware identifiers and the last full Dell scan. Its timestamp shows when readings were collected. Full scans pause during app-controlled cooling. Scroll the lists with the wheel or scrollbar. On Windows, **Check NVIDIA** in Thermals makes one temperature request on AC power. This may wake the GPU briefly. A 30-second cooldown limits repeated requests. No NVIDIA checks run automatically. Cached values are display-only and never drive fan control.
- **Activity** shows mode requests, confirmation times, boost changes and the latest Game Shift session. Copy session log puts up to 60 events on the clipboard.
- **Settings** includes the optional Windows startup switch and a guide to each cooling mode.

F11 toggles full screen. Escape leaves full screen first. Press Escape or choose Back to controls to return to the current editor without losing draft changes.

## Windows cooling modes

- Battery, Quiet, Balanced and Performance select persistent Dell presets. Performance is the Balanced Performance preset advertised by this BIOS.
- G Mode requests Dell Game Shift and its special performance profile on AC. Press the physical G key or click the large G again to return. A normal exit restores the previous Dell preset. Firmware determines actual clocks and RPM.
- Smart temporarily selects Balanced. It compares CPU temperature to GPU temperature plus 5 °C and uses the higher number. At 65, 75, 85 and 92 °C it requests 20, 40, 70 and 100 units of extra cooling respectively. The lower stages wait for three samples. The upper stages respond immediately. Reductions wait ten seconds. These are app tuning choices, independent of Dell temperature limits.
- Custom opens your last editor. History, Curve and Fixed are always available. Curve edits each fan independently. Copy duplicates the selected curve once. Fixed starts with linked sliders. Unlink to control each separately, and link again to use the CPU value for both. The curve uses the hotter chip. Reductions wait for a 3 °C drop lasting eight seconds. Save curve persists the draft locally. Apply cooling starts it on Balanced. Click any Dell preset to leave app-controlled cooling.
- A boost of 0 leaves Dell in control. Boost is an extra request, independent of the RPM display. The dials calculate actual percentages from tachometer readings and Dell's maximum RPM.
- History shows the last two minutes. Hover to compare readings. The dashboard leaves a gap when Dell returns 30 °C for the GPU because this can be a standby placeholder. The original reading remains in Raw data. A grey dial marked Last shows the most recent valid sample for up to two minutes. After that the display says N/A. A 30 °C report alone cannot confirm that the GPU is off. Details is a full page. Use Back to controls or Escape to return without losing drafts. The blue outline indicates a pending mode. Details reports time from request to confirmed sample, including helper startup and cleanup. The controller checks at roughly 45 ms, 200 ms, 400 ms and one second as needed, plus WMI latency. Actual changes can take longer.

## Recovery

On Windows, select Balanced to leave app-controlled cooling. Exit from the window or tray and confirm fan RPM and profile. A disconnected helper attempts cleanup during a controlled shutdown. A crash or power loss can interrupt restoration. If cooling behaves unexpectedly, stop the workload, restart and check Dell settings before continuing. Avoid running multiple controllers. Windows writes require the Dell G15 5520 with BIOS 1.43.0 and compatible WMI resources.

## Linux quick start (experimental)

Install the amd64 Debian package and open **G15 Play** from the applications menu. Use an ordinary desktop session with X11 or Wayland and OpenGL. The dashboard locates its own helper. Run `/usr/lib/g15-play/g15ctl status` for a read-only diagnostic.

Linux uses /proc/stat and available sysfs readings. Missing channels depend on loaded drivers. Check `/usr/lib/g15-play/g15ctl profiles` for available settings. On a Dell G15 5520 with write access to /sys/firmware/acpi/platform_profile, choose an advertised preset. The helper verifies the selected profile after writing. If unavailable, use system power settings. Manual boost, Smart, Game Shift, tray and startup integration are unavailable on Linux. Curve edits are previews. Linux hardware support has not been tested on a physical laptop.

## Diagnostics

The helper is installed in `C:\Program Files\G15 Play` on Windows and `/usr/lib/g15-play` on Linux. From that directory, use `.\g15ctl.exe --help` in Windows PowerShell or `./g15ctl --help` in a Linux shell. Use `status --json` for a snapshot. The optional `--nvidia` flag can wake an idle GPU. Inspect saved reports for identifying information before sharing.

## G Mode temperature warnings

High readings (CPU 97 °C or GPU 87 °C and above) show a warning while G Mode remains active. Dell firmware retains thermal protection. Game Shift still ends when sensor reads fail, AC is disconnected, firmware verification fails, or a fan reports zero RPM for ten consecutive samples. Check cooling and stop demanding workloads if temperatures remain high. These warning thresholds are app choices.
