# Early Access LOQVerse 0.1

![Four mode icons](assets/mode-icons.svg)

Windows Installer and Cargo use build 0.7.1 so this preview can upgrade the earlier 0.7.0 package. The existing Program Files folder, settings location and helper service name are retained.

An independent Rust dashboard for Lenovo LOQ laptops on Windows 11 x64. Originally developed on a LOQ 15IRX9. Other generations are experimental. The dashboard reads the model, processor, graphics and Windows drive from the current computer. The laptop illustration is representative. Demo mode uses sample hardware.

**This is a build-only preview.** See [RELEASE.md](RELEASE.md) for the hardware checklist, signing and GitHub publishing instructions. See [THIRD_PARTY.md](THIRD_PARTY.md) for attributions.

## Install

1. Download `Early-Access-LOQVerse-0.1-x64.msi` and open it. The local preview installer is unsigned. Verify the file and its source before approving the Windows installation prompt.
2. Launch **Early Access LOQVerse 0.1** from Start as a standard user. Open one live dashboard at a time.
3. To remove both the dashboard and helper, quit LOQ-Verse from the tray and uninstall it from **Settings → Apps → Installed apps**.

The installer places both executables and font licenses in Program Files. It registers **LoqVerseHelper**, an automatic Windows service running as LocalSystem. The service blocks while idle. It accepts a local connection from the installed dashboard for CPU temperature, active thermal mode and four preset requests, plus bounded Custom power and fan settings, supported Lenovo device options and reversible service controls. It does not accept arbitrary WMI methods or shell commands. No additional driver, network account or background dashboard is required.

## Navigation

The permanent sidebar opens Home, Keyboard, Power & fans, Dashboard, Display, Battery, Diagnostics and Settings. Home retains the central animated ring, thermal modes, individual readings and sample history, with the supplied transparent LOQ photo, the current desktop wallpaper on its screen and a reflection. The Keyboard view previews four-zone lighting, firmware and software effects, local presets and custom sequences. Select Apply lighting to send an effect. F11 toggles fullscreen. Sampling continues while the preview is open.

Settings saves your choice to show a small LOQ-Verse desktop popup on mode changes, show the Windows wallpaper on the laptop image, and keep the dashboard above other windows. It also offers a separate, reversible option to disable the Lenovo Fn and function keys service after an explicit confirmation. Disabling that service may affect Fn shortcuts. The installer restores the service on uninstall if LOQ-Verse disabled it.

### Device pages

- **Dashboard** combines CPU, GPU, board, battery, RAM and disk readings with graphics and charging options. Hybrid/Discrete and integrated GPU policy require matching Lenovo interfaces and AC. Confirm changes after saving work. A restart may be needed. Select one of Hybrid, iGPU Only, Hybrid-Auto and dGPU where reported. Switching to or from dGPU prompts for restart now or later. The restart command does not force applications to close.
- **Display** previews the primary display, offers modes from Windows and reverts unconfirmed changes after 15 seconds. Brightness requires a single compatible internal panel. The preview uses the desktop wallpaper.
- **Battery** shows charge, signed flow, observed extrema, capacities, wear, cycle count and dates as available. Flow extrema cover samples collected with detailed sensors active. Time on battery starts at the first observed disconnected sample. Charging, USB and startup options require the corresponding Lenovo interfaces.
- **Diagnostics** lists detected hardware and providers, live values, capability availability and shared power readings. Reports are written locally. No serial number fields are requested. Review reports before sharing.
- **Settings** includes startup and tray choices, mode restoration, power plans, sensor and graph intervals, temperature units, a floating sensor window with fullscreen or executable filters, event icons, app backdrop, accents, backup, reset, logging and opt-in GitHub checks. The interface is English, dark and OpenGL-based. Files live in `%LOCALAPPDATA%\LOQ-Verse`. Settings backups include preferences, excluding firmware state and keyboard presets. Disable PATH integration before uninstall if you opted in. With CLI enabled, `loq-verse.exe --status` prints the last saved sample when stdout is redirected. The latest sample is also in `status.txt`. Tray mode suspends dashboard sampling.
- **Lenovo software** can stop and disable Hotkeys, Vantage or ImController separately after confirmation. Other Lenovo features may stop. Restore from Settings before uninstall. LOQ-Verse also attempts to restore services it disabled during normal removal. Scheduled tasks and unrelated processes are left alone.

### Clock offsets and shortcuts

