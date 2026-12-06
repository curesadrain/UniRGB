import { useEffect, useState, type FormEvent } from "react";
import { ColorPicker } from "../components/ColorPicker";
import { Segmented, Switch } from "../components/Controls";
import { api, type BootReport, type ComponentsInfo, type Conflict, type ConflictAction, type ConflictsState, type Rgb } from "../lib/api";
import { useStore } from "../lib/store";

export function SettingsPage() {
  const {
    settings,
    status,
    update,
    autostart,
    version,
    updateSettings,
    reconnect,
    setAutostart,
    checkForUpdates,
    installUpdate,
    components,
    conflicts,
    scanConflicts,
    resolveConflict,
    installComponents,
    checkOpenRgbUpdate,
    installOpenRgbUpdate,
    toast,
  } = useStore();
  const [host, setHost] = useState(settings.host);
  const [port, setPort] = useState(String(settings.port));

  useEffect(() => {
    setHost(settings.host);
    setPort(String(settings.port));
  }, [settings.host, settings.port]);

  const submitEndpoint = async (e: FormEvent) => {
    e.preventDefault();
    const p = Number(port);
    if (!host.trim() || !Number.isInteger(p) || p < 1 || p > 65535) {
      toast("Укажите корректный хост и порт (1–65535)");
      return;
    }
    await updateSettings({ host: host.trim(), port: p });
    toast(`Адрес SDK обновлён: ${host.trim()}:${p}`);
  };

  const updateChip = (() => {
    switch (update.state) {
      case "idle":
        return `v${version}`;
      case "checking":
        return "ПРОВЕРКА…";
      case "upToDate":
        return "АКТУАЛЬНА";
      case "available":
        return `ДОСТУПНА v${update.version}`;
      case "downloading":
        return `ЗАГРУЗКА ${update.percent}%`;
      case "installing":
        return "ПЕРЕЗАПУСК…";
      case "error":
        return "ОШИБКА";
    }
  })();

  return (
    <div className="page">
      <header className="page-head">
        <div className="titles">
          <p className="label">05 / Система и SDK · v{version}</p>
          <h1>Настройки</h1>
        </div>
      </header>

      <BootSection />

      <section className="card section">
        <div className="row between">
          <div>
            <p className="label">Версия · v{version}</p>
            <h2>Обновления UniRGB</h2>
          </div>
          <span className={update.state === "available" ? "chip red" : "chip"}>{updateChip}</span>
        </div>

        {update.state === "available" && (
          <div className="stack" style={{ gap: 6 }}>
            <div style={{ fontWeight: 500 }}>
              Доступна новая сборка v{update.version}{" "}
              {update.size > 0 ? `(${(update.size / (1024 * 1024)).toFixed(1)} МБ)` : ""}
            </div>
            <div className="dim" style={{ fontSize: 13 }}>
              Обновление скачается и заменит текущий исполняемый файл на месте (работает и для Portable, и для установленной версии).
            </div>
          </div>
        )}

        {update.state === "downloading" && (
          <div className="mono dim" style={{ fontSize: 12.5 }}>
            Скачивание пакета обновления v{update.version}: {update.percent}%
          </div>
        )}

        {update.state === "error" && (
          <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
            {update.message}
          </div>
        )}

        <div className="row" style={{ flexWrap: "wrap" }}>
          <button
            id="btn-check-updates"
            type="button"
            className="btn"
            disabled={
              update.state === "checking" ||
              update.state === "downloading" ||
              update.state === "installing"
            }
            onClick={checkForUpdates}
          >
            {update.state === "checking" ? "Проверка…" : "Проверить обновления"}
          </button>

          {update.state === "available" && (
            <button
              id="btn-install-update"
              type="button"
              className="btn primary"
              onClick={installUpdate}
            >
              Обновить до v{update.version} →
            </button>
          )}
        </div>

        <div>
          <div className="setting">
            <div className="text">
              <span>Проверять обновления при запуске</span>
              <small>Один фоновый запрос к GitHub Releases при старте программы (0 Б записи на SSD)</small>
            </div>
            <Switch
              id="switch-check-updates"
              label="Проверять обновления при запуске"
              checked={settings.checkUpdatesOnStart}
              onChange={(checkUpdatesOnStart) => updateSettings({ checkUpdatesOnStart })}
            />
          </div>
        </div>
      </section>

      <ConflictsSection state={conflicts} onScan={scanConflicts} onResolve={resolveConflict} />

      {components.supported && <ComponentsSection
        c={components}
        onInstall={installComponents}
        onCheck={checkOpenRgbUpdate}
        onUpdate={installOpenRgbUpdate}
      />}

      <section className="card section">
        <div className="row between">
          <div>
            <p className="label">Бэкенд железа</p>
            <h2>OpenRGB SDK Server</h2>
          </div>
          <span className="chip">
            {status.state === "connected"
              ? `Протокол v${status.protocol}`
              : status.state === "demo"
                ? "ДЕМО"
                : status.state === "connecting"
                  ? "ПОИСК…"
                  : "ОФФЛАЙН"}
          </span>
        </div>

        <form className="row" onSubmit={submitEndpoint} style={{ flexWrap: "wrap" }}>
          <input
            id="input-sdk-host"
            className="input"
            style={{ flex: "1 1 200px" }}
            value={host}
            onChange={(e) => setHost(e.target.value)}
            placeholder="127.0.0.1"
            aria-label="Хост OpenRGB"
          />
          <input
            id="input-sdk-port"
            className="input"
            style={{ width: 110 }}
            value={port}
            onChange={(e) => setPort(e.target.value)}
            placeholder="6742"
            aria-label="Порт OpenRGB"
          />
          <button type="submit" className="btn primary">
            Сохранить адрес
          </button>
          <button type="button" className="btn" onClick={reconnect}>
            Переподключить
          </button>
        </form>

        <div>
          <div className="setting">
            <div className="text">
              <span>Автоматическое подключение</span>
              <small>Фоново переподключаться к OpenRGB каждые 3 секунды при разрыве связи</small>
            </div>
            <Switch
              id="switch-autoconnect"
              label="Автоматическое подключение"
              checked={settings.autoConnect}
              onChange={(autoConnect) => updateSettings({ autoConnect })}
            />
          </div>

          <div className="setting">
            <div className="text">
              <span>Демо-стенд виртуального ПК</span>
              <small>Эмулирует 7 устройств (плата, GPU, RAM, кулеры, клавиатура, мышь, лента) без OpenRGB</small>
            </div>
            <Switch
              id="switch-demo"
              label="Демо-стенд"
              checked={settings.demo}
              onChange={(demo) => updateSettings({ demo })}
            />
          </div>
        </div>
      </section>

      <section className="card section">
        <div>
          <p className="label">Интерфейс и рендеринг</p>
          <h2>Оформление Nothing OS</h2>
        </div>

        <div>
          <div className="setting">
            <div className="text">
              <span>Тема оформления</span>
              <small>Глубокий чёрный OLED или светлый технический монохром</small>
            </div>
            <Segmented
              label="Тема"
              value={settings.theme}
              options={[
                { value: "dark", label: "OLED Black" },
                { value: "light", label: "Paper Light" },
              ]}
              onChange={(theme) => updateSettings({ theme })}
            />
          </div>

          <div className="setting">
            <div className="text">
              <span>Частота обновления эффектов</span>
              <small>Кадров в секунду при отправке пакетов UPDATE_LEDS на контроллеры</small>
            </div>
            <Segmented
              label="Частота кадров"
              value={settings.fps}
              options={[
                { value: 15, label: "15 FPS" },
                { value: 30, label: "30 FPS" },
                { value: 60, label: "60 FPS" },
              ]}
              onChange={(fps) => updateSettings({ fps })}
            />
          </div>
        </div>
      </section>

      <section className="card section">
        <div>
          <p className="label">Фоновая работа · Windows & Linux</p>
          <h2>Системный трей и автозапуск</h2>
        </div>

        <div>
          <div className="setting">
            <div className="text">
              <span>Запускать вместе с системой</span>
              <small>Автоматически стартует UniRGB при входе пользователя в ОС (с флагом --minimized)</small>
            </div>
            <Switch
              id="switch-autostart"
              label="Запускать вместе с системой"
              checked={autostart}
              onChange={setAutostart}
            />
          </div>

          <div className="setting">
            <div className="text">
              <span>Запускать свёрнутым в трей</span>
              <small>Не показывать главное окно при старте программы</small>
            </div>
            <Switch
              id="switch-start-minimized"
              label="Запускать свёрнутым"
              checked={settings.startMinimized}
              onChange={(startMinimized) => updateSettings({ startMinimized })}
            />
          </div>

          <div className="setting">
            <div className="text">
              <span>Сворачивать в трей при закрытии</span>
              <small>Продолжать крутить анимации подсветки в фоне при нажатии на крестик</small>
            </div>
            <Switch
              id="switch-minimize-tray"
              label="Сворачивать в трей"
              checked={settings.minimizeToTray}
              onChange={(minimizeToTray) => updateSettings({ minimizeToTray })}
            />
          </div>
        </div>
      </section>
    </div>
  );
}

