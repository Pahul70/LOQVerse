# LOQ-Verse acknowledgments

LOQ-Verse is distributed under GPL-3.0. See COPYING and the corresponding source for this build.

- [Lenovo Legion Toolkit](https://github.com/LenovoLegionToolkit-Team/LenovoLegionToolkit/tree/ab16eb1b7972eee998cd845a7ca0b2c5c5e67997), Lenovo Legion Toolkit contributors, GPL-3.0. Modified for Early Access LOQVerse 0.1. The Rust integrations in energy.rs, firmware.rs, service.rs and hwinfo.rs adapt protocol details from LenovoLegionToolkit.Lib, including Features/ITSModeFeatureDriver, Utils/Compatibility, System/Management/WMI.LenovoFanMethod, Controllers/GodMode/GodModeController, Features/BatteryFeature, Features/WhiteKeyboardBacklight, Features/Hybrid, Features/FnLockFeature, Enums/SpecialKey, System/Drivers, System/Battery and Integrations/HWiNFOIntegration. They use a separate bounded helper protocol and native Rust UI.
- [LoQ Control Center](https://github.com/chandutalawar187-blip/LoQ_Control_Center/tree/f7fb3883d5aa940f829d89845c8b90ff1303c508) provided a reference for diagnostics, monitoring preferences and capability reporting. No code or images from this project are bundled.
- [4-Zone Keyboard RGB Toolkit](https://github.com/AFcoder10/4-Zone-Keyboard-RGB-Toolkit) by AFcoder10. See third_party/4-zone for the original file, GPL license and change notice.
- Manrope and Space Grotesk are distributed with their OFL texts in fonts.
- Lenovo and LOQ are trademarks of their owners. Product imagery was supplied for this project. No affiliation or endorsement is implied. The software license does not grant rights to third-party branding or product art.
- [NVIDIA NVML](https://github.com/NVIDIA/go-nvml/blob/main/pkg/nvml/nvml.h) documents the driver clock-offset API used by clocks.rs. It is loaded from Windows System32.
- HWiNFO, Windows, NVIDIA, Lenovo software and LibreHardwareMonitor are external products. Their applications and drivers are not redistributed.

- [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/tree/0.2.12), copyright namazso, LGPL-2.1-or-later. The unmodified signed IntelMSR module is embedded in the helper. Matching complete sources, license and notices are in third_party/pawnio and installed under pawnio. The PawnIO driver and PawnIOLib DLL are separate optional installations from https://pawnio.eu/.
- Voltage register layout was checked against published [IntelVoltageControl documentation](https://github.com/jamestut/IntelVoltageControl) and [coreboot mailbox definitions](https://github.com/coreboot/coreboot/tree/main/src/drivers/intel/oc_mailbox). The bounded Rust backend is original code. No ThrottleStop code is redistributed.
