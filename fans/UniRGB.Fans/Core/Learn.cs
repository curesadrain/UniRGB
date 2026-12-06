// Learning mode: turns a USB capture of the vendor's own app into a small
// declarative driver (packet templates with color fields and checksums).
// Pure logic only — no hardware access — so it is unit-tested.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace UniRGB.Fans.Core
{
    // -----------------------------------------------------------------------
    // Capture model
    // -----------------------------------------------------------------------

    /// <summary>One host→device transfer (device→host data is never kept).</summary>
    public sealed class UsbPacket
    {
        /// <summary>Milliseconds since capture start.</summary>
        public double T { get; set; }
        /// <summary>"control", "interrupt" or "bulk".</summary>
        public string Kind { get; set; }
        public int Endpoint { get; set; }
        /// <summary>USB interface number, -1 if unknown.</summary>
        public int Interface { get; set; } = -1;
        public int RequestType { get; set; }
        public int Request { get; set; }
        public int Value { get; set; }
        public int Index { get; set; }
        public string Hex { get; set; }

        public byte[] Data() => Bytes.FromHex(Hex);

        public string Signature =>
            $"{Kind}:{Endpoint}:{RequestType}:{Request}:{Value}:{Index}:{Hex.Length / 2}";
    }

    /// <summary>The user was asked to show <see cref="Color"/> from <see cref="T"/> on (null = no color step).</summary>
    public sealed class CaptureMark
    {
        public double T { get; set; }
        public string Label { get; set; }
        public int[] Color { get; set; }
    }

    public sealed class CaptureSession
    {
        public int Version { get; set; } = 1;
        public string Device { get; set; }
        public int Vid { get; set; }
        public int Pid { get; set; }
        public string Started { get; set; }
        public List<UsbPacket> Packets { get; set; } = new List<UsbPacket>();
        public List<CaptureMark> Marks { get; set; } = new List<CaptureMark>();
    }

    public static class Bytes
    {
        public static string ToHex(byte[] b, int offset = 0, int count = -1)
        {
            if (count < 0) count = b.Length - offset;
            var sb = new StringBuilder(count * 2);
            for (int i = 0; i < count; i++) sb.Append(b[offset + i].ToString("x2"));
            return sb.ToString();
        }

        public static byte[] FromHex(string hex)
        {
            if (string.IsNullOrEmpty(hex)) return new byte[0];
            var b = new byte[hex.Length / 2];
            for (int i = 0; i < b.Length; i++) b[i] = Convert.ToByte(hex.Substring(i * 2, 2), 16);
            return b;
        }
    }

    // -----------------------------------------------------------------------
    // USBPcap stream (pcap, DLT_USBPCAP = 249)
    // -----------------------------------------------------------------------

    /// <summary>
    /// Incremental parser of the pcap stream produced by the USBPcap driver.
    /// Keeps only host→device data: interrupt/bulk OUT and the SETUP stage of
    /// host→device control transfers. Keyboard/mouse input (IN) is dropped on
    /// purpose so a capture can never contain keystrokes.
    /// </summary>
    public sealed class UsbPcapParser
    {
        readonly List<byte> _buf = new List<byte>();
        bool _header;
        double? _t0;
        readonly int _device;
        readonly Func<int, int> _interfaceOfEndpoint;

        /// <param name="device">USB address to keep (0 = all).</param>
        /// <param name="interfaceOfEndpoint">OUT endpoint → interface number, or -1.</param>
        public UsbPcapParser(int device, Func<int, int> interfaceOfEndpoint = null)
        {
            _device = device;
            _interfaceOfEndpoint = interfaceOfEndpoint ?? (_ => -1);
        }

        public List<UsbPacket> Feed(byte[] chunk, int count)
        {
            for (int i = 0; i < count; i++) _buf.Add(chunk[i]);
            var outp = new List<UsbPacket>();
            int pos = 0;
            if (!_header)
            {
                if (_buf.Count < 24) return outp;
                uint magic = U32(0);
                if (magic != 0xA1B2C3D4) throw new FormatException("not a pcap stream");
                if (U32(20) != 249) throw new FormatException("not a USBPcap stream");
                _header = true;
                pos = 24;
            }
            while (_buf.Count - pos >= 16)
            {
                uint sec = U32(pos), usec = U32(pos + 4), incl = U32(pos + 8);
                if (incl > 16 * 1024 * 1024) throw new FormatException("bad pcap record");
                if (_buf.Count - pos - 16 < incl) break;
                int rec = pos + 16;
                double t = sec * 1000.0 + usec / 1000.0;
                if (_t0 == null) _t0 = t;
                var p = ParseRecord(rec, (int)incl, t - _t0.Value);
                if (p != null) outp.Add(p);
                pos = rec + (int)incl;
            }
            _buf.RemoveRange(0, pos);
            return outp;
        }

        UsbPacket ParseRecord(int at, int len, double t)
        {
            if (len < 27) return null;
            int headerLen = U16(at);
            byte info = _buf[at + 16];
            int device = U16(at + 19);
            int endpoint = _buf[at + 21];
            int transfer = _buf[at + 22];
            int dataLen = (int)U32(at + 23);
            if (headerLen < 27 || headerLen > len) return null;
            if (_device != 0 && device != _device) return null;
            if ((info & 1) != 0) return null; // completion travelling up: IN data lives here
            int dataAt = at + headerLen;
            int avail = Math.Min(dataLen, len - headerLen);
            if (avail <= 0) return null;

            if (transfer == 1 || transfer == 3)
            {
                if ((endpoint & 0x80) != 0) return null;
                return new UsbPacket
                {
                    T = t,
                    Kind = transfer == 1 ? "interrupt" : "bulk",
                    Endpoint = endpoint,
                    Interface = _interfaceOfEndpoint(endpoint),
                    Hex = HexAt(dataAt, avail),
                };
            }
            if (transfer == 2)
            {
                if (headerLen < 28 || _buf[at + 27] != 0) return null; // SETUP stage only
                if (avail <= 8) return null;
                int bmRequestType = _buf[dataAt];
                if ((bmRequestType & 0x80) != 0) return null; // device→host
                int wIndex = _buf[dataAt + 4] | (_buf[dataAt + 5] << 8);
                return new UsbPacket
                {
                    T = t,
                    Kind = "control",
                    Endpoint = 0,
                    Interface = (bmRequestType & 0x1F) == 1 ? wIndex & 0xFF : -1,
                    RequestType = bmRequestType,
                    Request = _buf[dataAt + 1],
                    Value = _buf[dataAt + 2] | (_buf[dataAt + 3] << 8),
                    Index = wIndex,
                    Hex = HexAt(dataAt + 8, avail - 8),
                };
            }
            return null;
        }

        string HexAt(int at, int n)
        {
            var sb = new StringBuilder(n * 2);
            for (int i = 0; i < n; i++) sb.Append(_buf[at + i].ToString("x2"));
            return sb.ToString();
        }

        int U16(int i) => _buf[i] | (_buf[i + 1] << 8);
        uint U32(int i) => (uint)(_buf[i] | (_buf[i + 1] << 8) | (_buf[i + 2] << 16) | (_buf[i + 3] << 24));
    }

    // -----------------------------------------------------------------------
    // Learned driver model + renderer
    // -----------------------------------------------------------------------

    public sealed class LedField
    {
        public int Offset { get; set; }
        public int Led { get; set; }
        /// <summary>0 = R, 1 = G, 2 = B.</summary>
        public int Channel { get; set; }
        /// <summary>Wire value = round(color × Scale) (e.g. 100/255 for 0..100 devices).</summary>
        public double Scale { get; set; } = 1;
    }

    public sealed class ChecksumSpec
    {
        /// <summary>sum8, neg8, xor8, crc8-07, crc8-07-ff, crc8-31, crc16-ccitt, crc16-xmodem, crc16-modbus.</summary>
        public string Type { get; set; }
        public int Offset { get; set; }
        public int From { get; set; }
        /// <summary>Exclusive end of the covered range.</summary>
        public int To { get; set; }
        public bool BigEndian { get; set; }
        public int Width => Type.StartsWith("crc16") ? 2 : 1;
    }

    public sealed class LearnedPacket
    {
        /// <summary>"feature", "output" (HID SET_REPORT) or "interrupt" (HID interrupt OUT).</summary>
        public string Kind { get; set; }
        /// <summary>Report id from SET_REPORT's wValue; -1 when unknown (interrupt OUT).</summary>
        public int ReportId { get; set; } = -1;
        /// <summary>Bytes as they appeared on the wire.</summary>
        public string Template { get; set; }
        public List<LedField> Fields { get; set; } = new List<LedField>();
        public List<ChecksumSpec> Checksums { get; set; } = new List<ChecksumSpec>();
        /// <summary>Delay after sending, as the vendor app paced it.</summary>
        public int DelayMs { get; set; }
    }

    public sealed class LearnedDriver
    {
        public int Version { get; set; } = 1;
        public string Id { get; set; }
        public string Name { get; set; }
        /// <summary>UniRGB device kind ("keyboard", "mouse", "ledstrip", ...).</summary>
        public string DeviceKind { get; set; } = "unknown";
        public int Vid { get; set; }
        public int Pid { get; set; }
        public int Interface { get; set; } = -1;
        public int Leds { get; set; }
        public List<LearnedPacket> Packets { get; set; } = new List<LearnedPacket>();
        public List<string> Notes { get; set; } = new List<string>();
        public string Created { get; set; }
        /// <summary>The user confirmed the test colors on the device.</summary>
        public bool Verified { get; set; }
    }

    public static class DriverRender
    {
        /// <summary>Wire bytes of every packet for one frame (<paramref name="rgb"/> = 3 bytes per LED).</summary>
        public static List<byte[]> Render(LearnedDriver d, byte[] rgb)
        {
            var list = new List<byte[]>(d.Packets.Count);
            foreach (var p in d.Packets)
            {
                var b = Bytes.FromHex(p.Template);
                foreach (var f in p.Fields)
                {
                    int i = f.Led * 3 + f.Channel;
                    int c = rgb != null && i < rgb.Length ? rgb[i] : 0;
                    if (f.Offset < b.Length) b[f.Offset] = (byte)Math.Max(0, Math.Min(255, Math.Round(c * f.Scale)));
                }
                foreach (var cs in p.Checksums.OrderBy(c => c.Offset)) Checksums.Apply(cs, b);
                list.Add(b);
            }
            return list;
        }

        public static byte[] Uniform(int leds, int[] color)
        {
            var b = new byte[leds * 3];
            for (int i = 0; i < leds; i++)
            {
                b[i * 3] = (byte)color[0];
                b[i * 3 + 1] = (byte)color[1];
                b[i * 3 + 2] = (byte)color[2];
            }
            return b;
        }
    }

    public static class Checksums
    {
        public static readonly string[] Types8 = { "sum8", "neg8", "xor8", "crc8-07", "crc8-07-ff", "crc8-31" };
        public static readonly string[] Types16 = { "crc16-ccitt", "crc16-xmodem", "crc16-modbus" };

        public static int Compute(string type, byte[] b, int from, int to, int skip = -1, int skipLen = 0)
        {
            IEnumerable<byte> data = Enumerable.Range(from, Math.Max(0, to - from))
                .Where(i => i < b.Length && (i < skip || i >= skip + skipLen))
                .Select(i => b[i]);
            switch (type)
            {
                case "sum8": return data.Aggregate(0, (a, x) => (a + x) & 0xFF);
                case "neg8": return (0x100 - data.Aggregate(0, (a, x) => (a + x) & 0xFF)) & 0xFF;
                case "xor8": return data.Aggregate(0, (a, x) => a ^ x);
                case "crc8-07": return Crc8(data, 0x07, 0x00);
                case "crc8-07-ff": return Crc8(data, 0x07, 0xFF);
                case "crc8-31": return Crc8Reflected(data, 0x8C, 0x00);
                case "crc16-ccitt": return Crc16(data, 0x1021, 0xFFFF);
                case "crc16-xmodem": return Crc16(data, 0x1021, 0x0000);
                case "crc16-modbus": return Crc16Reflected(data, 0xA001, 0xFFFF);
                default: throw new ArgumentException("checksum " + type);
            }
        }

        public static void Apply(ChecksumSpec cs, byte[] b)
        {
            int v = Compute(cs.Type, b, cs.From, cs.To, cs.Offset, cs.Width);
            if (cs.Width == 1) b[cs.Offset] = (byte)v;
            else if (cs.BigEndian) { b[cs.Offset] = (byte)(v >> 8); b[cs.Offset + 1] = (byte)v; }
            else { b[cs.Offset] = (byte)v; b[cs.Offset + 1] = (byte)(v >> 8); }
        }

        static int Crc8(IEnumerable<byte> data, int poly, int init)
        {
            int crc = init;
            foreach (var x in data)
            {
                crc ^= x;
                for (int k = 0; k < 8; k++) crc = (crc & 0x80) != 0 ? ((crc << 1) ^ poly) & 0xFF : (crc << 1) & 0xFF;
            }
            return crc;
        }

        static int Crc8Reflected(IEnumerable<byte> data, int poly, int init)
        {
            int crc = init;
            foreach (var x in data)
            {
                crc ^= x;
                for (int k = 0; k < 8; k++) crc = (crc & 1) != 0 ? (crc >> 1) ^ poly : crc >> 1;
            }
            return crc;
        }

        static int Crc16(IEnumerable<byte> data, int poly, int init)
        {
            int crc = init;
            foreach (var x in data)
            {
                crc ^= x << 8;
                for (int k = 0; k < 8; k++) crc = (crc & 0x8000) != 0 ? ((crc << 1) ^ poly) & 0xFFFF : (crc << 1) & 0xFFFF;
            }
            return crc;
        }

        static int Crc16Reflected(IEnumerable<byte> data, int poly, int init)
        {
            int crc = init;
            foreach (var x in data)
            {
                crc ^= x;
                for (int k = 0; k < 8; k++) crc = (crc & 1) != 0 ? (crc >> 1) ^ poly : crc >> 1;
            }
            return crc;
        }
    }

    // -----------------------------------------------------------------------
    // Learner
    // -----------------------------------------------------------------------

    public sealed class LearnResult
    {
        public bool Ok { get; set; }
        public LearnedDriver Driver { get; set; }
        /// <summary>Human-readable steps and problems (Russian, shown in the UI).</summary>
        public List<string> Log { get; set; } = new List<string>();
    }

    public static class Learner
    {
        /// <summary>Packets closer than this belong to one burst (one "apply" of the vendor app).</summary>
        public const double BurstGapMs = 60;

        sealed class Window
        {
            public int[] Color;
            public string Label;
            public List<List<UsbPacket>> Bursts;
            public List<UsbPacket> Frame;
        }

        static bool IsPure(int[] c) => c.All(v => v == 0 || v == 255);

        public static LearnResult Learn(CaptureSession s)
        {
            var r = new LearnResult();
            var marks = s.Marks.OrderBy(m => m.T).ToList();
            var packets = s.Packets.OrderBy(p => p.T).ToList();
            r.Log.Add($"Перехвачено пакетов от компьютера к устройству: {packets.Count}");

            // 1. Windows between consecutive marks, each holding one target color.
            var windows = new List<Window>();
            for (int i = 0; i < marks.Count; i++)
            {
                if (marks[i].Color == null || marks[i].Color.Length != 3) continue;
                double from = marks[i].T, to = i + 1 < marks.Count ? marks[i + 1].T : double.MaxValue;
                var inWin = packets.Where(p => p.T >= from && p.T < to).ToList();
                windows.Add(new Window { Color = marks[i].Color, Label = marks[i].Label, Bursts = Bursts(inWin) });
            }
            if (windows.Count < 3)
            {
                r.Log.Add("Нужно минимум три шага с цветами.");
                return r;
            }
            foreach (var w in windows)
                r.Log.Add($"Шаг «{w.Label}»: {w.Bursts.Sum(b => b.Count)} пакетов, {w.Bursts.Count} посылок");
            var empty = windows.Where(w => w.Bursts.Count == 0).Select(w => w.Label).ToList();
            if (empty.Count > 0)
                r.Log.Add("Нет трафика на шагах: " + string.Join(", ", empty) + ". Программа производителя могла не отправить цвет (нажмите «Применить» в ней).");

            // 2. The frame layout = the most common packet-signature sequence among
            //    the last bursts; per window take the last burst with that layout.
            string Seq(List<UsbPacket> b) => string.Join("|", b.Select(p => p.Signature));
            var best = windows.Where(w => w.Bursts.Count > 0)
                .GroupBy(w => Seq(w.Bursts.Last()))
                .OrderByDescending(g => g.Count())
                .FirstOrDefault();
            if (best == null)
            {
                r.Log.Add("Устройству ничего не отправлялось. Проверьте, что выбрано правильное устройство.");
                return r;
            }
            string layout = best.Key;
            foreach (var w in windows)
                w.Frame = w.Bursts.AsEnumerable().Reverse().FirstOrDefault(b => Seq(b) == layout);
            var used = windows.Where(w => w.Frame != null).ToList();
            var skipped = windows.Where(w => w.Frame == null).Select(w => w.Label).ToList();
            if (skipped.Count > 0) r.Log.Add("Пропущены шаги с другой структурой пакетов: " + string.Join(", ", skipped));
            var frame0 = used[0].Frame;
            r.Log.Add($"Посылка цвета: {frame0.Count} пакет(ов), длины {string.Join(", ", frame0.Select(p => p.Hex.Length / 2))} байт");

            var pure = used.Where(w => IsPure(w.Color)).ToList();
            if (pure.Select(w => string.Join(",", w.Color)).Distinct().Count() < 3 ||
                !Enumerable.Range(0, 3).All(c => pure.Any(w => w.Color[c] == 255) && pure.Any(w => w.Color[c] == 0)))
            {
                r.Log.Add("Не хватает чистых цветов (красный, зелёный, синий и чёрный/белый) с одинаковой структурой пакетов.");
                return r;
            }

            // 3. Transport and interface.
            var driver = new LearnedDriver
            {
                Id = $"{s.Vid:x4}-{s.Pid:x4}",
                Name = s.Device,
                Vid = s.Vid,
                Pid = s.Pid,
                Created = DateTime.UtcNow.ToString("o"),
            };
            var ifaces = frame0.Select(p => p.Interface).Where(i => i >= 0).Distinct().ToList();
            if (ifaces.Count > 1)
            {
                r.Log.Add("Цвет отправляется на несколько интерфейсов сразу — такой протокол пока не поддерживается.");
                return r;
            }
            driver.Interface = ifaces.Count == 1 ? ifaces[0] : -1;

            // 4. Classify every byte of every packet.
            int rCount = 0, gCount = 0, bCount = 0;
            var perPacketFields = new List<List<(int off, int ch, double k)>>();
            for (int j = 0; j < frame0.Count; j++)
            {
                var sample = frame0[j];
                var lp = new LearnedPacket { Template = sample.Hex };
                if (sample.Kind == "control")
                {
                    if ((sample.RequestType & 0x7F) != 0x21 || sample.Request != 0x09)
                    {
                        r.Log.Add($"Пакет {j + 1}: нестандартный запрос (bmRequestType 0x{sample.RequestType:x2}, bRequest 0x{sample.Request:x2}). Нужен ручной драйвер; дамп сохранён.");
                        return r;
                    }
                    int type = sample.Value >> 8;
                    lp.Kind = type == 3 ? "feature" : type == 2 ? "output" : null;
                    if (lp.Kind == null)
                    {
                        r.Log.Add($"Пакет {j + 1}: SET_REPORT с типом отчёта {type} не поддерживается.");
                        return r;
                    }
                    lp.ReportId = sample.Value & 0xFF;
                }
                else if (sample.Kind == "interrupt")
                {
                    lp.Kind = "interrupt";
                }
                else
                {
                    r.Log.Add($"Пакет {j + 1}: bulk-передача — нужен WinUSB, не HID. Нужен ручной драйвер; дамп сохранён.");
                    return r;
                }

                var data = used.Select(w => w.Frame[j].Data()).ToList();
                int len = data[0].Length;
                var fields = new List<(int off, int ch, double k)>();
                var unexplained = new List<int>();
                for (int o = 0; o < len; o++)
                {
                    var vals = data.Select(d => (int)d[o]).ToList();
                    if (vals.Distinct().Count() == 1) continue; // constant
                    var fit = FitChannel(o, used, data, pure);
                    if (fit != null) fields.Add((o, fit.Value.ch, fit.Value.k));
                    else unexplained.Add(o);
                }

                // 5. Checksums for what is left (verified against every step).
                foreach (var o in unexplained.ToList())
                {
                    if (!unexplained.Contains(o)) continue;
                    var cs = FindChecksum(o, unexplained.Contains(o + 1), data, len);
                    if (cs == null) continue;
                    lp.Checksums.Add(cs);
                    unexplained.Remove(o);
                    if (cs.Width == 2) unexplained.Remove(o + 1);
                }
                if (unexplained.Count > 0)
                {
                    r.Log.Add($"Пакет {j + 1}: не удалось объяснить байты {string.Join(", ", unexplained.Take(8))} " +
                              "(счётчик, шифрование или цвет зависит от яркости/эффекта). Дамп сохранён для ручного разбора.");
                    return r;
                }
                foreach (var f in fields)
                {
                    if (f.ch == 0) rCount++;
                    else if (f.ch == 1) gCount++;
                    else bCount++;
                }
                perPacketFields.Add(fields);
                driver.Packets.Add(lp);
                if (j + 1 < frame0.Count)
                    lp.DelayMs = (int)Math.Max(0, Math.Min(50, frame0[j + 1].T - frame0[j].T));
            }

            if (rCount == 0 || rCount != gCount || rCount != bCount)
            {
                r.Log.Add($"Найдено каналов: R {rCount}, G {gCount}, B {bCount} — их число должно совпадать и быть больше нуля.");
                return r;
            }

            // 6. LED index = rank of the field within its channel, in frame order.
            var counters = new int[3];
            for (int j = 0; j < driver.Packets.Count; j++)
                foreach (var f in perPacketFields[j].OrderBy(x => x.off))
                    driver.Packets[j].Fields.Add(new LedField { Offset = f.off, Channel = f.ch, Scale = f.k, Led = counters[f.ch]++ });
            driver.Leds = rCount;
            r.Log.Add($"Найдено светодиодов: {rCount}" +
                      (driver.Packets.Sum(p => p.Checksums.Count) > 0
                          ? $", контрольные суммы: {string.Join(", ", driver.Packets.SelectMany(p => p.Checksums).Select(c => c.Type).Distinct())}"
                          : ""));

            // 7. Re-render every step and compare with what the vendor app sent.
            foreach (var w in used)
            {
                var rendered = DriverRender.Render(driver, DriverRender.Uniform(driver.Leds, w.Color));
                bool same = rendered.Select(x => Bytes.ToHex(x)).SequenceEqual(w.Frame.Select(p => p.Hex));
                if (!same)
                {
                    if (IsPure(w.Color))
                    {
                        r.Log.Add($"Проверка на шаге «{w.Label}» не сошлась — драйвер не сохранён.");
                        return r;
                    }
                    driver.Notes.Add($"Промежуточный цвет «{w.Label}» передаётся нелинейно (гамма/яркость): оттенки могут немного отличаться.");
                }
            }
            if (driver.Leds > 1 && driver.Packets.Sum(p => p.Fields.Count) / 3 == driver.Leds)
                driver.Notes.Add("Порядок светодиодов взят из протокола; привязка к клавишам/зонам настраивается позже.");
            r.Log.AddRange(driver.Notes);
            r.Log.Add("Драйвер построен. Проверьте его на устройстве.");
            r.Ok = true;
            r.Driver = driver;
            return r;
        }

        static List<List<UsbPacket>> Bursts(List<UsbPacket> packets)
        {
            var list = new List<List<UsbPacket>>();
            List<UsbPacket> cur = null;
            double last = double.MinValue;
            foreach (var p in packets)
            {
                if (cur == null || p.T - last > BurstGapMs)
                {
                    cur = new List<UsbPacket>();
                    list.Add(cur);
                }
                cur.Add(p);
                last = p.T;
            }
            return list;
        }

        /// <summary>
        /// Finds the color channel a varying byte follows: value = round(color × k),
        /// fitted on the pure-color steps (0/255 per channel).
        /// </summary>
        static (int ch, double k)? FitChannel(int o, List<Window> used, List<byte[]> data, List<Window> pure)
        {
            for (int ch = 0; ch < 3; ch++)
            {
                var on = pure.Where(w => w.Color[ch] == 255).ToList();
                var off = pure.Where(w => w.Color[ch] == 0).ToList();
                if (on.Count == 0 || off.Count == 0) continue;
                var vOn = on.Select(w => (int)data[used.IndexOf(w)][o]).Distinct().ToList();
                var vOff = off.Select(w => (int)data[used.IndexOf(w)][o]).Distinct().ToList();
                if (vOn.Count != 1 || vOff.Count != 1 || vOff[0] != 0 || vOn[0] == 0) continue;
                return (ch, vOn[0] / 255.0);
            }
            return null;
        }

        static ChecksumSpec FindChecksum(int o, bool nextAlsoUnexplained, List<byte[]> data, int len)
        {
            var ranges = new List<(int from, int to)>();
            for (int a = 0; a < o && a <= 8; a++) ranges.Add((a, o));
            for (int a = 0; a <= 8 && a < len; a++) ranges.Add((a, len));
            if (o + 1 < len) ranges.Add((o + 1, len));

            if (nextAlsoUnexplained)
            {
                foreach (var t in Checksums.Types16)
                    foreach (var (from, to) in ranges)
                        foreach (var be in new[] { false, true })
                        {
                            var cs = new ChecksumSpec { Type = t, Offset = o, From = from, To = to, BigEndian = be };
                            if (data.All(d => Matches(cs, d))) return cs;
                        }
            }
            foreach (var t in Checksums.Types8)
                foreach (var (from, to) in ranges)
                {
                    var cs = new ChecksumSpec { Type = t, Offset = o, From = from, To = to };
                    if (data.All(d => Matches(cs, d))) return cs;
                }
            return null;
        }

        static bool Matches(ChecksumSpec cs, byte[] d)
        {
            int v = Checksums.Compute(cs.Type, d, cs.From, cs.To, cs.Offset, cs.Width);
            if (cs.Width == 1) return d[cs.Offset] == v;
            if (cs.Offset + 1 >= d.Length) return false;
            int got = cs.BigEndian ? (d[cs.Offset] << 8) | d[cs.Offset + 1] : d[cs.Offset] | (d[cs.Offset + 1] << 8);
            return got == v;
        }
    }
}
