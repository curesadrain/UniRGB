import { useEffect, useState, type MouseEvent } from "react";
import { Switch } from "../components/Controls";
import { Wordmark } from "../components/Icons";
import { api, type ComponentsInfo, type InstallDefaults } from "../lib/api";

function GlyphEmblem({ progress, done }: { progress: number; done: boolean }) {
  const outer = 20;
  const litCount = done ? outer : Math.round((progress / 100) * outer);
  return (
    <svg width="76" height="76" viewBox="0 0 76 76" aria-hidden="true">
      {Array.from({ length: outer }, (_, i) => {
        const a = -Math.PI / 2 + (i * Math.PI * 2) / outer;
        const cx = 38 + Math.cos(a) * 28;
        const cy = 38 + Math.sin(a) * 28;
        const isHead = !done && litCount > 0 && i === litCount - 1;
        const isLit = i < litCount;
        const fill =
          i === 0 || isHead
            ? "var(--accent)"
            : isLit
              ? "var(--text)"
              : "var(--dot-off)";
        return <circle key={i} cx={cx} cy={cy} r={isHead || i === 0 ? 2.8 : 2.2} fill={fill} />;
      })}
      {Array.from({ length: 10 }, (_, i) => {
        const a = -Math.PI / 2 + (i * Math.PI * 2) / 10;
        return (
          <circle
            key={i}
            cx={38 + Math.cos(a) * 14}
            cy={38 + Math.sin(a) * 14}
            r={1.7}
            fill={done ? "var(--text-2)" : "var(--dot-off)"}
          />
        );
      })}
      <circle cx="38" cy="38" r="3" fill={done ? "var(--accent)" : "var(--text)"} />
    </svg>
  );
}

function DotProgressBar({ progress }: { progress: number }) {
  const total = 28;
  const lit = Math.round((progress / 100) * total);
  return (
    <div className="setup-dots" aria-label={`Прогресс ${Math.round(progress)}%`}>
      {Array.from({ length: total }, (_, i) => {
        const active = i < lit;
        const head = i === lit - 1 && progress < 100;
        return (
          <i
            key={i}
            style={{
              background: head ? "var(--accent)" : active ? "var(--text)" : "var(--dot-off)",
              boxShadow: head
                ? "0 0 8px var(--accent)"
                : active
                  ? "0 0 6px rgba(255,255,255,0.28)"
                  : "none",
            }}
          />
        );
      })}
    </div>
  );
}

function handleTitleDrag(e: MouseEvent<HTMLElement>) {
  if ((e.target as HTMLElement).closest("button")) return;
  api.dragWindow();
}

export function SetupWizard({ mode }: { mode: "setup" | "uninstall" }) {
  if (mode === "uninstall") {
    return <UninstallWizard />;
  }
  return <InstallWizard />;
}