The Dashboard queries P0 graphics and memory offsets using [NVIDIA NVML](https://github.com/NVIDIA/go-nvml/blob/main/pkg/nvml/nvml.h). Enable detailed sensors and NVIDIA monitoring. Each slider appears only when a single NVIDIA adapter reports a readable current value, supported range and setter. Increases require AC. The helper independently checks the previous value, current limits and a software ceiling of +100 MHz core and +250 MHz memory. These ceilings do not guarantee stability. Save work before changing one offset at a time. Other tuning utilities may conflict. Review changes, use Reset to 0 to request stock offsets, and check the subsequent reading. No voltage settings or automatic overclock reapplication. A failed readback triggers a best-effort rollback.

Settings → Smart keys & notifications supports mode icon previews, Fn Lock with compatible EnergyDrv, temporary unlock when holding Alt, Ctrl or Shift, and optional actions for Fn+F9, Fn+Print Screen, Fn+N, Fn+R, Fn+F4 and Fn+F8. Start with the default assignments. The Lenovo utility code must reach the service. Hardware actions and Lenovo Hotkeys may also fire. Refresh cycle filters apply only to LOQVerse and use the primary display at its current resolution. The microphone action targets the default communications input. The airplane shortcut opens Windows settings.

Display can copy a selected brightness to both power sources on all enumerated Windows plans after confirmation. This is a one-time change.

## Modes

**Live mode changes the laptop's actual thermal preset.** The app reads Lenovo's current mode on launch and about four times per second, including changes made with Fn + Q. A click requests Quiet, Balanced, Performance or Custom. The indicator follows the mode returned by firmware. Performance and Custom require AC power. Selecting Custom activates the existing firmware preset. On AC power, use Power & fans to edit the limits reported by your firmware or select full fan speed. Review the staged changes and select Apply. Changes are confirmed in sequence. The helper checks the previous value and confirms changes by reading the setting back. Unavailable settings show a dash. Windows power plan synchronization is opt-in.

The helper checks Lenovo manufacturer and LOQ family or product version, then queries GameZone for a valid thermal mode. Custom controls require compatible firmware and readable limits. Older systems may support read-only fan speeds. A supported RGB HID collection enables the four-zone editor. Otherwise a compatible white keyboard reports its available brightness levels through Lenovo EnergyDrv. If neither interface responds, only a firmware shortcut hint appears. Settings → Detected hardware shows the current device. If mode information is unavailable, check that the installed app is running and the helper service is active. A standalone development build cannot use the installed helper.

**Demo mode** uses simulated numbers and visual transitions only. Run `demo.cmd` from the source tree or use PowerShell.

```powershell
& "$env:ProgramFiles\LOQ-Verse\loq-verse.exe" --demo
```

## Readings

| Display | Source and limits |
| --- | --- |
| CPU | Windows time counters, Intel RAPL package power and Lenovo WMI temperature. Usage and watts need a second sample. Firmware temperature can differ from the hottest core. |
| GPU | The first NVIDIA device through the driver's system NVML library. If NVML is unavailable the app can still identify a Windows display adapter, but GPU telemetry may be unavailable. Polling may keep the discrete GPU awake. |
| System SSD | Space on the Windows volume. The app resolves the volume to a physical disk before querying its temperature. |
| Charger input | AC connection status from Windows. Watts require a valid Windows input meter or a unique, explicitly labeled live input-power sensor from HWiNFO shared memory or LibreHardwareMonitor. The tested LOQ returned zero with no input meter type, so watts remain unavailable. Battery charge rate, adapter rating and CPU plus GPU watts cannot establish total adapter draw. |

Missing data shows dashes. If LibreHardwareMonitor already exposes its WMI namespace at launch, it can supply fallback CPU readings and a uniquely matched NVMe temperature. LOQ-Verse does not start that program.

At default settings graphs keep 61 samples over about a minute. The worker checks native temperatures every 250 ms. A change of at least 5 °C between consecutive probes updates only the affected temperature early. Other values and history follow the selected cadence. Actual sensor refresh rates vary. Closing to the tray pauses dashboard sampling while keeping mode detection and hotkey notifications active. Click the tray icon to reopen or right-click and choose Quit to stop the app. The installer registers automatic tray startup at Windows sign-in. Each user can turn it off in Settings. The Windows helper starts at boot. Mode and hotkey icons use a transparent topmost window independent of dashboard rendering.

### Charger input

The MSI requests administrator approval for the protected helper. Elevated access cannot create a missing power measurement. The installed helper checks Windows input meter capabilities and individually named Energy Meter input channels without HWiNFO. Platform power (PSYS), when available, is reported separately under Diagnostics. No AC reading has been confirmed on the 15IRX9. To check optional sources, start HWiNFO Sensors, enable Shared Memory Support if available, and open Diagnostics → Power sources. The separate Share with HWiNFO setting sends LOQ-Verse readings out. It is not needed to read watts. Only fresh, positive W readings explicitly identified as adapter input are candidates. Ambiguous readings stay unavailable. No driver is bundled or installed.

## Build the installer

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools and a Windows SDK. From the repository root in an **x64 Native Tools Command Prompt**, run the following command.

```bat
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File installer\build.ps1
```

The script runs locked tests, builds both binaries and downloads the pinned WiX 3.14.1 tools into `target` for packaging. It verifies the archive's SHA-256 before extraction. The Windows Installer service must be available for MSI validation. Output is in `target\release`. Distribute the MSI as a release asset and keep the Rust sources, Cargo.lock, fonts, licenses and installer scripts in the repository. Increment the Cargo package version for each release.

## Development tests

```bat
cargo test --locked
cargo build --locked --release --bins
cargo run --locked --release -- --demo
cargo run --locked --release
```

On the target laptop, run `cargo test --locked local_ -- --ignored --skip local_lenovo_temperature --nocapture` to check the system volume, disk temperature and CPU package counter. The optional `local_lenovo_temperature` test exercises direct WMI access and requires an elevated developer shell. Automated tests do not change firmware modes.

For a manual installed test, record the current mode on AC, select another mode, confirm the indicator and restore the original mode. Check external changes with Fn + Q. Verify that closing and reopening the app preserves the laptop's current mode.

## References

The [Lenovo Legion Toolkit sensor controller](https://github.com/LenovoLegionToolkit-Team/LenovoLegionToolkit/blob/master/LenovoLegionToolkit.Lib/Controllers/Sensors/SensorsController.cs) and [mode feature](https://github.com/LenovoLegionToolkit-Team/LenovoLegionToolkit/blob/master/LenovoLegionToolkit.Lib/Features/PowerModeFeature.cs) informed the Lenovo WMI integration. See Microsoft's [Windows power meter documentation](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/powermeterprov/win32-powermeter) for meter types. Manrope and Space Grotesk licenses are included in `fonts`.



The installer includes four mode-colored system icon sets. Power & fans shows two firmware-scaled fan gauges and mode-colored controls. An optional confirmation can disable Lenovo Hotkeys on this laptop. It may affect Fn shortcuts. Restore it from Settings. Uninstall restores it if LOQ-Verse disabled it.

