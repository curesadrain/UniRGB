import { Switch } from "../components/Controls";
import { EffectEditor } from "../components/EffectEditor";
import { RigPreview } from "../components/LedPreview";
import { useStore } from "../lib/store";

export function SyncPage() {
  const { devices, lighting, updateLighting, toast } = useStore();
  const totalLeds = devices.reduce((n, d) => n + d.ledCount, 0);

  const copyToDevices = () => {
    updateLighting((l) => {
      const nextDevices = { ...l.devices };
      for (const d of devices) {
        nextDevices[d.id] = {
          effect: JSON.parse(JSON.stringify(l.syncEffect)),
          zones: {},
        };
      }
      return { ...l, sync: false, devices: nextDevices };
    });
    toast("Эффект скопирован в каждое устройство отдельно");
  };

  return (
    <div className="page">
      <header className="page-head">
        <div className="titles">
          <p className="label">
            02 / Единое полотно · {devices.length} устр. · {totalLeds} LED
          </p>
          <h1>Синхронизация</h1>
        </div>

        <div className="row">
          <span className="mono dim" style={{ fontSize: 12 }}>
            {lighting.sync ? "ВКЛЮЧЕНА" : "ВЫКЛЮЧЕНА"}
          </span>
          <Switch
            id="sync-master-toggle"
            label="Синхронизировать все устройства"
            checked={lighting.sync}
            onChange={(sync) => updateLighting((l) => ({ ...l, sync }))}
          />
        </div>
      </header>

      <section className="card section">
        <div className="row between">
          <div>
            <p className="label">Сквозная развёртка</p>
            <h2>Весь компьютер как единая световая полоса</h2>
          </div>
          {devices.length > 0 && (
            <button type="button" className="btn small" onClick={copyToDevices}>
              Разнести по устройствам
            </button>
          )}
        </div>

        <div className="card" style={{ background: "var(--bg)", padding: "14px 18px" }}>
          {devices.length > 0 ? (
            <RigPreview devices={devices} />
          ) : (
            <p className="mono dim" style={{ margin: 0 }}>
              Нет активных устройств для предпросмотра
            </p>
          )}
        </div>

        <EffectEditor
          effect={lighting.syncEffect}
          onChange={(syncEffect) =>
            updateLighting((l) => ({
              ...l,
              sync: true,
              syncEffect,
            }))
          }
        />
      </section>
    </div>
  );
}