const MODE_CHIP: Record<ComponentsInfo["mode"], string> = {
  service: "СЛУЖБА · ПОЛНЫЙ ДОСТУП",
  user: "ФОН · ТОЛЬКО USB",
  external: "СТОРОННИЙ OPENRGB",
  none: "НЕ ЗАПУЩЕН",
};

function ComponentsSection({
  c,
  onInstall,
  onCheck,
  onUpdate,
}: {
  c: ComponentsInfo;
  onInstall: () => Promise<void>;
  onCheck: () => Promise<void>;
  onUpdate: () => Promise<void>;
}) {
  const u = c.update;
  const needsFull =
    (c.mode !== "external" && (!c.pawnioInstalled || !c.serviceInstalled)) ||
    (c.fansSupported && (!c.fansInstalled || !c.fansRunning || c.fansOutdated));
  const updating = u.state === "checking" || u.state === "downloading" || u.state === "installing";

  return (
    <section className="card section" id="components">
      <div className="row between">
        <div>
          <p className="label">Встроено в UniRGB · OpenRGB {c.bundledOpenrgb} · PawnIO {c.bundledPawnio}</p>
          <h2>OpenRGB и драйвер PawnIO</h2>
        </div>
        <span className={c.mode === "service" ? "chip" : "chip red"}>{MODE_CHIP[c.mode]}</span>
      </div>

      <div>
        <div className="setting">
          <div className="text">
            <span>OpenRGB SDK Server</span>
            <small>
              {c.mode === "external"
                ? "Порт занят другим OpenRGB — UniRGB использует его"
                : c.openrgbVersion
                  ? `Установлена версия ${c.openrgbVersion}`
                  : "Ещё не установлен"}
            </small>
          </div>
          <span className="mono dim">{c.openrgbVersion ? `v${c.openrgbVersion}` : "—"}</span>
        </div>
        <div className="setting">
          <div className="text">
            <span>Драйвер PawnIO</span>
            <small>Доступ к SMBus: подсветка оперативной памяти и части материнских плат</small>
          </div>
          <span className={c.pawnioInstalled ? "chip" : "chip red"}>{c.pawnioInstalled ? "УСТАНОВЛЕН" : "НЕТ"}</span>
        </div>
        {c.fansSupported && (
          <div className="setting">
            <div className="text">
              <span>Служба UniRGB Fan Control</span>
              <small>Кривые вентиляторов (LibreHardwareMonitor + USB-контроллеры), работает при закрытом окне</small>
            </div>
            <span className={c.fansRunning && !c.fansOutdated ? "chip" : "chip red"}>
              {!c.fansInstalled ? "НЕТ" : c.fansOutdated ? "УСТАРЕЛА" : c.fansRunning ? "АКТИВНА" : "ОСТАНОВЛЕНА"}
            </span>
          </div>
        )}
        <div className="setting">
          <div className="text">
            <span>Служба UniRGB-OpenRGB</span>
            <small>Работает с правами системы, стартует вместе с Windows</small>
          </div>
          <span className={c.serviceInstalled ? "chip" : "chip red"}>{c.serviceInstalled ? "АКТИВНА" : "НЕТ"}</span>
        </div>
      </div>

      {u.state === "available" && (
        <div style={{ fontWeight: 500 }}>
          Доступен OpenRGB {u.version}
          {u.url ? (u.size > 0 ? ` (${(u.size / (1024 * 1024)).toFixed(1)} МБ, Codeberg)` : " (Codeberg)") : " (уже внутри UniRGB)"}
        </div>
      )}
      {u.state === "downloading" && (
        <div className="mono dim" style={{ fontSize: 12.5 }}>
          Скачивание OpenRGB {u.version}: {u.percent}%
        </div>
      )}
      {u.state === "installing" && (
        <div className="mono dim" style={{ fontSize: 12.5 }}>
          Установка OpenRGB {u.version}…
        </div>
      )}
      {(u.state === "error" || c.message) && (
        <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
          {u.state === "error" ? u.message : c.message}
        </div>
      )}

      <div className="row" style={{ flexWrap: "wrap" }}>
        {needsFull && (
          <button id="btn-install-components" type="button" className="btn primary" disabled={c.busy} onClick={onInstall}>
            {c.busy
              ? "Установка…"
              : c.pawnioInstalled && c.serviceInstalled
                ? "Установить / обновить службы →"
                : "Включить полный доступ (PawnIO) →"}
          </button>
        )}
        <button type="button" className="btn" disabled={c.busy || updating} onClick={onCheck}>
          {u.state === "checking" ? "Проверка…" : "Проверить обновления OpenRGB"}
        </button>
        {u.state === "available" && (
          <button id="btn-update-openrgb" type="button" className="btn primary" disabled={c.busy} onClick={onUpdate}>
            Обновить OpenRGB до {u.version} →
          </button>
        )}
      </div>
      {needsFull && (
        <div className="dim" style={{ fontSize: 12.5 }}>
          Потребуется одно подтверждение администратора (UAC). PawnIO — официальный подписанный драйвер с pawnio.eu.
        </div>
      )}
    </section>
  );
}

