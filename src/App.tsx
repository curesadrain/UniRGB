import { useEffect, useState } from "react";
import { Slider, Switch } from "./components/Controls";
import { Wordmark } from "./components/Icons";
import { api, type ConnStatus, type LaunchMode } from "./lib/api";
import { StoreProvider, useStore } from "./lib/store";
import { DevicesPage } from "./pages/DevicesPage";
import { FansPage } from "./pages/FansPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupWizard } from "./pages/SetupWizard";
import { SyncPage } from "./pages/SyncPage";

type Tab = "devices" | "sync" | "profiles" | "fans" | "settings";

const NAV: Array<{ id: Tab; num: string; title: string }> = [
  { id: "devices", num: "01", title: "Устройства" },
  { id: "sync", num: "02", title: "Синхронизация" },
  { id: "profiles", num: "03", title: "Профили" },
  { id: "fans", num: "04", title: "Вентиляторы" },
  { id: "settings", num: "05", title: "Настройки" },
];

function statusInfo(status: ConnStatus): { title: string; sub: string } {
  switch (status.state) {
    case "connected":
      return { title: "OpenRGB подключён", sub: `${status.address} · v${status.protocol}` };
    case "connecting":
      return { title: "Подключение…", sub: "Поиск OpenRGB SDK" };
    case "demo":
      return { title: "Демо-стенд", sub: "7 виртуальных устр." };
    case "error":
      return { title: "Нет связи с SDK", sub: status.message };
    case "disconnected":
      return { title: "Отключено", sub: "SDK остановлен" };
  }
}

