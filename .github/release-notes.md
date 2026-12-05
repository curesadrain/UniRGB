## UNI·RGB v0.4.1

### English
- **Fixed: installer error "Ошибка регистрации ярлыков/реестра: #< CLIXML …"** (v0.4.0). Registration actually succeeded, but PowerShell returned exit code 1 from a harmless last command and the installer showed raw progress XML. Every PowerShell call now uses a wrapper that returns a clean exit code and readable error text.
- **New: conflicting RGB software.** UniRGB scans for vendor apps that take over the lighting controllers: ASUS Armoury Crate/Aura, MSI Center/Mystic Light, GIGABYTE Control Center/RGB Fusion, Lian Li L-Connect, Corsair iCUE, Razer Synapse/Chroma, Logitech G HUB, SteelSeries GG, NZXT CAM, ASRock Polychrome, Cooler Master MasterPlus, Thermaltake TT RGB Plus, SignalRGB. It checks processes, services, autostart tasks and installed apps.
  - **Stop:** stops the app until the next reboot.
  - **Disable:** stops the app and removes it from autostart. Undo with **Restore**; the previous state is saved in `%ProgramData%\UniRGB`.
  - **Uninstall:** launches the vendor's own uninstaller.
  - A banner appears when a conflicting app is running.

### Українська
- **Виправлено помилку інсталятора** «Ошибка регистрации ярлыков/реестра: #< CLIXML …».
- **Нове:** пошук програм, що перехоплюють підсвітку (Armoury Crate, L-Connect, GIGABYTE Control Center, iCUE, Synapse, G HUB тощо). Кнопки «Зупинити», «Вимкнути» (з автозапуску, можна повернути) і «Видалити».

### Русский
- **Исправлена ошибка установщика** «Ошибка регистрации ярлыков/реестра: #< CLIXML …».
- **Новое:** поиск программ, перехватывающих подсветку (Armoury Crate, L-Connect, GIGABYTE Control Center, iCUE, Synapse, G HUB и др.). Кнопки «Остановить», «Отключить» (убрать из автозапуска, обратимо) и «Удалить».

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.4.1_Windows_x64_Setup.exe`** — installer *(recommended)*.
- **`UniRGB_0.4.1_Windows_x64_Portable.exe`** — portable.
- **`UniRGB_0.4.1_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.4.1_Linux_amd64.deb`**, **`UniRGB_0.4.1_Linux_x64_Portable`** — Linux. OpenRGB is not bundled here: install it on the system.

### Third-party
OpenRGB 1.1 is GPL-2.0 software, bundled unmodified as a separate program. Source: https://codeberg.org/OpenRGB/OpenRGB/src/tag/release_1.1. PawnIO 2.2.0 is the official signed installer from https://pawnio.eu. See `THIRD_PARTY_NOTICES.md`.
