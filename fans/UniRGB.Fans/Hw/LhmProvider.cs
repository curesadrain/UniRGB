// Motherboard Super I/O / EC fans, GPU fans and CPU/GPU/board temperatures
// through LibreHardwareMonitorLib (MPL-2.0), which reaches the hardware via
// the PawnIO driver.
using System;
using System.Collections.Generic;
using System.Linq;
using LibreHardwareMonitor.Hardware;

namespace UniRGB.Fans.Hw
{
    sealed class LhmControl : IFanControl
    {
        readonly ISensor _control;
        readonly ISensor _fan;
        public LhmControl(ISensor control, ISensor fan, string device)
        {
            _control = control;
            _fan = fan;
            Device = device;
            Id = "lhm" + control.Identifier;
            Name = fan != null ? fan.Name : control.Name;
            Kind = (control.Name + " " + Name).IndexOf("pump", StringComparison.OrdinalIgnoreCase) >= 0 ? "pump" : "fan";
            Floor = Kind == "pump" ? 30 : 0;
        }
        public string Id { get; }
        public string Name { get; }
        public string Device { get; }
        public string Kind { get; }
        public double Floor { get; }
        public double? Rpm => _fan?.Value;
        public double? Duty => _control.Value;
        public bool Managed => _control.Control?.ControlMode == ControlMode.Software;
        public double KeepaliveSeconds => 0;
        public string ResetDescription => "управление BIOS / видеокарты";

        public void Set(double percent)
        {
            var c = _control.Control;
            if (c == null) return;
            float v = (float)Math.Max(Floor, Math.Max(c.MinSoftwareValue, Math.Min(c.MaxSoftwareValue, percent)));
            c.SetSoftware(v);
        }

        public void Reset() => _control.Control?.SetDefault();
    }

    sealed class LhmProvider : IProvider
    {
        readonly Computer _pc;
        readonly List<IFanControl> _controls = new List<IFanControl>();
        readonly List<(ISensor s, TempReading r)> _temps = new List<(ISensor, TempReading)>();
        readonly List<(ISensor s, RpmReading r)> _rpms = new List<(ISensor, RpmReading)>();

        public string Name => "LibreHardwareMonitor";
        public IReadOnlyList<IFanControl> Controls => _controls;
        public IReadOnlyList<TempReading> Temps => _temps.Select(t => t.r).ToList();
        public IReadOnlyList<RpmReading> Rpms => _rpms.Select(t => t.r).ToList();

        public LhmProvider()
        {
            _pc = new Computer
            {
                IsMotherboardEnabled = true,
                IsCpuEnabled = true,
                IsGpuEnabled = true,
                IsControllerEnabled = true,
                // Storage/memory/network polling is slow and can wake disks; not needed for fans.
                IsStorageEnabled = false,
                IsMemoryEnabled = false,
                IsNetworkEnabled = false,
            };
            _pc.Open();
            foreach (var hw in _pc.Hardware) Visit(hw, hw.Name);
        }

        void Visit(IHardware hw, string deviceName)
        {
            hw.Update();
            var name = hw.HardwareType == HardwareType.SuperIO ? deviceName : hw.Name;
            foreach (var s in hw.Sensors)
            {
                switch (s.SensorType)
                {
                    case SensorType.Temperature:
                        _temps.Add((s, new TempReading { Id = "lhm" + s.Identifier, Name = s.Name, Device = name }));
                        break;
                    case SensorType.Fan:
                        _rpms.Add((s, new RpmReading { Id = "lhm" + s.Identifier, Name = s.Name, Device = name }));
                        break;
                    case SensorType.Control when s.Control != null:
                        var fan = hw.Sensors.FirstOrDefault(f => f.SensorType == SensorType.Fan && f.Index == s.Index);
                        _controls.Add(new LhmControl(s, fan, name));
                        break;
                }
            }
            foreach (var sub in hw.SubHardware) Visit(sub, deviceName);
        }

        public void Update()
        {
            foreach (var hw in _pc.Hardware) UpdateTree(hw);
            foreach (var (s, r) in _temps) r.Value = s.Value;
            foreach (var (s, r) in _rpms) r.Rpm = s.Value;
        }

        static void UpdateTree(IHardware hw)
        {
            hw.Update();
            foreach (var sub in hw.SubHardware) UpdateTree(sub);
        }

        public void Dispose()
        {
            foreach (var c in _controls.Where(c => c.Managed).ToList())
            {
                try { c.Reset(); } catch (Exception e) { Log.Write($"LHM reset {c.Name}: {e.Message}"); }
            }
            _pc.Close();
        }
    }
}
