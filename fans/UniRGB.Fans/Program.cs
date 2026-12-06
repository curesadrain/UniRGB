using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.ServiceProcess;
using System.Text;
using System.Text.Json;
using System.Threading;
using UniRGB.Fans.Core;
using UniRGB.Fans.Hw;

namespace UniRGB.Fans
{
    /// <summary>
    /// Line-delimited JSON over 127.0.0.1:6744. One request per line:
    /// <c>{"cmd":"state"}</c>, <c>{"cmd":"setConfig","config":{...}}</c>,
    /// <c>{"cmd":"resetAll"}</c>, <c>{"cmd":"rescan"}</c>.
    /// Every response is <c>{"ok":true,"data":...}</c> or <c>{"ok":false,"error":"..."}</c>.
    /// </summary>
    public sealed class IpcServer : IDisposable
    {
        public const int Port = 6744;
        readonly Engine _engine;
        readonly LearnedDevices _learned;
        readonly TcpListener _listener = new TcpListener(IPAddress.Loopback, Port);
        readonly object _captureGate = new object();
        UsbCapture _capture;
        volatile bool _stop;

        public IpcServer(Engine engine, LearnedDevices learned)
        {
            _engine = engine;
            _learned = learned;
        }

        static string Str(JsonElement e, string name) =>
            e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

        static int[] Color(JsonElement e, string name)
        {
            if (!e.TryGetProperty(name, out var v) || v.ValueKind != JsonValueKind.Array) return null;
            var c = v.EnumerateArray().Select(x => Math.Max(0, Math.Min(255, x.GetInt32()))).ToArray();
            return c.Length == 3 ? c : null;
        }

        object Learning(string cmd, JsonElement root)
        {
            switch (cmd)
            {
                case "usbStatus":
                    lock (_captureGate)
                        return new
                        {
                            driverInstalled = UsbTree.DriverInstalled(),
                            filters = UsbTree.Filters().Count,
                            capturing = _capture != null,
                            packets = _capture?.PacketCount ?? 0,
                            error = _capture?.Error,
                        };
                case "usbDevices":
                    return UsbTree.Devices().Where(d => !d.IsHub).Select(d => new
                    {
                        vid = d.Vid,
                        pid = d.Pid,
                        name = d.Name,
                        manufacturer = d.Manufacturer,
                        hid = d.HidInterfaces.Count > 0,
                        learned = _learnedIds().Contains($"{d.Vid:x4}-{d.Pid:x4}"),
                    }).GroupBy(d => (d.vid, d.pid)).Select(g => g.First()).ToList();
                case "captureStart":
                {
                    int vid = root.GetProperty("vid").GetInt32(), pid = root.GetProperty("pid").GetInt32();
                    lock (_captureGate)
                    {
                        _capture?.Dispose();
                        _capture = null;
                        var dev = UsbTree.Devices().FirstOrDefault(d => d.Vid == vid && d.Pid == pid && !d.IsHub);
                        if (dev == null)
                            throw new InvalidOperationException(UsbTree.Filters().Count == 0
                                ? "USBPcap не активен — перезагрузите ПК после установки"
                                : "Устройство не найдено на USB");
                        _capture = new UsbCapture(dev);
                        return new { started = true, device = _capture.Session.Device };
                    }
                }
                case "captureMark":
                    lock (_captureGate)
                    {
                        if (_capture == null) throw new InvalidOperationException("захват не запущен");
                        _capture.Mark(Str(root, "label") ?? "", Color(root, "color"));
                        return new { packets = _capture.PacketCount, error = _capture.Error };
                    }
                case "captureStop":
                {
                    CaptureSession session;
                    lock (_captureGate)
                    {
                        if (_capture == null) throw new InvalidOperationException("захват не запущен");
                        session = _capture.Stop();
                        _capture = null;
                    }
                    var dir = Path.Combine(Paths.Dir, "captures");
                    Directory.CreateDirectory(dir);
                    var file = Path.Combine(dir, $"{session.Vid:x4}-{session.Pid:x4}-{DateTime.Now:yyyyMMdd-HHmmss}.json");
                    File.WriteAllText(file, JsonSerializer.Serialize(session, Json.Options));
                    var result = Learner.Learn(session);
                    return new { file, packets = session.Packets.Count, result };
                }
                case "captureCancel":
                    lock (_captureGate)
                    {
                        _capture?.Dispose();
                        _capture = null;
                        return new { };
                    }
                case "learnedList":
                    return _learned.List();
                case "learnedTest":
                {
                    var d = JsonSerializer.Deserialize<LearnedDriver>(root.GetProperty("driver").GetRawText(), Json.Options);
                    LearnedDevices.Test(d, Color(root, "color") ?? new[] { 255, 255, 255 });
                    return new { };
                }
                case "learnedSave":
                {
                    var d = JsonSerializer.Deserialize<LearnedDriver>(root.GetProperty("driver").GetRawText(), Json.Options);
                    return new { file = _learned.Save(d) };
                }
                case "learnedDelete":
                    _learned.Delete(Str(root, "id"));
                    return new { };
                case "learnedFrame":
                    _learned.Frame(Str(root, "id"), Bytes.FromHex(Str(root, "rgb")));
                    return null;
                case "learnedBoot":
                    _learned.SetBoot(Color(root, "color"));
                    return new { };
                default:
                    throw new ArgumentException("unknown cmd " + cmd);
            }
        }

