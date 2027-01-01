# Early Access LOQVerse 0.2

| ![Home](assets/screenshots/home.png) | ![Dashboard](assets/screenshots/dashboard.png) |
| :---: | :---: |
| ![Power & fans](assets/screenshots/power-fans.png) | ![Keyboard](assets/screenshots/keyboard.png) |
| ![Battery](assets/screenshots/battery.png) | ![Display](assets/screenshots/display.png) |
| ![Settings](assets/screenshots/settings.png) | ![CPU Undervolting](assets/screenshots/cpu-undervolting.png) |

![Four mode icons](assets/mode-icons.svg)

LOQVerse is a Windows 11 x64 control center for Lenovo LOQ laptops. It started on the 15IRX9. Controls depend on the firmware and drivers each laptop exposes.

This is an early access build. Hardware validation is pending. See the [release checklist](RELEASE.md) and [credits](THIRD_PARTY.md).

## Install

1. Download [`Early-Access-LOQVerse-0.2-x64.msi`](https://github.com/Pahul70/LOQVerse/releases) and open it. The local preview installer is unsigned. Verify the file and its source before approving the Windows installation prompt.
2. Launch **Early Access LOQVerse 0.2** from Start as a standard user. A Windows mutex permits one live dashboard per Windows session. Relaunching activates the existing window. Demo uses its own separate instance guard.
3. To remove both the dashboard and helper, quit LOQ-Verse from the tray and uninstall it from **Settings → Apps → Installed apps**.

The installer places both executables and font licenses in Program Files. It registers **LoqVerseHelper**, an automatic Windows service running as LocalSystem. The service blocks while idle. It accepts a local connection from the installed dashboard for CPU temperature, active thermal mode and four preset requests, plus bounded Custom power and fan settings, supported Lenovo device options and reversible service controls. It does not accept arbitrary WMI methods or shell commands. Regular dashboard and Lenovo controls need no additional driver. Optional CPU voltage controls require the official signed PawnIO driver installed separately.

## Updates

Starting with build 0.7.7, LOQVerse checks [GitHub Releases](https://github.com/Pahul70/LOQVerse/releases) once a day while the app is visible. A banner links to newer versions. **Skip this version** dismisses only that release. Nothing downloads or installs automatically.

If you're using an earlier build, install 0.7.7 or later manually once. Under **Settings → About**, choose Daily, Weekly or Manual and select a release channel. New installs and previously unconfigured installs include prereleases. Existing configured feeds retain their preferences. Update checks request public release metadata without sending sensor data or a device ID.

## Navigation

Hover over a header icon for its page name. The bell on the right opens warnings and links to Services.

**Fan curve** appears in Power & fans when Lenovo exposes compatible ten-step tables. Drag vertically to change the shared levels. Firmware fixes the temperature steps. Neighboring points follow to prevent a descending curve. Connect AC, select Custom and apply full speed off before confirming the curve. Load initial curve stages the first reading from this session for review.

**Temporary undervolt test** runs a single-thread calculation for 30 seconds. The helper attempts to restore the previous offset after the test, cancellation, a calculation error, loss of AC, timeout or app disconnect. A freeze or system crash can prevent recovery. A short check cannot establish stability. Manual Apply has no timed rollback.

Home shows live readings and separate CPU and GPU usage graphs covering a minute of history at the default refresh rate. The CPU and GPU dials flank RAM usage, with fan speeds beside RAM and component watts below. Select a thermal mode below the dials. The smaller GPU row above it offers Hybrid, iGPU only, Hybrid Auto and dGPU only. Hover for details. Unavailable options are dimmed. Connect AC and confirm the switch. Changing to or from dGPU only may require a restart. Demo mode only previews selections. Press F11 for fullscreen.

Keyboard shows a full keyboard preview for both white and RGB backlights. White models display only the brightness levels reported by the Lenovo interface. Keyboard offers effects, presets and custom sequences on compatible RGB keyboards. Preview a pattern, then select **Apply lighting** to send it to the keyboard.

### Services and compatibility

The installer starts the helper, which checks the LOQ model, readable Custom controls, GPU limits, Lenovo services and available voltage domains at service startup. Results stay in memory. Services shows the summary and current conflicts. The optional voltage probe is deferred if ThrottleStop, Intel XTU or MSI Afterburner is detected. Voltage editing starts locked and requires explicit opt-in each session. MSI Afterburner, ThrottleStop and Intel XTU block new CPU voltage changes. Starting one during a timed check triggers an attempted rollback. The shared core offset can replace a value set by another utility. It does not tune individual cores.

Use one tuning tool at a time. Close competing apps first. If a Custom profile reverts, check the AC connection and Lenovo services. Service changes require confirmation. Apply spaces out firmware writes and checks the changed settings together after at least two seconds. A mismatch stops the remaining writes. Review the applied values because earlier changes can remain in effect.

### CPU controls

CPU tuning offers Save power, Balanced and Faster for the active Windows power plan. Pick Plugged in or On battery and choose Apply changes. These presets only change Windows energy preference. Expand Fine-tune to adjust boost, or Advanced voltage controls to review undervolting separately. Controls require matching Intel CPUID features, readable policy values and Windows access checks. Other CPUs show no unverified controls. Apply confirms policy readback and attempts rollback on failure. Undo last change is session-only. Changes persist in the Windows plan. Firmware can further restrict their effect. Refresh after switching Windows plans.

Actual core/cache voltage offsets use the optional officially signed PawnIO driver and the embedded IntelMSR 0.2.12 module. The helper checks Intel model support, per-domain OC capability flags and mailbox response status before showing voltage sliders. Unsupported domains stay hidden. The app accepts only -80 to 0 mV, with explicit confirmation, AC required for negative offsets, previous-value checks, readback and attempted rollback on failure. This range does not guarantee stability. No settings are saved or automatically reapplied at boot or resume. Reset to 0 is available per responding domain. Another tuning utility can conflict. BIOS/microcode protection or Windows virtualization may block access even on an Intel CPU with a responsive mailbox. A rejected write hides that control until Refresh. Accepted register readback confirms an offset request, not actual voltage or stability. The helper exposes no arbitrary MSR interface. Driver installation is optional via the official PawnIO website link on the CPU page. Use the official signed edition. Install or update the driver separately, then Refresh. No security settings are modified. The regular dashboard continues to work without PawnIO.

ThrottleStop source code or binaries are not bundled. Windows Settings shortcuts use the native shell URI handler.

### Device pages

- **Power** shows system draw, its recent history and separate adapter input when metered. Click the watts on Home or the gauge in the header. The table tracks current, minimum, maximum and average watts while this page is open. Reset statistics starts a new window. CPU cores and integrated graphics can already be included in CPU package power. Do not sum the rows. Only sensors that report values appear.

- **Dashboard** combines CPU, GPU, board, battery, RAM and disk readings with graphics and charging options. Hybrid/Discrete and integrated GPU policy require matching Lenovo interfaces and AC. Confirm changes after saving work. A restart may be needed. Select one of Hybrid, iGPU Only, Hybrid-Auto and dGPU where reported. A display switch request prompts for restart now or later. If firmware delays confirmation, check the mode after restarting. If only the display switch succeeded, select the desired hybrid mode again after restarting. The restart command does not force applications to close.
- **Display** previews the primary display, offers modes from Windows and reverts unconfirmed changes after 15 seconds. Brightness requires a single compatible internal panel. The preview uses the desktop wallpaper.
- **Battery** shows charge, signed flow, observed extrema, capacities, wear, cycle count and dates as available. Flow extrema cover samples collected with detailed sensors active. Time on battery starts at the first observed disconnected sample. Charging, USB and startup options require the corresponding Lenovo interfaces.
- **Diagnostics** lists detected hardware and providers, live values, capability availability and shared power readings. Reports are written locally. No serial number fields are requested. Review reports before sharing.
- **Settings** includes startup and tray choices, mode restoration, power plans, sensor and graph intervals, temperature units, a floating sensor window with fullscreen or executable filters, event icons, app backdrop, accents, backup, reset, logging and GitHub release notifications. The interface is English, dark and OpenGL-based. Files live in `%LOCALAPPDATA%\LOQ-Verse`. Settings backups include preferences, excluding firmware state and keyboard presets. Disable PATH integration before uninstall if you opted in. With CLI enabled, `loq-verse.exe --status` prints the last saved sample when stdout is redirected. The latest sample is also in `status.txt`. Tray mode suspends dashboard sampling.
- **Lenovo software** can stop and disable Hotkeys, Vantage or ImController separately after confirmation. Other Lenovo features may stop. Restore from Settings before uninstall. LOQ-Verse also attempts to restore services it disabled during normal removal. Scheduled tasks and unrelated processes are left alone.

### Clock offsets and shortcuts

The Dashboard queries P0 graphics and memory offsets using [NVIDIA NVML](https://github.com/NVIDIA/go-nvml/blob/main/pkg/nvml/nvml.h). Enable detailed sensors and NVIDIA monitoring. Each slider appears only when a single NVIDIA adapter reports a readable current value, supported range and setter. Increases require AC. The helper independently checks the previous value, current limits and the lower of the driver limit and recognized Lenovo P0 limits, capped at +200 MHz core and +400 MHz memory. Without a usable Lenovo pair, LOQVerse falls back to at most +100 MHz core and +200 MHz memory. These ceilings do not guarantee stability. Save work before changing one offset at a time. Other tuning utilities may conflict. Review changes, use Reset to 0 to request stock offsets, and check the subsequent reading. No voltage settings or automatic overclock reapplication. A failed readback triggers a best-effort rollback.

Settings → Controls → Smart keys & notifications supports mode icon previews, Fn Lock with compatible EnergyDrv, temporary unlock when holding Alt, Ctrl or Shift, and optional actions for Fn+F9, Fn+Print Screen, Fn+N, Fn+R, Fn+F4 and Fn+F8. Start with the default assignments. The Lenovo utility code must reach the service. Hardware actions and Lenovo Hotkeys may also fire. Refresh cycle filters apply only to LOQVerse and use the primary display at its current resolution. The microphone action targets the default communications input. The airplane shortcut opens Windows settings.

Display can copy a selected brightness to both power sources on all enumerated Windows plans after confirmation. This is a one-time change.

## Modes

**Live mode changes the laptop's actual thermal preset.** The app reads Lenovo's current mode on launch and about four times per second, including changes made with Fn + Q. A click requests Quiet, Balanced, Performance or Custom. The indicator follows the mode returned by firmware. Performance and Custom require AC power. Selecting Custom activates the existing firmware preset. On AC power, use Power & fans to edit the limits reported by your firmware or select full fan speed. Review the staged changes and select Apply. Changes are confirmed in sequence. The helper checks the previous value and confirms changes by reading the setting back. Unavailable settings show a dash. Windows power plan synchronization is opt-in.

The helper checks Lenovo manufacturer and LOQ identity, including 83LK and 83S0 machine types. It reads GameZone SmartFan or ThermalMode and uses the supported thermal mode mask when available. On Essential variants without a readable GameZone mode, it checks for EnergyDrv ITS support and a recognized current mode before offering Quiet, Balanced and Performance. Services shows the startup detection result. Support varies by firmware. Custom controls require compatible firmware and readable limits. Older systems may support read-only fan speeds. A supported RGB HID collection enables the four-zone editor. Otherwise a compatible white keyboard reports its available brightness levels through Lenovo EnergyDrv. If neither interface responds, only a firmware shortcut hint appears. Settings → About → Detected hardware shows the current device. If mode information is unavailable, check that the installed app is running and the helper service is active. A standalone development build cannot use the installed helper.

When a fan returns zero or an invalid speed, the helper checks the alternate Lenovo WMI sensor. Diagnostics lists the responding source for each fan. Both sensors can report zero at idle. The fallback has not been confirmed on a 15AHP10. The slider thumb stays on the track when a preset reports a value outside the Custom range. The label retains the reported value until edited.

**Demo mode** uses simulated numbers and visual transitions only. Run `demo.cmd` from the source tree or use PowerShell.

```powershell
& "$env:ProgramFiles\LOQ-Verse\loq-verse.exe" --demo
```

## Readings

Minimizing the window or closing it to the tray pauses dashboard rendering, graph sampling and keyboard previews. Mode and hotkey detection continues at a lightweight cadence. Hardware lighting effects already applied remain active. The floating sensor display refreshes with sensor updates. The installer closes old dashboard processes before replacing application files.

| Display | Source and limits |
| --- | --- |
| CPU | Windows time counters, Intel RAPL package power and Lenovo WMI temperature. Usage and watts need a second sample. Firmware temperature can differ from the hottest core. |
| GPU | The first NVIDIA device through the driver's system NVML library. If NVML is unavailable the app can still identify a Windows display adapter, but GPU telemetry may be unavailable. Polling may keep the discrete GPU awake. |
| System SSD | Space on the Windows volume. The app resolves the volume to a physical disk before querying its temperature. |
| Charger input | AC connection status from Windows. Watts require a valid Windows input meter or a unique, explicitly labeled live input-power sensor from HWiNFO shared memory or LibreHardwareMonitor. The tested LOQ returned zero with no input meter type, so watts remain unavailable. Battery charge rate, adapter rating and CPU plus GPU watts cannot establish total adapter draw. |

Missing data shows dashes. If LibreHardwareMonitor already exposes its WMI namespace at launch, it can supply fallback CPU readings and a uniquely matched NVMe temperature. LOQ-Verse does not start that program.

At default settings graphs keep 61 samples over about a minute. The worker checks native temperatures every 250 ms. A change of at least 5 °C between consecutive probes updates only the affected temperature early. Other values and history follow the selected cadence. Actual sensor refresh rates vary. Closing to the tray pauses dashboard sampling while keeping mode detection and hotkey notifications active. Click the tray icon to reopen or right-click and choose Quit to stop the app. The installer registers automatic tray startup at Windows sign-in. Each user can turn it off in Settings. The Windows helper starts at boot. Mode and hotkey icons use a transparent topmost window independent of dashboard rendering.

### Laptop power and charger input

System power uses a Windows platform meter or the Intel PSYS energy counter on supported LOQs with the optional PawnIO driver already installed. The helper reads the change in energy between samples, so allow two refreshes for the first reading. This does not use the voltage mailbox. Monitoring pauses in the tray. A uniquely identified system-power sensor from HWiNFO or LibreHardwareMonitor can also supply this value. When unplugged, Windows battery discharge is a fallback. Meter coverage depends on firmware. Wall-socket consumption requires an external meter.

The helper checks Windows input meters separately. A 15IRX9 reported live platform energy through PawnIO while its Windows AC meter returned zero with no units. Charging can make adapter input differ from laptop use. For optional sensors, enable HWiNFO Shared Memory Support and open Diagnostics → Power sources. Share with HWiNFO sends readings in the other direction. No driver is bundled or installed.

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
