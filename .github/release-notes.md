## UNI·RGB v0.3.0

### English
**Fixes**
- **Black window in the installer and the app (v0.2.0).** The frontend crashed on load (`ReferenceError: Cannot access … before initialization`) because of an import cycle between `api.ts` and `webFallback.ts`, so React never mounted. The cycle is gone.
- If the UI ever fails to start again, the window now shows the error text instead of a black screen.
- Clearer update-check errors (private repo / GitHub rate limit) instead of a raw HTTP error.

**Performance**
- The engine stops streaming LED preview frames to the window while it is hidden in the tray or minimized; demo mode stops rendering entirely while hidden.
- No more per-frame cloning of device descriptions in the render loop.
- The browser demo fallback is code-split and never loaded inside the desktop app.
- LED canvases no longer force layout every animation frame (ResizeObserver, cached theme colours).

**Build**
- Releases are published only from `v*` tags; reproducible installs via `package-lock.json` + `npm ci`.

### Українська
- **Виправлено чорне вікно** в інсталяторі та застосунку v0.2.0: циклічний імпорт `api.ts ⇄ webFallback.ts` ламав запуск інтерфейсу.
- Якщо інтерфейс не запуститься, у вікні буде текст помилки замість чорного екрана.
- Менше навантаження: коли вікно згорнуте або сховане в трей, превʼю не передається, а демо-режим не рендериться.

### Русский
- **Исправлен чёрный экран** в установщике и приложении v0.2.0: циклический импорт `api.ts ⇄ webFallback.ts` ронял запуск интерфейса.
- Если интерфейс всё же не запустится, в окне будет текст ошибки вместо чёрного экрана.
- Меньше нагрузка: когда окно свёрнуто или скрыто в трей, превью не передаётся, а демо-режим не рендерится.

### Downloads / Завантаження / Что скачивать
- **`UniRGB_0.3.0_Windows_x64_Setup.exe`** — Nothing OS-style installer *(recommended)*.
- **`UniRGB_0.3.0_Windows_x64_Portable.exe`** — portable, no install.
- **`UniRGB_0.3.0_Windows_x64_ClassicNSIS.exe` / `.msi`** — classic installers.
- **`UniRGB_0.3.0_Linux_amd64.deb`**, **`UniRGB_0.3.0_Linux_x64_Portable`** — Linux.

> If the old v0.1.0/v0.2.0 is still running in the tray, quit it first (tray → Выход).