        HashSet<string> _learnedIds() => _learned.Ids();

        public void Start()
        {
            _listener.Start();
            new Thread(Accept) { IsBackground = true, Name = "fans-ipc" }.Start();
        }

        void Accept()
        {
            while (!_stop)
            {
                TcpClient client;
                try { client = _listener.AcceptTcpClient(); }
                catch { if (_stop) return; continue; }
                new Thread(() => Serve(client)) { IsBackground = true }.Start();
            }
        }

        void Serve(TcpClient client)
        {
            using (client)
            {
                client.ReceiveTimeout = 30000;
                var stream = client.GetStream();
                var reader = new StreamReader(stream, new UTF8Encoding(false));
                var writer = new StreamWriter(stream, new UTF8Encoding(false)) { AutoFlush = true, NewLine = "\n" };
                try
                {
                    string line;
                    while (!_stop && (line = reader.ReadLine()) != null)
                    {
                        if (line.Length > 1_000_000) break;
                        writer.WriteLine(Handle(line));
                    }
                }
                catch (IOException) { }
                catch (ObjectDisposedException) { }
            }
        }

        string Handle(string line)
        {
            try
            {
                using (var doc = JsonDocument.Parse(line))
                {
                    var cmd = doc.RootElement.GetProperty("cmd").GetString();
                    object data;
                    switch (cmd)
                    {
                        case "state":
                            data = _engine.Snapshot();
                            break;
                        case "setConfig":
                            var cfg = JsonSerializer.Deserialize<FansConfig>(doc.RootElement.GetProperty("config").GetRawText(), Json.Options);
                            _engine.SetConfig(cfg);
                            data = _engine.Snapshot();
                            break;
                        case "resetAll":
                            _engine.ResetAll();
                            data = _engine.Snapshot();
                            break;
                        case "rescan":
                            _engine.Discover();
                            data = _engine.Snapshot();
                            break;
                        default:
                            data = Learning(cmd, doc.RootElement);
                            break;
                    }
                    return JsonSerializer.Serialize(new { ok = true, data }, Json.Options);
                }
            }
            catch (Exception e)
            {
                return JsonSerializer.Serialize(new { ok = false, error = e.Message }, Json.Options);
            }
        }

        public void Dispose()
        {
            _stop = true;
            try { _listener.Stop(); } catch { }
        }
    }

    sealed class FanService : ServiceBase
    {
        Engine _engine;
        IpcServer _ipc;
        LearnedDevices _learned;

        public FanService()
        {
            ServiceName = "UniRGB-Fans";
            CanShutdown = true;
            CanStop = true;
        }

        protected override void OnStart(string[] args)
        {
            Log.Write("service start");
            _engine = new Engine();
            _engine.Start();
            _learned = new LearnedDevices();
            _ipc = new IpcServer(_engine, _learned);
            _ipc.Start();
            // Power-on color for learned devices (OpenRGB's boot profile doesn't know them).
            new Thread(() => { Thread.Sleep(3000); _learned.ApplyBoot(); }) { IsBackground = true }.Start();
        }