function ConflictRow({
  c,
  busy,
  onResolve,
}: {
  c: Conflict;
  busy: boolean;
  onResolve: (id: string, a: ConflictAction) => Promise<void>;
}) {
  const autostart = c.services.some((s) => s.startMode === "Auto") || c.tasks.some((t) => t.enabled);
  const facts = [
    c.running.length ? `процессы: ${c.running.join(", ")}` : null,
    c.services.length
      ? `службы: ${c.services.map((s) => `${s.name}${s.running ? " ●" : ""}${s.startMode === "Disabled" ? " (откл.)" : ""}`).join(", ")}`
      : null,
    c.tasks.length ? `автозапуск: ${c.tasks.map((t) => `${t.name}${t.enabled ? "" : " (откл.)"}`).join(", ")}` : null,
  ].filter(Boolean);

  return (
    <div className="setting" style={{ alignItems: "flex-start", gap: 16 }}>
      <div className="text" style={{ minWidth: 0 }}>
        <span>
          {c.vendor} · {c.name}{" "}
          <span className={c.active ? "chip red" : "chip"} style={{ marginLeft: 6 }}>
            {c.active ? "РАБОТАЕТ" : c.disabledByUs ? "ОТКЛЮЧЕНА UNIRGB" : "НЕ ЗАПУЩЕНА"}
          </span>
        </span>
        <small className="mono" style={{ wordBreak: "break-word" }}>
          {facts.join(" · ") || c.installed.map((i) => i.name).join(", ")}
        </small>
        {c.warning && (
          <small style={{ color: "var(--text-2)" }}>⚠ {c.warning}</small>
        )}
      </div>
      <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-end", flexShrink: 0 }}>
        {c.active && (
          <button type="button" className="btn small" disabled={busy} onClick={() => onResolve(c.id, "stop")}>
            Остановить
          </button>
        )}
        {(autostart || c.active) && (
          <button type="button" className="btn small primary" disabled={busy} onClick={() => onResolve(c.id, "disable")}>
            Отключить
          </button>
        )}
        {c.disabledByUs && (
          <button type="button" className="btn small" disabled={busy} onClick={() => onResolve(c.id, "restore")}>
            Вернуть
          </button>
        )}
        {c.installed.some((i) => i.uninstall) && (
          <button
            type="button"
            className="btn small"
            disabled={busy}
            style={{ color: "var(--accent)" }}
            onClick={() => {
              if (window.confirm(`Запустить деинсталлятор ${c.vendor} ${c.name}?`)) onResolve(c.id, "uninstall");
            }}
          >
            Удалить
          </button>
        )}
      </div>
    </div>
  );
}

