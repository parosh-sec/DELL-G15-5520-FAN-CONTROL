# Validation notes

On one Dell G15 5520 (Core i5-12500H, BIOS 1.43.0), the Windows controller recorded the following request-to-confirmation times during development. These are single samples from before release cleanup. They measure firmware readback, not time to reach the target RPM.

| Selection | Time |
| --- | ---: |
| Battery | 679 ms |
| Quiet | 528 ms |
| Balanced | 633 ms |
| Performance | 582 ms |
| Smart | 569 ms |
| Custom curve | 228 ms |
| Fixed boost | 268 ms |
| Return to Performance | 849 ms |
| Game Shift on | 797 ms |
| Game Shift off | 710 ms |

The physical G key toggled Game Shift both ways. Left-click restored the dashboard and right-click opened the tray menu. These observations do not establish compatibility with another BIOS.

## Checking a new build

1. Run the automated checks in the root README. Extract both executables together. Check the version and read-only status before requesting a mode.
2. On the supported Windows laptop, quit other controllers and compare idle readings in Details with the helper. Wait for two CPU samples. Record the active profile.
3. On AC power, check preset confirmation in Activity and both tachometers. Toggle G twice and verify the original preset returns. Check that closing an active Smart session releases boost. Stop if confirmation fails.
4. On Linux, compare status with the kernel sensor files and profile choices. Check that a read-only account cannot change a profile. If profile access is available, verify an advertised selection and restore the original through system settings.

Linux hardware behavior remains unverified. Automated tests use fixtures for profile changes and never establish fan behavior on a physical machine.
