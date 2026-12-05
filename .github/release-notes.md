## UNI·RGB v0.4.0 — OpenRGB inside

### English
- **Works out of the box.** OpenRGB 1.1 (SDK server) and the official signed **PawnIO 2.2.0** driver are now built into UniRGB — nothing to download separately.
- **Full hardware access.** The installer installs PawnIO and registers the `UniRGB-OpenRGB` Windows service with a single UAC prompt, so RGB RAM and SMBus motherboards work too.
- **Fallback without admin rights.** Portable mode or a declined UAC prompt starts a hidden OpenRGB in your session (USB devices only), with a one-click "Enable full access" banner.
- **OpenRGB updates.** "Check for updates" now checks both UniRGB and OpenRGB (Codeberg releases) and installs OpenRGB updates from the app.
- Already running your own OpenRGB? UniRGB detects it and uses it instead.
- Uninstall removes the service and OpenRGB files; PawnIO stays (it is a shared driver).

### Українська
- **Працює одразу після встановлення:** OpenRGB 1.1 і офіційний драйвер **PawnIO 2.2.0** вбудовані в UniRGB.
- Інсталятор одним запитом UAC ставить PawnIO і службу `UniRGB-OpenRGB` — працює підсвітка RAM і материнських плат.
- Без прав адміністратора OpenRGB запускається у фоні (лише USB-пристрої), повний доступ вмикається однією кнопкою.
- Перевірка оновлень тепер перевіряє і UniRGB, і OpenRGB.

### Русский
- **Работает сразу после установки:** OpenRGB 1.1 и официальный драйвер **PawnIO 2.2.0** встроены в UniRGB.
- Установщик одним запросом UAC ставит PawnIO и службу `UniRGB-OpenRGB` — работает подсветка RAM и материнских плат.
- Без прав администратора OpenRGB запускается в фоне (только USB-устройства), полный доступ включается одной кнопкой.
- Проверка обновлений теперь проверяет и UniRGB, и OpenRGB.

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.4.0_Windows_x64_Setup.exe`** — installer *(recommended)*.
- **`UniRGB_0.4.0_Windows_x64_Portable.exe`** — portable.
- **`UniRGB_0.4.0_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.4.0_Linux_amd64.deb`**, **`UniRGB_0.4.0_Linux_x64_Portable`** — Linux (uses a system OpenRGB; not bundled).

### Third-party
OpenRGB is GPL-2.0 software, shipped unmodified as a separate program — source: https://codeberg.org/OpenRGB/OpenRGB/src/tag/release_1.1. PawnIO: https://pawnio.eu (official signed installer). See `THIRD_PARTY_NOTICES.md`.