function InstallWizard() {
  const [defaults, setDefaults] = useState<InstallDefaults | null>(null);
  const [installDir, setInstallDir] = useState("");
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [startMenuShortcut, setStartMenuShortcut] = useState(true);
  const [autostart, setAutostart] = useState(false);

  const [phase, setPhase] = useState<"config" | "installing" | "done">("config");
  const [progress, setProgress] = useState(25);
  const [stepLabel, setStepLabel] = useState("");
  const [exePath, setExePath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [comps, setComps] = useState<ComponentsInfo | null>(null);
  const [compsWarning, setCompsWarning] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.dataset.theme = "dark";
    api.installDefaults().then((d) => {
      setDefaults(d);
      setInstallDir(d.installDir);
    });
    api.components().then(setComps).catch(() => setComps(null));
  }, []);

  const sizeMb = defaults ? (defaults.exeSizeBytes / (1024 * 1024)).toFixed(1) : "3.0";

  const startInstall = async () => {
    setError(null);
    setPhase("installing");
    setProgress(18);
    setStepLabel("01 // ПОДГОТОВКА КАТАЛОГА");

    const t1 = window.setTimeout(() => {
      setProgress(52);
      setStepLabel("02 // ЗАПИСЬ ИСПОЛНЯЕМОГО МОДУЛЯ");
    }, 240);
    const t2 = window.setTimeout(() => {
      setProgress(82);
      setStepLabel("03 // РЕГИСТРАЦИЯ ЯРЛЫКОВ И СИСТЕМЫ");
    }, 520);

    try {
      const [res] = await Promise.all([
        api.performInstall({
          installDir,
          desktopShortcut,
          startMenuShortcut,
          autostart,
        }),
        new Promise((r) => setTimeout(r, 850)),
      ]);
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      setExePath(res.exePath);

      if (comps?.supported) {
        setProgress(90);
        setStepLabel(comps.fansSupported ? "04 // OPENRGB + PAWNIO + ВЕНТИЛЯТОРЫ · ПОДТВЕРДИТЕ UAC" : "04 // OPENRGB + ДРАЙВЕР PAWNIO · ПОДТВЕРДИТЕ UAC");
        try {
          await api.installComponents();
        } catch (e) {
          setCompsWarning(
            `Драйвер PawnIO и служба OpenRGB не установлены: ${e}. UniRGB будет работать с USB-устройствами; полный доступ можно включить позже в «Настройках».`
          );
        }
      }
      setProgress(100);
      setStepLabel("05 // СИСТЕМА ГОТОВА К РАБОТЕ");
      setPhase("done");
    } catch (e) {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      setPhase("config");
      setProgress(25);
      setError(String(e));
    }
  };

  return (
    <div className="wizard-shell">
      <header className="wizard-bar" data-tauri-drag-region onMouseDown={handleTitleDrag}>
        <div className="row" style={{ gap: 12, pointerEvents: "none" }}>
          <Wordmark />
          <span className="label">SETUP // v{defaults?.version ?? "0.1.0"}</span>
        </div>
        <button
          type="button"
          className="wizard-close"
          aria-label="Закрыть"
          onClick={() => api.closeWindow()}
        >
          ×
        </button>
      </header>

      <div className="wizard-body">
        <div className="wizard-hero">
          <GlyphEmblem progress={phase === "config" ? 30 : progress} done={phase === "done"} />
          <div className="stack" style={{ gap: 6 }}>
            <p className="label">
              {phase === "done"
                ? "УСТАНОВКА ЗАВЕРШЕНА"
                : defaults?.existingInstall
                  ? "ОБНОВЛЕНИЕ СИСТЕМЫ"
                  : "ЧИСТАЯ УСТАНОВКА"}
            </p>
            <h1 style={{ fontSize: 26 }}>
              {phase === "done" ? "UniRGB готов к запуску" : "Установка UniRGB"}
            </h1>
            <p className="mono dim" style={{ margin: 0, fontSize: 11.5 }}>
              {sizeMb} МБ ·{" "}
              {comps?.supported
                ? `OPENRGB ${comps.bundledOpenrgb} + PAWNIO ${comps.bundledPawnio} ВНУТРИ`
                : "OPENRGB НЕ ВСТРОЕН"}{" "}
              · БЕЗ ТЕЛЕМЕТРИИ
            </p>
          </div>
        </div>

        {phase === "config" && (
          <>
            <div className="stack" style={{ gap: 6 }}>
              <label className="label" htmlFor="install-dir-input">
                Каталог установки
              </label>
              <input
                id="install-dir-input"
                className="input"
                style={{ height: 40, fontSize: 12.5 }}
                value={installDir}
                onChange={(e) => setInstallDir(e.target.value)}
              />
            </div>

            <div className="card" style={{ padding: "8px 18px", borderRadius: 20 }}>
              <div className="setting" style={{ padding: "10px 0" }}>
                <div className="text">
                  <span>Ярлык на рабочем столе</span>
                </div>
                <Switch
                  label="Ярлык на рабочем столе"
                  checked={desktopShortcut}
                  onChange={setDesktopShortcut}
                />
              </div>
              <div className="setting" style={{ padding: "10px 0" }}>
                <div className="text">
                  <span>Меню «Пуск» и список приложений</span>
                </div>
                <Switch
                  label="Меню Пуск"
                  checked={startMenuShortcut}
                  onChange={setStartMenuShortcut}
                />
              </div>
              <div className="setting" style={{ padding: "10px 0" }}>
                <div className="text">
                  <span>Запускать в фоне вместе с Windows</span>
                </div>
                <Switch
                  label="Автозапуск"
                  checked={autostart}
                  onChange={setAutostart}
                />
              </div>
            </div>

            {comps?.supported && (
              <div className="dim" style={{ fontSize: 12 }}>
                Вместе с UniRGB установятся OpenRGB {comps.bundledOpenrgb} (служба), драйвер PawnIO для подсветки RAM и
                материнской платы{comps.fansSupported ? " и служба управления вентиляторами (по умолчанию ничего не меняет)" : ""}{" "}
                — Windows один раз попросит подтверждение администратора.
              </div>
            )}

            {error && (
              <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
                {error}
              </div>
            )}

            <footer className="wizard-foot">
              <button
                type="button"
                className="btn"
                onClick={() => api.finishInstall({ launch: false, exePath: null, portable: true })}
              >
                Без установки (Portable)
              </button>
              <button type="button" className="btn primary" onClick={startInstall}>
                {defaults?.existingInstall ? "Обновить →" : "Установить →"}
              </button>
            </footer>
          </>
        )}

        {phase === "installing" && (
          <div className="wizard-progress">
            <div className="row between">
              <span className="label">{stepLabel}</span>
              <span className="mono">{progress}%</span>
            </div>
            <DotProgressBar progress={progress} />
          </div>
        )}

        {phase === "done" && (
          <div className="stack" style={{ gap: 20, marginTop: "auto" }}>
            {compsWarning && (
              <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
                {compsWarning}
              </div>
            )}
            <div className="card" style={{ padding: "14px 18px", borderRadius: 18 }}>
              <p className="label" style={{ marginBottom: 4 }}>
                РАСПОЛОЖЕНИЕ
              </p>
              <div className="mono dim" style={{ fontSize: 12, wordBreak: "break-all" }}>
                {exePath}
              </div>
            </div>

            <footer className="wizard-foot">
              <button type="button" className="btn" onClick={() => api.closeWindow()}>
                Закрыть
              </button>
              <button
                type="button"
                className="btn primary"
                onClick={() => api.finishInstall({ launch: true, exePath, portable: false })}
              >
                Открыть UniRGB →
              </button>
            </footer>
          </div>
        )}
      </div>
    </div>
  );
}

