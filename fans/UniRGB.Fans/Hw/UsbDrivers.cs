// USB fan controllers not covered by LibreHardwareMonitor. Byte-level facts
// come from public protocol documentation (FanControl.LianLi docs, liquidctl
// driver docs); see THIRD_PARTY_NOTICES.md. Nothing here has been verified on
// hardware by the UniRGB authors.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using UniRGB.Fans.Core;

namespace UniRGB.Fans.Hw
{
    /// <summary>Common plumbing for a simple per-channel control.</summary>
    sealed class Channel : IFanControl
    {
        readonly Action<double> _set;
        readonly Action _reset;
        public Channel(string id, string name, string device, string kind, double floor, double keepalive, string resetDescription, Action<double> set, Action reset)
        {
            Id = id; Name = name; Device = device; Kind = kind; Floor = floor; KeepaliveSeconds = keepalive;
            ResetDescription = resetDescription; _set = set; _reset = reset;
        }
        public string Id { get; }
        public string Name { get; }
        public string Device { get; }
        public string Kind { get; }
        public double Floor { get; }
        public double KeepaliveSeconds { get; }
        public string ResetDescription { get; }
        public double? Rpm { get; set; }
        public double? Duty { get; private set; }
        public bool Managed { get; private set; }

        public void Set(double percent)
        {
            percent = Math.Max(Floor, CurveMath.Clamp(percent));
            _set(percent);
            Duty = percent;
            Managed = true;
        }

        public void Reset()
        {
            _reset();
            Duty = null;
            Managed = false;
        }
    }

    abstract class UsbProvider : IProvider
    {
        protected readonly HidDevice Dev;
        protected readonly List<IFanControl> ControlList = new List<IFanControl>();
        protected readonly List<TempReading> TempList = new List<TempReading>();
        protected readonly List<RpmReading> RpmList = new List<RpmReading>();
        protected readonly string Key;

        protected UsbProvider(HidInfo info, string prefix)
        {
            Dev = HidDevice.Open(info);
            Key = prefix + "/" + Ids.Hash(info.Path);
        }

        public abstract string Name { get; }
        public IReadOnlyList<IFanControl> Controls => ControlList;
        public IReadOnlyList<TempReading> Temps => TempList;
        public IReadOnlyList<RpmReading> Rpms => RpmList;
        public abstract void Update();

        public virtual void Dispose()
        {
            foreach (var c in ControlList.Where(c => c.Managed).ToList())
            {
                try { c.Reset(); } catch (Exception e) { Log.Write($"{Name}: reset {c.Name}: {e.Message}"); }
            }
            Dev.Dispose();
        }

        protected static void Pause() => Thread.Sleep(20);
    }

    // -----------------------------------------------------------------------
    // Lian Li UNI FAN hubs (SL / AL / SL-Infinity / SL v2 / AL v2)
    // -----------------------------------------------------------------------

    sealed class LianLiUniProvider : UsbProvider, IHubProvider
    {
        public string HubKey => Key;
        public int Groups => LianLiUniProtocol.HasQuantity(_family) ? 4 : 0;
        public int[] Fans { get; private set; }

        public void ApplyFans(int[] fans)
        {
            if (Groups == 0 || fans == null || fans.Length != 4) return;
            for (int g = 0; g < 4; g++)
            {
                Dev.SetFeature(LianLiUniProtocol.FanQuantity(g, fans[g]));
                Pause();
            }
            Fans = fans.Select(f => Math.Max(0, Math.Min(4, f))).ToArray();
            Log.Write($"{Name}: fans per group {string.Join(",", Fans)}");
        }

        readonly UniFamily _family;
        readonly Channel[] _ch = new Channel[4];
        public override string Name { get; }

        LianLiUniProvider(HidInfo info, UniFamily family, int index) : base(info, "lianli-uni")
        {
            _family = family;
            Name = $"Lian Li UNI Hub {family}" + (index > 0 ? $" #{index + 1}" : "");
            for (int i = 0; i < 4; i++)
            {
                int ch = i;
                _ch[i] = new Channel($"{Key}/ch{ch + 1}", $"Канал {ch + 1}", Name, "fan", 0, 15,
                    "синхронизация с PWM материнской платы",
                    p =>
                    {
                        Dev.SetFeature(LianLiUniProtocol.Manual(_family, ch)); Pause();
                        Dev.SetFeature(LianLiUniProtocol.SetSpeed(_family, ch, p)); Pause();
                    },
                    () => { Dev.SetFeature(LianLiUniProtocol.MotherboardSync(_family, ch)); Pause(); });
            }
            Update();
            // Show only channels with a fan; if detection is inconclusive show all four.
            var present = _ch.Where(c => (c.Rpm ?? 0) > 0).ToList();
            foreach (var c in present.Count > 0 ? present : _ch.ToList())
            {
                ControlList.Add(c);
                RpmList.Add(new RpmReading { Id = c.Id + "/rpm", Name = c.Name, Device = Name });
            }
        }

