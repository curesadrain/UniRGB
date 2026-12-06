// Pure, hardware-free logic: configuration model, curve evaluation and the
// byte-level protocol encoders. Linked into the test project as well.
using System;
using System.Collections.Generic;
using System.Linq;

namespace UniRGB.Fans.Core
{
    public sealed class CurvePoint
    {
        public double T { get; set; }
        public double P { get; set; }
        public CurvePoint() { }
        public CurvePoint(double t, double p) { T = t; P = p; }
    }

    /// <summary>A temperature → duty curve. The input is the max of its sensors.</summary>
    public sealed class FanCurve
    {
        public string Id { get; set; } = "";
        public string Name { get; set; } = "";
        public List<string> Sensors { get; set; } = new List<string>();
        public List<CurvePoint> Points { get; set; } = new List<CurvePoint>();
        /// <summary>Degrees the temperature must fall before the duty is lowered.</summary>
        public double Hysteresis { get; set; } = 2;
    }

    public static class Modes
    {
        /// <summary>Hand the channel back to BIOS / firmware / motherboard sync.</summary>
        public const string Default = "default";
        public const string Fixed = "fixed";
        public const string Curve = "curve";
    }

    public sealed class Assignment
    {
        public string Mode { get; set; } = Modes.Default;
        public double Percent { get; set; } = 50;
        public string Curve { get; set; } = "";
        /// <summary>User floor (on top of the device's own safety floor).</summary>
        public double MinPercent { get; set; } = 0;
    }

    public sealed class FansConfig
    {
        public int Version { get; set; } = 1;
        public List<FanCurve> Curves { get; set; } = new List<FanCurve>();
        public Dictionary<string, Assignment> Assignments { get; set; } = new Dictionary<string, Assignment>();
        /// <summary>Optional friendly names keyed by control id.</summary>
        public Dictionary<string, string> Names { get; set; } = new Dictionary<string, string>();
        /// <summary>
        /// Fans per group on Lian Li UNI hubs, keyed by hub id. The hub only
        /// reports RPM (and lights) the fans it was told about; L-Connect writes
        /// this on every start, so without it the hub reads 0 rpm everywhere.
        /// </summary>
        public Dictionary<string, int[]> HubFans { get; set; } = new Dictionary<string, int[]>();
    }

    public static class CurveMath
    {
        /// <summary>Linear interpolation, clamped to the first/last point.</summary>
        public static double Evaluate(IList<CurvePoint> points, double t)
        {
            if (points == null || points.Count == 0) return 100;
            var pts = points.OrderBy(p => p.T).ToList();
            if (t <= pts[0].T) return Clamp(pts[0].P);
            if (t >= pts[pts.Count - 1].T) return Clamp(pts[pts.Count - 1].P);
            for (int i = 1; i < pts.Count; i++)
            {
                var a = pts[i - 1];
                var b = pts[i];
                if (t <= b.T)
                {
                    double span = b.T - a.T;
                    double k = span <= 0 ? 1 : (t - a.T) / span;
                    return Clamp(a.P + (b.P - a.P) * k);
                }
            }
            return Clamp(pts[pts.Count - 1].P);
        }

        public static double Clamp(double p) => p < 0 ? 0 : p > 100 ? 100 : p;

        /// <summary>
        /// Hysteresis: rising temperatures apply immediately; a lower duty is
        /// only accepted once the temperature dropped <paramref name="hysteresis"/>
        /// degrees below the one that produced the current duty.
        /// </summary>
        public static (double duty, double anchorTemp) WithHysteresis(
            IList<CurvePoint> points, double temp, double hysteresis, double? lastDuty, double lastAnchor)
        {
            double target = Evaluate(points, temp);
            if (lastDuty == null || target >= lastDuty.Value) return (target, temp);
            if (temp <= lastAnchor - Math.Max(0, hysteresis)) return (target, temp);
            return (lastDuty.Value, lastAnchor);
        }

        /// <summary>Built-in presets for a CPU-style source (°C → %).</summary>
        public static List<CurvePoint> Preset(string name)
        {
            switch (name)
            {
                case "silent":
                    return new List<CurvePoint> { new CurvePoint(30, 20), new CurvePoint(50, 30), new CurvePoint(65, 45), new CurvePoint(75, 70), new CurvePoint(85, 100) };
                case "performance":
                    return new List<CurvePoint> { new CurvePoint(30, 45), new CurvePoint(50, 60), new CurvePoint(65, 80), new CurvePoint(75, 100) };
                case "full":
                    return new List<CurvePoint> { new CurvePoint(0, 100), new CurvePoint(100, 100) };
                default: // balanced
                    return new List<CurvePoint> { new CurvePoint(30, 30), new CurvePoint(50, 40), new CurvePoint(65, 60), new CurvePoint(75, 85), new CurvePoint(82, 100) };
            }
        }
    }