function ConflictsSection({
  state,
  onScan,
  onResolve,
}: {
  state: ConflictsState;
  onScan: () => Promise<void>;
  onResolve: (id: string, a: ConflictAction) => Promise<void>;
}) {
  const active = state.items.filter((c) => c.active).length;
  return (
    <section className="card section" id="conflicts">
      <div className="row between">
        <div>
          <p className="label">Armoury Crate · L-Connect · GCC · iCUE · Synapse · G HUB …</p>
          <h2>Конфликтующие программы</h2>
        </div>
        <span className={active ? "chip red" : "chip"}>
          {!state.scanned ? "НЕ ПРОВЕРЕНО" : active ? `МЕШАЮТ: ${active}` : "ЧИСТО"}
        </span>
      </div>
      <div className="dim" style={{ fontSize: 13 }}>
        Фирменные утилиты держат контроллеры подсветки и перебивают цвета OpenRGB. «Остановить» — до перезагрузки,
        «Отключить» — остановить и убрать из автозапуска (обратимо кнопкой «Вернуть»), «Удалить» — штатный
        деинсталлятор программы. Остановка и отключение просят подтверждение администратора.
      </div>

      {state.items.length > 0 && (
        <div>
          {state.items.map((c) => (
            <ConflictRow key={c.id} c={c} busy={state.busy} onResolve={onResolve} />
          ))}
        </div>
      )}

      {state.message && (
        <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
          {state.message}
        </div>
      )}

      <div className="row">
        <button id="btn-scan-conflicts" type="button" className="btn" disabled={state.busy} onClick={onScan}>
          {state.busy ? "Проверка…" : "Сканировать снова"}
        </button>
      </div>
    </section>
  );
}