        public static IEnumerable<IProvider> Discover()
        {
            var infos = HidDevice.Enumerate((v, p) => v == 0x0CF2 && LianLiUniProtocol.FamilyFor(p) != null)
                .Where(i => i.FeatureLen > 0)
                .GroupBy(i => i.Path).Select(g => g.First()).ToList();
            int n = 0;
            foreach (var info in infos)
            {
                LianLiUniProvider p = null;
                try { p = new LianLiUniProvider(info, LianLiUniProtocol.FamilyFor(info.Pid).Value, n++); }
                catch (Exception e) { Log.Write($"Lian Li UNI {info.Pid:x4}: {e.Message}"); }
                if (p != null) yield return p;
            }
        }

        public override void Update()
        {
            Dev.SetFeature(LianLiUniProtocol.RpmPrimer());
            Pause();
            var report = Dev.GetInputReport(LianLiUniProtocol.ReportId);
            for (int i = 0; i < 4; i++)
            {
                var rpm = LianLiUniProtocol.DecodeRpm(_family, report, i);
                if (rpm != null) _ch[i].Rpm = rpm; // implausible reads keep the last good value
            }
            foreach (var r in RpmList) r.Rpm = _ch.First(c => r.Id == c.Id + "/rpm").Rpm;
        }
    }

    // -----------------------------------------------------------------------
    // Lian Li GALAHAD II Trinity (fan + pump)
    // -----------------------------------------------------------------------

    sealed class Galahad2Provider : UsbProvider
    {
        readonly Channel _fan, _pump;
        public override string Name => "Lian Li GALAHAD II Trinity";

        Galahad2Provider(HidInfo info) : base(info, "lianli-ga2")
        {
            // The cooler holds the last duty across power cuts and has no thermal
            // failsafe, so "reset" leaves it at safe fixed values.
            _fan = new Channel($"{Key}/fan", "Вентиляторы радиатора", Name, "fan", 0, 15, "фиксированно 60%",
                p => Send(Galahad2Protocol.SetFan(p)), () => Send(Galahad2Protocol.SetFan(60)));
            _pump = new Channel($"{Key}/pump", "Помпа", Name, "pump", Galahad2Protocol.PumpFloor, 15, "фиксированно 100%",
                p => Send(Galahad2Protocol.SetPump(p)), () => Send(Galahad2Protocol.SetPump(100)));
            ControlList.Add(_fan);
            ControlList.Add(_pump);
            RpmList.Add(new RpmReading { Id = _fan.Id + "/rpm", Name = _fan.Name, Device = Name });
            RpmList.Add(new RpmReading { Id = _pump.Id + "/rpm", Name = _pump.Name, Device = Name });
        }

        void Send(byte[] frame)
        {
            Dev.FlushQueue();
            Dev.Write(frame);
            Pause();
        }

        public static IEnumerable<IProvider> Discover()
        {
            foreach (var info in HidDevice.Enumerate((v, p) => Galahad2Protocol.IsTrinity(v, p))
                         .Where(i => i.UsagePage == Galahad2Protocol.UsagePage))
            {
                Galahad2Provider p = null;
                try { p = new Galahad2Provider(info); }
                catch (Exception e) { Log.Write($"Galahad II {info.Pid:x4}: {e.Message}"); }
                if (p != null) yield return p;
            }
        }

        public override void Update()
        {
            Dev.FlushQueue();
            Dev.Write(Galahad2Protocol.Handshake());
            var sw = Stopwatch.StartNew();
            for (int i = 0; i < 32 && sw.ElapsedMilliseconds < 1000; i++)
            {
                var r = Dev.Read(Math.Max(10, 1000 - (int)sw.ElapsedMilliseconds));
                if (r == null) break;
                var hs = Galahad2Protocol.DecodeHandshake(r);
                if (hs == null) continue;
                _fan.Rpm = hs.Value.fan;
                _pump.Rpm = hs.Value.pump;
                break;
            }
            RpmList[0].Rpm = _fan.Rpm;
            RpmList[1].Rpm = _pump.Rpm;
        }
    }

    // -----------------------------------------------------------------------
    // Corsair Commander Pro / Obsidian 1000D
    // -----------------------------------------------------------------------

    sealed class CommanderProProvider : UsbProvider
    {
        readonly List<(int fan, Channel ch)> _fans = new List<(int, Channel)>();
        readonly List<int> _probes = new List<int>();
        public override string Name => "Corsair Commander Pro";

        CommanderProProvider(HidInfo info) : base(info, "corsair-cpro")
        {
            var modes = Cmd(CommanderProProtocol.GetFanModes);
            for (int f = 0; f < CommanderProProtocol.FanCount; f++)
            {
                if (!CommanderProProtocol.Connected(modes, f)) continue;
                int fan = f;
                // The firmware has no "auto" to hand back to; reset leaves a safe duty.
                var ch = new Channel($"{Key}/fan{fan + 1}", $"Вентилятор {fan + 1}", Name, "fan", 0, 15, "фиксированно 70%",
                    p => Cmd(CommanderProProtocol.SetFanDuty, (byte)fan, (byte)Math.Round(p)),
                    () => Cmd(CommanderProProtocol.SetFanDuty, (byte)fan, 70));
                _fans.Add((fan, ch));
                ControlList.Add(ch);
                RpmList.Add(new RpmReading { Id = ch.Id + "/rpm", Name = ch.Name, Device = Name });
            }
            var probes = Cmd(CommanderProProtocol.GetTempConfig);
            for (int t = 0; t < 4; t++)
            {
                if (probes == null || probes.Length <= t + 1 || probes[t + 1] == 0) continue;
                _probes.Add(t);
                TempList.Add(new TempReading { Id = $"{Key}/temp{t + 1}", Name = $"Датчик {t + 1}", Device = Name });
            }
        }

