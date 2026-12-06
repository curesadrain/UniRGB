## UNI·RGB v0.7.0 — Power-on color, Ambilight, hub fans

### English
- **Fixed: the fan service would not start.** Its manifest was malformed XML, so Windows refused to launch it with a SideBySide error. A CI test now checks the manifest. *Settings → Install / update services* repairs a service that is installed but stopped.
- **Power-on color.** *Settings → Lighting at power-on* sets one static color that shows until UniRGB starts its effects.
  - Controllers that can store a mode get it written to their own memory and show it from power-on, BIOS included. Examples: ASUS Aura motherboards, Gigabyte GPUs.
  - All other devices get it from the OpenRGB service. It applies an OpenRGB startup/shutdown profile early in Windows boot, before login, and again right before shutdown.
- **Ambilight.** A new "Ambilight" effect lights a strip behind the monitor with the colors at the screen edges. You set the monitor, start corner, direction, LEDs per side (or automatic), lead-in LEDs to skip, capture depth, smoothing and saturation.
- **Fans on hubs and ARGB headers.**
  - On Lian Li UNI Hub SL-Infinity, set the number of fans per group. This configures the channels in OpenRGB and tells the hub the fan count, which it needs to report RPM.
  - Motherboard ARGB headers get an LED-count setting.
- **Per-LED colors on small zones**, such as the two LEDs of a GALAHAD II Trinity pump head.

### Українська
- **Виправлено: служба вентиляторів не запускалася** через пошкоджений маніфест. Додано тест у CI.
- **Колір при ввімкненні ПК.** Пристрої, що вміють зберігати колір, показують його ще в BIOS. Решті його застосовує служба OpenRGB на початку завантаження Windows і перед вимкненням.
- **Амбілайт**: стрічка за монітором повторює кольори країв екрана.
- **Кількість вентиляторів на хабі SL-Infinity і світлодіодів на ARGB-роз'ємах.** Окремі кольори для кожного світлодіода малих зон.

### Русский
- **Исправлено: служба вентиляторов не запускалась** из-за повреждённого манифеста. Добавлен тест в CI.
- **Цвет при включении ПК.** Устройства, которые умеют хранить цвет, показывают его ещё в BIOS. Остальным его применяет служба OpenRGB в начале загрузки Windows и перед выключением.
- **Амбилайт**: лента за монитором повторяет цвета краёв экрана.
- **Количество вентиляторов на хабе SL-Infinity и светодиодов на ARGB-разъёмах.** Отдельные цвета для каждого светодиода малых зон.

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.7.0_Windows_x64_Setup.exe`** — installer *(recommended)*.
- **`UniRGB_0.7.0_Windows_x64_Portable.exe`** — portable.
- **`UniRGB_0.7.0_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.7.0_Linux_amd64.deb`**, **`UniRGB_0.7.0_Linux_x64_Portable`** — Linux. No fan control, Ambilight or bundled OpenRGB.

After updating from 0.6.0, open *Settings → Install / update services* (one UAC prompt) to repair the fan service.