const OUTCOME_LABEL: Record<BootReport["devices"][number]["result"], string> = {
  hardware: "В ПАМЯТИ КОНТРОЛЛЕРА",
  windows: "ПРИ ЗАГРУЗКЕ WINDOWS",
  failed: "ОШИБКА",
};

/** Static color from power-on until the app starts its effects. */
function BootSection() {
  const { settings, status, toast } = useStore();
  const [color, setColor] = useState<Rgb>(settings.bootColor ?? [255, 255, 255]);
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<BootReport | null>(null);
  const connected = status.state === "connected" || status.state === "demo";

  const apply = async () => {
    setBusy(true);
    try {
      const r = await api.applyBootLighting(color, true);
      setReport(r);
      toast(r.profileInstalled ? "Цвет включения сохранён" : `Цвет записан не везде: ${r.profileError ?? "ошибка профиля"}`);
    } catch (e) {
      toast(`Не удалось: ${e}`);
    } finally {
      setBusy(false);
    }
  };

  const disable = async () => {
    setBusy(true);
    try {
      await api.disableBootLighting();
      setReport(null);
      toast("Цвет при загрузке Windows отключён");
    } catch (e) {
      toast(`Не удалось: ${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="card section" id="boot-lighting">
      <div className="row between">
        <div>
          <p className="label">Пока UniRGB не запущен</p>
          <h2>Подсветка при включении ПК</h2>
        </div>
        <span className={settings.bootEnabled ? "chip" : "chip red"}>{settings.bootEnabled ? "АКТИВНА" : "НЕ ЗАДАНА"}</span>
      </div>
      <div className="dim" style={{ fontSize: 13 }}>
        Один статичный цвет для всей подсветки от включения до запуска UniRGB; эффекты начинаются, когда программа загрузится.
        Контроллеры, которые умеют хранить цвет (материнская плата ASUS Aura, видеокарты Gigabyte и др.), покажут его сразу
        при включении, ещё на экране BIOS. Остальные получают его от службы OpenRGB в начале загрузки Windows (до входа в
        систему) и перед выключением.
      </div>
      <div className="editor-grid">
        <ColorPicker colors={[color]} slotCount={1} onChange={(c) => setColor(c[0] ?? color)} />
        <div className="stack" style={{ gap: 10, alignSelf: "end" }}>
          <button type="button" className="btn primary" disabled={busy || !connected} onClick={apply}>
            {busy ? "Запись…" : "Записать цвет включения"}
          </button>
          {settings.bootEnabled && (
            <button type="button" className="btn" disabled={busy || !connected} onClick={disable}>
              Отключить
            </button>
          )}
          {!connected && <small className="dim">Нужно подключение к OpenRGB</small>}
        </div>
      </div>
      {report && (
        <div>
          {report.devices.map((d) => (
            <div className="setting" key={d.id}>
              <div className="text">
                <span>{d.name}</span>
                <small>
                  {d.result === "failed"
                    ? d.error
                    : d.result === "hardware"
                      ? `Режим «${d.mode}» записан в устройство — горит с момента включения`
                      : `Режим «${d.mode}»: устройство не хранит цвет, его применит служба OpenRGB`}
                </small>
              </div>
              <span className={d.result === "failed" ? "chip red" : "chip"}>{OUTCOME_LABEL[d.result]}</span>
            </div>
          ))}
          {!report.profileInstalled && (
            <div className="setting">
              <div className="text">
                <span>Профиль загрузки OpenRGB</span>
                <small>{report.profileError}</small>
              </div>
              <span className="chip red">НЕ УСТАНОВЛЕН</span>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
