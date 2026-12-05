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

The full OpenRGB license text is installed next to `OpenRGB.exe`
(`LICENSE-OpenRGB.txt`).
