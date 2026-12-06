## UNI·RGB v0.8.0 — Learning mode

### English
- **Learning mode (experimental).** *Devices → + Teach a device* builds a driver for RGB devices that OpenRGB doesn't support. UniRGB records what the vendor's own app sends to the device while you set six colors one after another. From that recording it works out the protocol: packet templates, which bytes carry R/G/B for each LED, the scale (0–255 or 0–100), and checksums (sum/xor/CRC8/CRC16).
  - Before saving, UniRGB sends test colors to the device for you to check.
  - Learned devices then work like any other device: effects, sync, profiles and power-on color.
- **Capture** goes through the open-source USBPcap driver.
  - It is installed once on demand: one UAC prompt plus a reboot.
  - Only host → device data is recorded. Keystrokes and mouse movement are never captured.
  - A capture stops on its own after 10 minutes.
  - Every recording is saved to `C:\ProgramData\UniRGB\captures`, even when learning fails, so a driver can still be written by hand.
- **Works with** USB HID devices that use SET_REPORT feature/output reports or interrupt OUT.
- **Doesn't work with:** vendor-specific USB requests, encrypted or rolling-counter protocols, and devices that aren't USB (RAM, GPU, motherboard).

### Українська
- **Режим навчання (експериментальний)**: «Пристрої → + Навчити пристрій». UniRGB записує команди програми виробника, поки ви по черзі ставите шість кольорів, і будує драйвер. Після перевірки пристрій працює як усі інші.
- Запис іде через драйвер USBPcap (ставиться один раз, потрібне перезавантаження). Записуються лише дані від комп'ютера до пристрою, натискання клавіш не потрапляють у запис.

### Русский
- **Режим обучения (экспериментальный)**: «Устройства → + Обучить устройство». UniRGB записывает команды программы производителя, пока вы по очереди ставите шесть цветов, и строит драйвер. После проверки устройство работает как все остальные.
- Запись идёт через драйвер USBPcap (ставится один раз, нужна перезагрузка). Записываются только данные от компьютера к устройству, нажатия клавиш в запись не попадают.

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.8.0_Windows_x64_Setup.exe`** — installer *(recommended)*.
- **`UniRGB_0.8.0_Windows_x64_Portable.exe`** — portable.
- **`UniRGB_0.8.0_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.8.0_Linux_amd64.deb`**, **`UniRGB_0.8.0_Linux_x64_Portable`** — Linux. No learning mode, fan control or Ambilight.

After updating, open *Settings → Install / update services* (one UAC prompt) to update the UniRGB service.