    /// <summary>Decides the duty for one control in one tick.</summary>
    public static class Policy
    {
        /// <summary>Seconds a curve may go without a readable sensor before failing safe.</summary>
        public const double SensorGraceSeconds = 5;

        /// <returns>null = hand back to default; otherwise the duty (0..100).</returns>
        public static double? Target(Assignment a, double deviceFloor, Func<string, double?> curveDuty, bool sensorLost)
        {
            if (a == null || a.Mode == Modes.Default) return null;
            double duty;
            if (a.Mode == Modes.Fixed) duty = a.Percent;
            else if (a.Mode == Modes.Curve)
            {
                if (sensorLost) return 100; // fail safe
                var d = curveDuty(a.Curve);
                if (d == null) return 100;
                duty = d.Value;
            }
            else return null;
            duty = Math.Max(duty, Math.Max(deviceFloor, a.MinPercent));
            return CurveMath.Clamp(Math.Round(duty));
        }
    }

    // -----------------------------------------------------------------------
    // Protocol encoders (facts from public protocol documentation; see
    // THIRD_PARTY_NOTICES.md). All arrays start with the HID report id.
    // -----------------------------------------------------------------------

    public enum UniFamily { SL, AL, SLI, SLV2, ALV2 }

    public static class LianLiUniProtocol
    {
        public const byte ReportId = 0xE0;

        public static UniFamily? FamilyFor(int pid)
        {
            switch (pid)
            {
                case 0x7750: case 0xA100: case 0xA106: return UniFamily.SL;
                case 0xA101: return UniFamily.AL;
                case 0xA102: return UniFamily.SLI;
                case 0xA103: case 0xA105: return UniFamily.SLV2;
                case 0xA104: return UniFamily.ALV2;
                default: return null;
            }
        }

        static byte Register(UniFamily f) => f == UniFamily.SL ? (byte)49 : f == UniFamily.AL ? (byte)66 : (byte)98;

        /// <summary>v1 families send the percent raw; v2/SLI floor at 10 and send 1 for "off".</summary>
        public static byte DutyByte(UniFamily f, double percent)
        {
            int d = (int)Math.Round(CurveMath.Clamp(percent));
            if (f == UniFamily.SL || f == UniFamily.AL) return (byte)d;
            return d == 0 ? (byte)1 : (byte)Math.Max(10, d);
        }

        public static byte[] SetSpeed(UniFamily f, int ch, double percent) =>
            new byte[] { ReportId, (byte)(32 + ch), 0, DutyByte(f, percent) };

        /// <summary>Take the channel off motherboard PWM sync (host control).</summary>
        public static byte[] Manual(UniFamily f, int ch) =>
            new byte[] { ReportId, 16, Register(f), (byte)(0x10 << ch), 0, 0 };

        /// <summary>Give the channel back to the motherboard PWM header.</summary>
        public static byte[] MotherboardSync(UniFamily f, int ch) =>
            new byte[] { ReportId, 16, Register(f), (byte)((0x10 << ch) | (1 << ch)), 0, 0 };

        public static byte[] RpmPrimer() => new byte[] { ReportId, 80, 0 };

        /// <summary>Families whose fan-quantity register is documented (L-Connect's setFanQuantity).</summary>
        public static bool HasQuantity(UniFamily f) => f == UniFamily.SLI || f == UniFamily.SLV2 || f == UniFamily.ALV2;

        /// <summary>{E0, 16, 96, group+1, n}: number of fans (0..4) chained on a group.</summary>
        public static byte[] FanQuantity(int group, int fans) =>
            new byte[] { ReportId, 16, 96, (byte)(group + 1), (byte)Math.Max(0, Math.Min(4, fans)), 0, 0 };

        public static int RpmOffset(UniFamily f) => f == UniFamily.SLV2 || f == UniFamily.ALV2 ? 2 : 1;

        /// <returns>RPM or null when implausible (stale buffers decode to ~50000).</returns>
        public static int? DecodeRpm(UniFamily f, byte[] report, int ch)
        {
            int i = RpmOffset(f) + ch * 2;
            if (report == null || report.Length < i + 2) return null;
            int rpm = (report[i] << 8) | report[i + 1];
            return rpm >= 0 && rpm <= 6000 ? rpm : (int?)null;
        }
    }