        protected override void OnStop() => Shutdown("stop");
        protected override void OnShutdown() => Shutdown("shutdown");

        void Shutdown(string why)
        {
            Log.Write("service " + why + ": restoring defaults");
            _ipc?.Dispose();
            _learned?.ApplyBoot();
            _learned?.Dispose();
            _engine?.Dispose();
        }
    }

    static class Program
    {
        static int Main(string[] args)
        {
            string mode = args.Length > 0 ? args[0] : "--service";
            try
            {
                switch (mode)
                {
                    case "--service":
                        ServiceBase.Run(new FanService());
                        return 0;

                    case "--console":
                    {
                        Log.Console = true;
                        using (var engine = new Engine())
                        {
                            engine.Start();
                            using (var learned = new LearnedDevices())
                            using (var ipc = new IpcServer(engine, learned))
                            {
                                ipc.Start();
                                Console.WriteLine("UniRGB.Fans on 127.0.0.1:" + IpcServer.Port + " - press Enter to stop and restore defaults.");
                                Console.ReadLine();
                            }
                        }
                        return 0;
                    }

                    case "--list":
                    {
                        // Read-only: detects hardware and prints readings; never writes a duty.
                        Log.Console = true;
                        using (var engine = new Engine(readOnly: true))
                        {
                            engine.Discover();
                            engine.Tick();
                            Thread.Sleep(1200);
                            engine.Tick();
                            Console.WriteLine(JsonSerializer.Serialize(engine.Snapshot(),
                                new JsonSerializerOptions(Json.Options) { WriteIndented = true }));
                        }
                        return 0;
                    }

                    case "--usb-list":
                    {
                        // Read-only: USB topology as the learning wizard sees it.
                        Console.WriteLine($"USBPcap driver: {UsbTree.DriverInstalled()}, filters: {UsbTree.Filters().Count}");
                        foreach (var d in UsbTree.Devices())
                            Console.WriteLine($"{d.Vid:x4}:{d.Pid:x4} addr {d.Address,3} hub={d.IsHub} hid=[{string.Join(",", d.HidInterfaces)}] out=[{string.Join(",", d.EndpointInterface.Select(kv => $"{kv.Key:x2}->{kv.Value}"))}] filter={d.Filter ?? "-"} | {d.Manufacturer} | {d.Name}");
                        return 0;
                    }

                    case "--hid-dump":
                    {
                        // Read-only diagnostics for USB fan hubs: raw RPM reports per HID interface.
                        foreach (var info in Hw.HidDevice.Enumerate((v, p) => v == 0x0CF2 || v == 0x0416))
                        {
                            Console.WriteLine($"{info.Vid:x4}:{info.Pid:x4} page={info.UsagePage:x4} in={info.InputLen} out={info.OutputLen} feat={info.FeatureLen} {info.Path}");
                            if (info.Vid != 0x0CF2 || info.FeatureLen == 0) continue;
                            try
                            {
                                using (var d = Hw.HidDevice.Open(info))
                                {
                                    for (int k = 0; k < 3; k++)
                                    {
                                        d.SetFeature(Core.LianLiUniProtocol.RpmPrimer());
                                        Thread.Sleep(30);
                                        var r = d.GetInputReport(Core.LianLiUniProtocol.ReportId);
                                        Console.WriteLine("   rpm report: " + BitConverter.ToString(r, 0, Math.Min(16, r.Length)));
                                        var q = d.Read(500);
                                        Console.WriteLine("   interrupt:  " + (q == null ? "timeout" : BitConverter.ToString(q, 0, Math.Min(16, q.Length))));
                                        Thread.Sleep(300);
                                    }
                                }
                            }
                            catch (Exception e) { Console.WriteLine("   error: " + e.Message); }
                        }
                        return 0;
                    }

                    default:
                        Console.Error.WriteLine("usage: UniRGB.Fans.exe [--service | --console | --list | --hid-dump]");
                        return 2;
                }
            }
            catch (Exception e)
            {
                Log.Write("fatal: " + e);
                return 1;
            }
        }
    }
}
