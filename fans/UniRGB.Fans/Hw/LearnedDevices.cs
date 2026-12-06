// Runs drivers produced by learning mode: renders frames with DriverRender
// and sends them through the Win32 HID API.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using UniRGB.Fans.Core;

namespace UniRGB.Fans.Hw
{
    public sealed class LearnedDevices : IDisposable
    {
        sealed class Slot
        {
            public LearnedDriver Driver;
            public HidDevice Dev;
            public DateTime RetryAt;
            public string Error;
            public readonly object Gate = new object();
        }

        readonly Dictionary<string, Slot> _slots = new Dictionary<string, Slot>();
        readonly object _gate = new object();
        static string Dir => Path.Combine(Paths.Dir, "learned");
        static string BootFile => Path.Combine(Dir, "boot.json");

        public LearnedDevices()
        {
            Reload();
        }

        public void Reload()
        {
            lock (_gate)
            {
                foreach (var s in _slots.Values) s.Dev?.Dispose();
                _slots.Clear();
                if (!Directory.Exists(Dir)) return;
                foreach (var f in Directory.GetFiles(Dir, "*.driver.json"))
                {
                    try
                    {
                        var d = JsonSerializer.Deserialize<LearnedDriver>(File.ReadAllText(f), Json.Options);
                        if (d?.Id != null && d.Leds > 0) _slots[d.Id] = new Slot { Driver = d };
                    }
                    catch (Exception e) { Log.Write($"learned {Path.GetFileName(f)}: {e.Message}"); }
                }
            }
        }

        public object List()
        {
            lock (_gate)
                return _slots.Values.Select(s => new
                {
                    id = s.Driver.Id,
                    name = s.Driver.Name,
                    deviceKind = s.Driver.DeviceKind,
                    vid = s.Driver.Vid,
                    pid = s.Driver.Pid,
                    leds = s.Driver.Leds,
                    present = HidDevice.Enumerate((v, p) => v == s.Driver.Vid && p == s.Driver.Pid).Count > 0,
                    error = s.Error,
                }).ToList();
        }

        public HashSet<string> Ids()
        {
            lock (_gate) return new HashSet<string>(_slots.Keys);
        }

        public string Save(LearnedDriver d)
        {
            if (d == null || d.Leds <= 0 || d.Packets.Count == 0) throw new ArgumentException("пустой драйвер");
            Directory.CreateDirectory(Dir);
            d.Id = $"{d.Vid:x4}-{d.Pid:x4}";
            var path = Path.Combine(Dir, d.Id + ".driver.json");
            File.WriteAllText(path, JsonSerializer.Serialize(d, new JsonSerializerOptions(Json.Options) { WriteIndented = true }));
            Reload();
            return path;
        }

        public void Delete(string id)
        {
            var path = Path.Combine(Dir, Path.GetFileName(id) + ".driver.json");
            if (File.Exists(path)) File.Delete(path);
            Reload();
        }

        /// <summary>Sends one frame to a saved driver (3 bytes per LED).</summary>
        public void Frame(string id, byte[] rgb)
        {
            Slot s;
            lock (_gate)
                if (!_slots.TryGetValue(id, out s)) throw new ArgumentException("нет драйвера " + id);
            Send(s, rgb);
        }

        /// <summary>Sends a uniform color with a driver that is not saved yet (learning wizard test).</summary>
        public static void Test(LearnedDriver d, int[] color)
        {
            var s = new Slot { Driver = d };
            try { Send(s, DriverRender.Uniform(d.Leds, color), throwErrors: true); }
            finally { s.Dev?.Dispose(); }
        }

