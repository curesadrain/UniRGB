import { useEffect, useState, type FormEvent } from "react";
import { Segmented, Switch } from "../components/Controls";
import { useStore } from "../lib/store";

export function SettingsPage() {
  const { settings, status, autostart, version, updateSettings, reconnect, setAutostart, toast } = useStore();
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

  return (
    <div className="page">
      <header className="page-head">
        <div className="titles">
          <p className="label">04 / Система и SDK · v{version}</p>
          <h1>Настройки</h1>
        </div>
      </header>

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
