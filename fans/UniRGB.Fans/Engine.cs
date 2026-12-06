using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using UniRGB.Fans.Core;
using UniRGB.Fans.Hw;

namespace UniRGB.Fans
{
    public static class Log
    {
        static readonly object Gate = new object();
        public static string Path = System.IO.Path.Combine(Paths.Dir, "fans.log");
        public static bool Console;

        public static void Write(string line)
        {
            var text = $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {line}";
            lock (Gate)
            {
                if (Console) System.Console.WriteLine(text);
                try
                {
                    Directory.CreateDirectory(Paths.Dir);
                    var fi = new FileInfo(Path);
                    if (fi.Exists && fi.Length > 1_000_000) File.Delete(Path);
                    File.AppendAllText(Path, text + Environment.NewLine);
                }
                catch { /* logging must never break fan control */ }
            }
        }
    }

    public static class Paths
    {
        public static string Dir => System.IO.Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "UniRGB");
        public static string Config => System.IO.Path.Combine(Dir, "fans.json");
    }

    public static class Json
    {
        public static readonly JsonSerializerOptions Options = new JsonSerializerOptions
        {
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            DictionaryKeyPolicy = null,
            WriteIndented = false,
        };
    }

    /// <summary>The 1 Hz control loop.</summary>
    public sealed class Engine : IDisposable
    {
        readonly object _gate = new object();
        readonly bool _readOnly;
        List<IProvider> _providers = new List<IProvider>();
        FansConfig _config = new FansConfig();
        readonly Dictionary<string, (double duty, double anchor)> _curveState = new Dictionary<string, (double, double)>();
        readonly Dictionary<string, DateTime> _curveLastGood = new Dictionary<string, DateTime>();
        readonly Dictionary<string, DateTime> _lastSent = new Dictionary<string, DateTime>();
        readonly Dictionary<string, string> _errors = new Dictionary<string, string>();
        Thread _thread;
        volatile bool _stop;
        DateTime _started = DateTime.UtcNow;

        public Engine(bool readOnly = false)
        {
            _readOnly = readOnly;
        }

        public void Start()
        {
            _config = LoadConfig();
            Discover();
            _thread = new Thread(Loop) { IsBackground = true, Name = "fans-loop" };
            _thread.Start();
        }

        public void Discover()
        {
            lock (_gate)
            {
                foreach (var p in _providers) SafeDispose(p);
                var list = new List<IProvider>();
                try { list.Add(new LhmProvider()); }
                catch (Exception e) { Error("lhm", "LibreHardwareMonitor: " + e.Message); }
                list.AddRange(UsbDrivers.DiscoverAll());
                _providers = list;
                ApplyHubFans();
                Log.Write("providers: " + string.Join(", ", list.Select(p => $"{p.Name} ({p.Controls.Count} ctl)")));
            }
        }

        void Loop()
        {
            while (!_stop)
            {
                var t0 = DateTime.UtcNow;
                try { Tick(); } catch (Exception e) { Log.Write("tick: " + e); }
                var rest = TimeSpan.FromSeconds(1) - (DateTime.UtcNow - t0);
                if (rest > TimeSpan.Zero) Thread.Sleep(rest);
            }
        }

        public void Tick()
        {
            lock (_gate)
            {
                foreach (var p in _providers)
                {
                    try { p.Update(); _errors.Remove(p.Name); }
                    catch (Exception e) { Error(p.Name, e.Message); }
                }
                if (_readOnly) return;

                var temps = _providers.SelectMany(p => p.Temps).Where(t => t.Value.HasValue)
                    .GroupBy(t => t.Id).ToDictionary(g => g.Key, g => g.First().Value.Value);

                var duties = new Dictionary<string, double?>();
                var lost = new HashSet<string>();
                foreach (var c in _config.Curves)
                {
                    var vals = c.Sensors.Where(temps.ContainsKey).Select(s => temps[s]).ToList();
                    if (vals.Count == 0)
                    {
                        DateTime last = _curveLastGood.TryGetValue(c.Id, out var l) ? l : _started;
                        if ((DateTime.UtcNow - last).TotalSeconds > Policy.SensorGraceSeconds) lost.Add(c.Id);
                        duties[c.Id] = _curveState.TryGetValue(c.Id, out var prev) ? prev.duty : (double?)null;
                        continue;
                    }
                    _curveLastGood[c.Id] = DateTime.UtcNow;
                    double temp = vals.Max();
                    _curveState.TryGetValue(c.Id, out var st);
                    var res = CurveMath.WithHysteresis(c.Points, temp, c.Hysteresis,
                        _curveState.ContainsKey(c.Id) ? st.duty : (double?)null, st.anchor);
                    _curveState[c.Id] = res;
                    duties[c.Id] = res.duty;
                }

                foreach (var ctl in _providers.SelectMany(p => p.Controls))
                {
                    _config.Assignments.TryGetValue(ctl.Id, out var a);
                    bool curveLost = a != null && a.Mode == Modes.Curve && (lost.Contains(a.Curve) || !_config.Curves.Any(c => c.Id == a.Curve));
                    var target = Policy.Target(a, ctl.Floor, id => duties.TryGetValue(id, out var d) ? d : null, curveLost);
                    try
                    {
                        if (target == null)
                        {
                            if (ctl.Managed) { ctl.Reset(); _lastSent.Remove(ctl.Id); }
                            continue;
                        }
                        bool changed = !ctl.Managed || ctl.Duty == null || Math.Abs(ctl.Duty.Value - target.Value) >= 1;
                        bool keepalive = ctl.KeepaliveSeconds > 0 && (!_lastSent.TryGetValue(ctl.Id, out var at)
                                                                      || (DateTime.UtcNow - at).TotalSeconds >= ctl.KeepaliveSeconds);
                        if (changed || keepalive)
                        {
                            ctl.Set(target.Value);
                            _lastSent[ctl.Id] = DateTime.UtcNow;
                        }
                        _errors.Remove(ctl.Id);
                    }
                    catch (Exception e) { Error(ctl.Id, $"{ctl.Device} / {ctl.Name}: {e.Message}"); }
                }
            }
        }

        void Error(string key, string message)
        {
            if (!_errors.TryGetValue(key, out var old) || old != message) Log.Write(message);
            _errors[key] = message;
        }

        // -------------------------------------------------------------------
        // State & config (IPC)
        // -------------------------------------------------------------------

        public object Snapshot()
        {
            lock (_gate)
            {
                return new
                {
                    version = typeof(Engine).Assembly.GetName().Version.ToString(3),
                    controls = _providers.SelectMany(p => p.Controls).Select(c => new
                    {
                        id = c.Id, name = c.Name, device = c.Device, kind = c.Kind, floor = c.Floor,
                        rpm = c.Rpm, duty = c.Duty, managed = c.Managed, resetDescription = c.ResetDescription,
                    }).ToList(),
                    temps = _providers.SelectMany(p => p.Temps).Select(t => new { id = t.Id, name = t.Name, device = t.Device, value = t.Value }).ToList(),
                    rpms = _providers.SelectMany(p => p.Rpms).Select(t => new { id = t.Id, name = t.Name, device = t.Device, rpm = t.Rpm }).ToList(),
                    curves = _curveState.ToDictionary(k => k.Key, k => k.Value.duty),
                    config = _config,
                    errors = _errors.Values.ToList(),
                    hubs = _providers.OfType<IHubProvider>().Where(h => h.Groups > 0)
                        .Select(h => new { key = h.HubKey, name = h.Name, groups = h.Groups, fans = h.Fans }).ToList(),
                };
            }
        }

        public void SetConfig(FansConfig cfg)
        {
            if (cfg == null) throw new ArgumentException("config is null");
            foreach (var c in cfg.Curves)
            {
                if (string.IsNullOrWhiteSpace(c.Id)) throw new ArgumentException("curve without id");
                if (c.Points == null || c.Points.Count < 2) throw new ArgumentException($"curve {c.Name}: need at least 2 points");
            }
            lock (_gate)
            {
                bool hubsChanged = !SameHubFans(_config.HubFans, cfg.HubFans);
                _config = cfg;
                if (hubsChanged) ApplyHubFans();
                foreach (var id in _curveState.Keys.Where(k => !cfg.Curves.Any(c => c.Id == k)).ToList()) _curveState.Remove(id);
                SaveConfig(cfg);
            }
        }

        static bool SameHubFans(Dictionary<string, int[]> a, Dictionary<string, int[]> b)
        {
            a = a ?? new Dictionary<string, int[]>();
            b = b ?? new Dictionary<string, int[]>();
            return a.Count == b.Count && a.All(kv => b.TryGetValue(kv.Key, out var v) && v != null && kv.Value != null && v.SequenceEqual(kv.Value));
        }

        /// <summary>Writes configured fan counts. Hubs without an entry are left untouched.</summary>
        void ApplyHubFans()
        {
            if (_readOnly || _config.HubFans == null) return;
            foreach (var hub in _providers.OfType<IHubProvider>())
            {
                if (!_config.HubFans.TryGetValue(hub.HubKey, out var fans)) continue;
                try { hub.ApplyFans(fans); }
                catch (Exception e) { Error(hub.Name, "fan count: " + e.Message); }
            }
        }

        public void ResetAll()
        {
            lock (_gate)
            {
                _config.Assignments.Clear();
                SaveConfig(_config);
                foreach (var c in _providers.SelectMany(p => p.Controls).Where(c => c.Managed).ToList())
                {
                    try { c.Reset(); } catch (Exception e) { Error(c.Id, e.Message); }
                }
            }
        }

        static FansConfig LoadConfig()
        {
            try
            {
                if (File.Exists(Paths.Config))
                    return JsonSerializer.Deserialize<FansConfig>(File.ReadAllText(Paths.Config), Json.Options) ?? new FansConfig();
            }
            catch (Exception e) { Log.Write("config: " + e.Message); }
            return new FansConfig();
        }

        static void SaveConfig(FansConfig cfg)
        {
            Directory.CreateDirectory(Paths.Dir);
            var tmp = Paths.Config + ".tmp";
            File.WriteAllText(tmp, JsonSerializer.Serialize(cfg, Json.Options));
            if (File.Exists(Paths.Config)) File.Replace(tmp, Paths.Config, null);
            else File.Move(tmp, Paths.Config);
        }

        static void SafeDispose(IDisposable d)
        {
            try { d.Dispose(); } catch (Exception e) { Log.Write("dispose: " + e.Message); }
        }

        /// <summary>Stops the loop and hands every channel back to its default.</summary>
        public void Dispose()
        {
            _stop = true;
            _thread?.Join(3000);
            lock (_gate)
            {
                foreach (var p in _providers) SafeDispose(p);
                _providers.Clear();
            }
        }
    }
}