function UninstallWizard() {
  const [removeData, setRemoveData] = useState(false);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);

  useEffect(() => {
    document.documentElement.dataset.theme = "dark";
  }, []);

  const handleUninstall = async () => {
    setBusy(true);
    await api.performUninstall(removeData);
    setDone(true);
    window.setTimeout(() => api.closeWindow(), 900);
  };

  return (
    <div className="wizard-shell">
      <header className="wizard-bar" data-tauri-drag-region onMouseDown={handleTitleDrag}>
        <div className="row" style={{ gap: 12, pointerEvents: "none" }}>
          <Wordmark />
          <span className="label">UNINSTALL</span>
        </div>
        <button
          type="button"
          className="wizard-close"
          aria-label="Закрыть"
          onClick={() => api.closeWindow()}
        >
          ×
        </button>
      </header>

      <div className="wizard-body">
        <div className="stack" style={{ gap: 6 }}>
          <p className="label">ДЕИНСТАЛЛЯЦИЯ</p>
          <h1 style={{ fontSize: 24 }}>
            {done ? "UniRGB удалён с компьютера" : "Удалить UniRGB?"}
          </h1>
          <p className="dim" style={{ margin: 0 }}>
            {done
              ? "Все ярлыки и записи реестра очищены."
              : "Будут удалены исполняемый файл, ярлыки и запись из списка программ Windows."}
          </p>
        </div>

        {!done && (
          <>
            <div className="card" style={{ padding: "6px 18px", borderRadius: 18 }}>
              <div className="setting" style={{ padding: "10px 0" }}>
                <div className="text">
                  <span>Удалить также сохранённые профили и настройки</span>
                </div>
                <Switch
                  label="Удалить настройки"
                  checked={removeData}
                  onChange={setRemoveData}
                />
              </div>
            </div>

            <footer className="wizard-foot">
              <button
                type="button"
                className="btn"
                disabled={busy}
                onClick={() => api.closeWindow()}
              >
                Отмена
              </button>
              <button
                type="button"
                className="btn danger"
                style={{ background: "var(--accent)", color: "#fff", borderColor: "var(--accent)" }}
                disabled={busy}
                onClick={handleUninstall}
              >
                {busy ? "Удаление…" : "Удалить полностью"}
              </button>
            </footer>
          </>
        )}
      </div>
    </div>
  );
}