        static void Send(Slot s, byte[] rgb, bool throwErrors = false)
        {
            lock (s.Gate)
            {
                try
                {
                    if (s.Dev == null)
                    {
                        if (DateTime.UtcNow < s.RetryAt && !throwErrors) return;
                        s.Dev = Open(s.Driver);
                    }
                    foreach (var (packet, bytes) in s.Driver.Packets.Zip(DriverRender.Render(s.Driver, rgb), (p, b) => (p, b)))
                    {
                        Write(s.Dev, packet, bytes);
                        if (packet.DelayMs > 0) Thread.Sleep(Math.Min(20, packet.DelayMs));
                    }
                    s.Error = null;
                }
                catch (Exception e)
                {
                    s.Error = e.Message;
                    s.Dev?.Dispose();
                    s.Dev = null;
                    s.RetryAt = DateTime.UtcNow.AddSeconds(2);
                    if (throwErrors) throw;
                }
            }
        }

        static int NeededLength(LearnedPacket p, HidInfo i)
        {
            int len = p.Template.Length / 2;
            return p.Kind == "feature" ? i.FeatureLen : i.OutputLen;
        }

        static HidDevice Open(LearnedDriver d)
        {
            var all = HidDevice.Enumerate((v, p) => v == d.Vid && p == d.Pid);
            if (all.Count == 0) throw new InvalidOperationException("устройство не подключено");
            var mi = d.Interface >= 0 ? $"&mi_{d.Interface:x2}" : null;
            var byIface = mi == null ? all : all.Where(i => i.Path.ToLowerInvariant().Contains(mi)).ToList();
            if (byIface.Count == 0 && d.Interface <= 0) byIface = all.Where(i => !i.Path.ToLowerInvariant().Contains("&mi_")).ToList();
            var first = d.Packets[0];
            int len = first.Template.Length / 2;
            // A collection whose report length fits the packet (with or without the report-id byte).
            var fit = byIface.Where(i =>
            {
                int need = NeededLength(first, i);
                return need >= len && need <= len + 1;
            }).OrderByDescending(i => i.UsagePage >= 0xFF00).ToList();
            var pick = fit.FirstOrDefault() ?? byIface.OrderByDescending(i => NeededLength(first, i) >= len).FirstOrDefault();
            if (pick == null) throw new InvalidOperationException("не найден HID-интерфейс " + d.Interface);
            return HidDevice.Open(pick);
        }

        static void Write(HidDevice dev, LearnedPacket p, byte[] wire)
        {
            byte[] buf;
            if (p.Kind == "feature" || p.Kind == "output")
            {
                // HID API wants the report id first; on the wire it is present only when non-zero.
                buf = p.ReportId == 0 ? new byte[] { 0 }.Concat(wire).ToArray() : wire;
                if (p.Kind == "feature") dev.SetFeature(buf);
                else dev.SetOutputReport(buf);
            }
            else
            {
                int outLen = dev.Info.OutputLen;
                buf = outLen == wire.Length + 1 ? new byte[] { 0 }.Concat(wire).ToArray() : wire;
                dev.Write(buf);
            }
        }

        // --- power-on color for learned devices (no OpenRGB profile covers them) ---

        public void SetBoot(int[] color)
        {
            Directory.CreateDirectory(Dir);
            if (color == null) { if (File.Exists(BootFile)) File.Delete(BootFile); return; }
            File.WriteAllText(BootFile, JsonSerializer.Serialize(color));
        }

        public void ApplyBoot()
        {
            try
            {
                if (!File.Exists(BootFile)) return;
                var color = JsonSerializer.Deserialize<int[]>(File.ReadAllText(BootFile));
                if (color == null || color.Length != 3) return;
                List<Slot> slots;
                lock (_gate) slots = _slots.Values.ToList();
                foreach (var s in slots) Send(s, DriverRender.Uniform(s.Driver.Leds, color));
            }
            catch (Exception e) { Log.Write("learned boot: " + e.Message); }
        }

        public void Dispose()
        {
            lock (_gate)
            {
                foreach (var s in _slots.Values) s.Dev?.Dispose();
                _slots.Clear();
            }
        }
    }
}