    public static class Galahad2Protocol
    {
        public const byte ReportId = 0x01;
        public const byte CmdHandshake = 0x81;
        public const byte CmdSetPump = 0x8A;
        public const byte CmdSetFan = 0x8B;
        public const int UsagePage = 0xFF1B;
        /// <summary>~2600 rpm on the Regular; never run the pump lower.</summary>
        public const double PumpFloor = 50;

        public static bool IsTrinity(int vid, int pid) => vid == 0x0416 && (pid == 0x7371 || pid == 0x7373);

        public static byte[] Frame(byte cmd, params byte[] payload)
        {
            var b = new byte[64];
            b[0] = ReportId;
            b[1] = cmd;
            b[5] = (byte)payload.Length;
            Array.Copy(payload, 0, b, 6, Math.Min(payload.Length, 58));
            return b;
        }

        public static byte[] Handshake() => Frame(CmdHandshake);
        public static byte[] SetFan(double percent) => Frame(CmdSetFan, 0, (byte)Math.Round(CurveMath.Clamp(percent)));
        public static byte[] SetPump(double percent) => Frame(CmdSetPump, 0, (byte)Math.Round(Math.Max(PumpFloor, CurveMath.Clamp(percent))));

        /// <returns>(fanRpm, pumpRpm) or null if this is not a handshake reply.</returns>
        public static (int fan, int pump)? DecodeHandshake(byte[] r)
        {
            if (r == null || r.Length < 10 || r[0] != ReportId || r[1] != CmdHandshake) return null;
            int fan = (r[6] << 8) | r[7];
            int pump = (r[8] << 8) | r[9];
            if (fan > 6000 || pump > 6000) return null;
            return (fan, pump);
        }
    }

    public static class CommanderProProtocol
    {
        public const int Vid = 0x1B1C;
        public static readonly int[] Pids = { 0x0C10, 0x1D00 }; // Commander Pro, Obsidian 1000D
        public const byte GetFanModes = 0x20, GetFanRpm = 0x21, SetFanDuty = 0x23, GetTemp = 0x11, GetTempConfig = 0x10;
        public const int FanCount = 6;

        /// <summary>Report id 0 + 64 data bytes.</summary>
        public static byte[] Command(byte cmd, params byte[] data)
        {
            var b = new byte[65];
            b[1] = cmd;
            Array.Copy(data, 0, b, 2, Math.Min(data.Length, 63));
            return b;
        }

        public static byte[] SetDuty(int fan, double percent) =>
            Command(SetFanDuty, (byte)fan, (byte)Math.Round(CurveMath.Clamp(percent)));

        /// <summary>Responses are read with the report id stripped: value at [1..2] big-endian.</summary>
        public static int U16(byte[] r) => r != null && r.Length >= 3 ? (r[1] << 8) | r[2] : 0;

        /// <summary>Mode per fan: 0 = disconnected, 1 = DC, 2 = PWM.</summary>
        public static bool Connected(byte[] modes, int fan) => modes != null && modes.Length > fan + 1 && modes[fan + 1] != 0;
    }

    public static class NzxtSmart2Protocol
    {
        public const int Vid = 0x1E71;
        public static readonly int[] Pids = { 0x2006, 0x200D, 0x200F, 0x2009, 0x200E, 0x2010, 0x2011, 0x2019, 0x201F, 0x2020 };
        public const int FanCount = 3;

        static byte[] Pad(params byte[] head)
        {
            var b = new byte[64];
            Array.Copy(head, b, head.Length);
            return b;
        }

        /// <summary>Ask the controller to stream fan status every ~0.5 s.</summary>
        public static byte[][] InitReporting()
        {
            byte interval = 1; // 1 + round((0.5 - 0.5) / 0.25)
            return new[] { Pad(0x60, 0x02, 0x01, 0xE8, interval, 0x01, 0xE8, interval), Pad(0x60, 0x03) };
        }

        public static byte[] SetDuty(int ch, double percent)
        {
            var b = Pad(0x62, 0x01, (byte)(1 << ch), 0, 0, 0);
            b[3 + ch] = (byte)Math.Round(CurveMath.Clamp(percent));
            return b;
        }

        /// <returns>RPM per channel when <paramref name="r"/> is a 0x67 0x02 status message.</returns>
        public static int[] DecodeStatus(byte[] r)
        {
            if (r == null || r.Length < 30 || r[0] != 0x67 || r[1] != 0x02) return null;
            var rpm = new int[FanCount];
            for (int i = 0; i < FanCount; i++) rpm[i] = (r[24 + i * 2 + 1] << 8) | r[24 + i * 2];
            return rpm;
        }

        public static bool Connected(byte[] r, int ch) => r != null && r.Length > 16 + ch && r[16 + ch] != 0;
    }
}
