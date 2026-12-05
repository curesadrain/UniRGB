## UNI·RGB v0.6.0 — Fan control

### English
- **New "Fans" tab.** Fans and pumps get modes **Auto** (BIOS / firmware), **Fixed %** or **Curve**. The curve editor lets you drag points, double-click to add one and right-click to remove one. It has *Silent / Balanced / Max* presets and hysteresis. A curve can follow several sensors at once and uses the hottest one.
- **UniRGB Fan Control service.** Runs in the background, so curves keep working when the window is closed. It is installed with the same single UAC prompt as OpenRGB and PawnIO.
  - **Motherboards and GPUs:** LibreHardwareMonitor 0.9.6 covers Super I/O and EC chips from ITE, Nuvoton and Fintek, plus NVIDIA, AMD and Intel GPUs.
  - **USB controllers:** Lian Li UNI hubs (SL, AL, SL-Infinity, SL v2, AL v2), Lian Li GALAHAD II Trinity (fan and pump), Corsair Commander Pro, NZXT Smart Device V2 / RGB & Fan Controller.
  - NZXT Kraken and Grid, AquaComputer, ARCTIC, Razer PWM and MSI AIO work through LibreHardwareMonitor.
- **Safety:**
  - The service touches nothing until you pick a mode.
  - "Auto" or stopping the service hands control back to BIOS / firmware.
  - Losing a sensor sends the fan to 100%.
  - Pump floors are enforced.
  - Devices that hold their last duty after power loss and have no auto mode reset to safe fixed speeds: GALAHAD II goes to 60% fans / 100% pump, Commander Pro and NZXT go to 70%.
- **Not verified on hardware by the developers.** The USB protocols are implemented from public documentation. Please report any problems.

### Українська
- **Нова вкладка «Вентилятори»:** режими «Авто» (BIOS), «Фікс.» і «Крива», редактор кривих із пресетами та гістерезисом.
- **Служба UniRGB Fan Control** у фоні: материнські плати й відеокарти через LibreHardwareMonitor, USB-контролери Lian Li (UNI-хаби, GALAHAD II Trinity), Corsair Commander Pro, NZXT Smart Device V2.
- **Безпека:** доки не обрано режим, служба нічого не змінює. «Авто» або зупинка служби повертають керування BIOS. Без датчика вентилятор переходить на 100%.

### Русский
- **Новая вкладка «Вентиляторы»:** режимы «Авто» (BIOS), «Фикс.» и «Кривая», редактор кривых с пресетами и гистерезисом.
- **Служба UniRGB Fan Control** в фоне: материнские платы и видеокарты через LibreHardwareMonitor, USB-контроллеры Lian Li (UNI-хабы, GALAHAD II Trinity), Corsair Commander Pro, NZXT Smart Device V2.
- **Безопасность:** пока режим не выбран, служба ничего не меняет. «Авто» или остановка службы возвращают управление BIOS. Без датчика вентилятор переходит на 100%.

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.6.0_Windows_x64_Setup.exe`** — installer *(recommended)*.
- **`UniRGB_0.6.0_Windows_x64_Portable.exe`** — portable. Fan control needs the services: *Settings → Install / update services*.
- **`UniRGB_0.6.0_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.6.0_Linux_amd64.deb`**, **`UniRGB_0.6.0_Linux_x64_Portable`** — Linux. No fan control or bundled OpenRGB yet.

Already on v0.4.x? After updating, open *Settings → OpenRGB and PawnIO → Install / update services* (one UAC prompt) to add the fan service.

See `THIRD_PARTY_NOTICES.md` for licenses.
