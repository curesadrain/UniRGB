# Third-party components

The Windows build of UniRGB embeds the following programs. They are shipped
unmodified, run as separate processes, and keep their own licenses. Versions
and SHA-256 hashes are pinned in [`src-tauri/vendor.json`](src-tauri/vendor.json)
and verified by [`scripts/fetch-vendor.ps1`](scripts/fetch-vendor.ps1) at build time.

| Component | License | Source |
|---|---|---|
| OpenRGB 1.1 (SDK server) | GPL-2.0 | https://codeberg.org/OpenRGB/OpenRGB/src/tag/release_1.1 |
| PawnIO 2.2.0 (signed driver installer) | see https://pawnio.eu | https://github.com/namazso/PawnIO.Setup |
| Microsoft Visual C++ runtime DLLs (app-local, for OpenRGB) | Microsoft VC++ redistributable terms | Visual Studio |
| USBPcap 1.5.4.0 (learning mode, installed on demand with the unmodified signed upstream installer) | driver GPL-2.0, USBPcapCMD BSD-2-Clause | https://github.com/desowin/usbpcap (source: tag 1.5.4.0) |
| LibreHardwareMonitorLib 0.9.6 (in the UniRGB Fan Control service) | MPL-2.0 | https://github.com/LibreHardwareMonitor/LibreHardwareMonitor |
| HidSharp, DiskInfoToolkit, RAMSPDToolkit, BlackSharp (LibreHardwareMonitor dependencies) | see their NuGet packages | https://www.nuget.org/packages/LibreHardwareMonitorLib |
| System.Text.Json and other .NET packages | MIT | https://github.com/dotnet/runtime |

## Protocol documentation

The USB fan-controller drivers in `fans/UniRGB.Fans/Hw/UsbDrivers.cs` are
independent implementations written from published protocol facts (report ids,
byte offsets, duty rules); no third-party source code was copied:

- Lian Li UNI hubs and GALAHAD II Trinity: [FanControl.LianLi protocol docs](https://github.com/lewisgibson/FanControl.LianLi/blob/main/docs/protocol.md) (MIT).
- Corsair Commander Pro, NZXT Smart Device V2 / RGB & Fan Controller: [liquidctl](https://github.com/liquidctl/liquidctl) driver documentation.

The full OpenRGB license text is installed next to `OpenRGB.exe`
(`LICENSE-OpenRGB.txt`).