        byte[] Cmd(byte cmd, params byte[] data)
        {
            Dev.FlushQueue();
            Dev.Write(CommanderProProtocol.Command(cmd, data));
            return Dev.Read(500);
        }

        public static IEnumerable<IProvider> Discover()
        {
            foreach (var info in HidDevice.Enumerate((v, p) => v == CommanderProProtocol.Vid && CommanderProProtocol.Pids.Contains(p)))
            {
                CommanderProProvider p = null;
                try { p = new CommanderProProvider(info); }
                catch (Exception e) { Log.Write($"Commander Pro: {e.Message}"); }
                if (p != null) yield return p;
            }
        }

        public override void Update()
        {
            for (int i = 0; i < _fans.Count; i++)
            {
                var r = Cmd(CommanderProProtocol.GetFanRpm, (byte)_fans[i].fan);
                if (r != null) _fans[i].ch.Rpm = CommanderProProtocol.U16(r);
                RpmList[i].Rpm = _fans[i].ch.Rpm;
            }
            for (int i = 0; i < _probes.Count; i++)
            {
                var r = Cmd(CommanderProProtocol.GetTemp, (byte)_probes[i]);
                TempList[i].Value = r == null ? (double?)null : CommanderProProtocol.U16(r) / 100.0;
            }
        }
    }

    // -----------------------------------------------------------------------
    // NZXT Smart Device V2 / RGB & Fan Controller
    // -----------------------------------------------------------------------

    sealed class NzxtSmart2Provider : UsbProvider
    {
        readonly Channel[] _ch = new Channel[NzxtSmart2Protocol.FanCount];
        public override string Name => "NZXT Smart Device V2 / RGB & Fan Controller";

        NzxtSmart2Provider(HidInfo info) : base(info, "nzxt-smart2")
        {
            foreach (var m in NzxtSmart2Protocol.InitReporting()) Dev.Write(m);
            byte[] status = null;
            var sw = Stopwatch.StartNew();
            while (status == null && sw.ElapsedMilliseconds < 1500)
            {
                var r = Dev.Read(300);
                if (NzxtSmart2Protocol.DecodeStatus(r) != null) status = r;
            }
            for (int i = 0; i < _ch.Length; i++)
            {
                int ch = i;
                _ch[i] = new Channel($"{Key}/fan{ch + 1}", $"Вентилятор {ch + 1}", Name, "fan", 0, 15, "фиксированно 70%",
                    p => Dev.Write(NzxtSmart2Protocol.SetDuty(ch, p)),
                    () => Dev.Write(NzxtSmart2Protocol.SetDuty(ch, 70)));
                if (status == null || NzxtSmart2Protocol.Connected(status, ch))
                {
                    ControlList.Add(_ch[i]);
                    RpmList.Add(new RpmReading { Id = _ch[i].Id + "/rpm", Name = _ch[i].Name, Device = Name });
                }
            }
        }

        public static IEnumerable<IProvider> Discover()
        {
            foreach (var info in HidDevice.Enumerate((v, p) => v == NzxtSmart2Protocol.Vid && NzxtSmart2Protocol.Pids.Contains(p)))
            {
                NzxtSmart2Provider p = null;
                try { p = new NzxtSmart2Provider(info); }
                catch (Exception e) { Log.Write($"NZXT {info.Pid:x4}: {e.Message}"); }
                if (p != null) yield return p;
            }
        }

        public override void Update()
        {
            // The device streams status reports; drain what is queued, keep the newest.
            int[] rpm = null;
            for (int i = 0; i < 8; i++)
            {
                var r = Dev.Read(i == 0 ? 600 : 5);
                if (r == null) break;
                rpm = NzxtSmart2Protocol.DecodeStatus(r) ?? rpm;
            }
            if (rpm == null) return;
            for (int i = 0; i < _ch.Length; i++) _ch[i].Rpm = rpm[i];
            foreach (var r in RpmList) r.Rpm = _ch.First(c => r.Id == c.Id + "/rpm").Rpm;
        }
    }

    public static class UsbDrivers
    {
        public static List<IProvider> DiscoverAll()
        {
            var list = new List<IProvider>();
            void Add(Func<IEnumerable<IProvider>> f, string what)
            {
                try { list.AddRange(f()); } catch (Exception e) { Log.Write($"{what}: {e.Message}"); }
            }
            Add(LianLiUniProvider.Discover, "Lian Li UNI");
            Add(Galahad2Provider.Discover, "Galahad II");
            Add(CommanderProProvider.Discover, "Commander Pro");
            Add(NzxtSmart2Provider.Discover, "NZXT");
            return list;
        }
    }
}