function Shell() {
  const [tab, setTab] = useState<Tab>("devices");
  const [dismissedVer, setDismissedVer] = useState<string | null>(null);
  const [dismissedPawn, setDismissedPawn] = useState(false);
  const [dismissedConflicts, setDismissedConflicts] = useState(false);
  const {
    lighting,
    status,
    update,
    version,
    components,
    conflicts,
    updateLighting,
    installUpdate,
    installComponents,
    toastMessage,
  } = useStore();
  const activeConflicts = conflicts.items.filter((c) => c.active);
  const st = statusInfo(status);

  const showUpdateBanner =
    (update.state === "available" && dismissedVer !== update.version) ||
    update.state === "downloading" ||
    update.state === "installing";

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <Wordmark />
          <span className="label">Lighting OS · v{version}</span>
        </div>

        <nav className="nav" aria-label="Разделы">
          {NAV.map((item) => (
            <button
              key={item.id}
              id={`nav-${item.id}`}
              type="button"
              aria-current={tab === item.id ? "page" : undefined}
              onClick={() => setTab(item.id)}
            >
              <span className="num">{item.num}</span>
              <span>{item.title}</span>
            </button>
          ))}
        </nav>

        <div className="sidebar-foot">
          <div className="power">
            <div className="row between">
              <span className="label">Питание LED</span>
              <Switch
                id="master-power"
                label="Питание подсветки"
                checked={lighting.power}
                onChange={(power) => updateLighting((l) => ({ ...l, power }))}
              />
            </div>

            <Slider
              id="master-brightness"
              label="Общая яркость"
              value={lighting.masterBrightness}
              onChange={(masterBrightness) => updateLighting((l) => ({ ...l, masterBrightness }))}
            />
          </div>

          <div
            className="status"
            data-state={status.state}
            title={st.sub}
            role="status"
            onClick={() => setTab("settings")}
            style={{ cursor: "pointer" }}
          >
            <span className="led" />
            <div className="meta">
              <span style={{ fontSize: 13, fontWeight: 500 }}>{st.title}</span>
              <span>{st.sub}</span>
            </div>
          </div>
        </div>
      </aside>

      <main className="main">
        {activeConflicts.length > 0 && !dismissedConflicts && (
          <div className="banner" style={{ marginBottom: 24, maxWidth: 1200 }}>
            <div className="row">
              <span className="mark" />
              <div>
                <strong>Подсветку перехватывают: {activeConflicts.map((c) => c.name).join(", ")}</strong>
                <div className="dim">Пока они запущены, цвета UniRGB могут сбрасываться или мерцать.</div>
              </div>
            </div>
            <div className="row">
              <button type="button" className="btn small" onClick={() => setDismissedConflicts(true)}>
                Позже
              </button>
              <button
                id="btn-banner-conflicts"
                type="button"
                className="btn small primary"
                onClick={() => {
                  setTab("settings");
                  window.setTimeout(() => document.getElementById("conflicts")?.scrollIntoView({ behavior: "smooth" }), 50);
                }}
              >
                Разобраться
              </button>
            </div>
          </div>
        )}

        {components.supported && components.mode === "user" && !dismissedPawn && (
          <div className="banner" style={{ marginBottom: 24, maxWidth: 1200 }}>
            <div className="row">
              <span className="mark" />
              <div>
                <strong>Подсветка RAM и материнской платы пока недоступна</strong>
                <div className="dim">
                  OpenRGB работает без драйвера PawnIO — видны только USB-устройства. Установка займёт пару секунд и
                  один запрос UAC.
                </div>
              </div>
            </div>
            <div className="row">
              <button type="button" className="btn small" onClick={() => setDismissedPawn(true)}>
                Позже
              </button>
              <button
                id="btn-banner-pawnio"
                type="button"
                className="btn small primary"
                disabled={components.busy}
                onClick={installComponents}
              >
                {components.busy ? "Установка…" : "Включить полный доступ"}
              </button>
            </div>
          </div>
        )}

        {components.update.state === "available" && dismissedVer !== `orgb-${components.update.version}` && (
          <div className="banner" style={{ marginBottom: 24, maxWidth: 1200 }}>
            <div className="row">
              <span className="mark" />
              <div>
                <strong>Доступен OpenRGB {components.update.version}</strong>
                <div className="dim">Обновление установится из настроек, подсветка перезапустится на пару секунд.</div>
              </div>
            </div>
            <div className="row">
              <button
                type="button"
                className="btn small"
                onClick={() =>
                  components.update.state === "available" && setDismissedVer(`orgb-${components.update.version}`)
                }
              >
                Позже
              </button>
              <button type="button" className="btn small primary" onClick={() => setTab("settings")}>
                Открыть
              </button>
            </div>
          </div>
        )}

        {showUpdateBanner && (
          <div className="banner" style={{ marginBottom: 24, maxWidth: 1200 }}>
            <div className="row">
              <span className="mark" />
              <div>
                {update.state === "available" && (
                  <>
                    <strong>Доступно обновление UniRGB v{update.version}</strong>
                    <div className="dim">
                      Установится автоматически поверх текущей копии с перезапуском программы.
                    </div>
                  </>
                )}
                {update.state === "downloading" && (
                  <>
                    <strong>Загрузка обновления v{update.version}… {update.percent}%</strong>
                    <div className="dim">Скачивание и проверка целостности исполняемого модуля</div>
                  </>
                )}
                {update.state === "installing" && (
                  <>
                    <strong>Применение обновления v{update.version}…</strong>
                    <div className="dim">Сейчас UniRGB перезапустится автоматически</div>
                  </>
                )}
              </div>
            </div>
            {update.state === "available" && (
              <div className="row">
                <button
                  type="button"
                  className="btn small"
                  onClick={() => setDismissedVer(update.version)}
                >
                  Позже
                </button>
                <button
                  id="btn-banner-update"
                  type="button"
                  className="btn small primary"
                  onClick={installUpdate}
                >
                  Обновить сейчас
                </button>
              </div>
            )}
          </div>
        )}

        {tab === "devices" && <DevicesPage onGoSync={() => setTab("sync")} />}
        {tab === "sync" && <SyncPage />}
        {tab === "profiles" && <ProfilesPage />}
        {tab === "fans" && <FansPage />}
        {tab === "settings" && <SettingsPage />}
      </main>

      {toastMessage && (
        <div className="toast" role="status">
          {toastMessage.text}
        </div>
      )}
    </div>
  );
}

export default function App() {
  const [mode, setMode] = useState<LaunchMode | null>(null);

  useEffect(() => {
    api
      .launchMode()
      .then(setMode)
      .catch(() => setMode("app"));
  }, []);

  if (!mode) {
    return (
      <div className="boot">
        <div className="boot-dots" aria-label="Загрузка">
          <i />
          <i />
          <i />
        </div>
      </div>
    );
  }

  if (mode === "setup" || mode === "uninstall") {
    return <SetupWizard mode={mode} />;
  }

  return (
    <StoreProvider>
      <Shell />
    </StoreProvider>
  );
}
