using System;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.ServiceProcess;
using System.Text;
using System.Text.Json;
using System.Threading;
using UniRGB.Fans.Core;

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
        readonly TcpListener _listener = new TcpListener(IPAddress.Loopback, Port);
        volatile bool _stop;

        public IpcServer(Engine engine)
        {
            _engine = engine;
        }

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
                            throw new ArgumentException("unknown cmd " + cmd);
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
            _ipc = new IpcServer(_engine);
            _ipc.Start();
        }

        protected override void OnStop() => Shutdown("stop");
        protected override void OnShutdown() => Shutdown("shutdown");

        void Shutdown(string why)
        {
            Log.Write("service " + why + ": restoring defaults");
            _ipc?.Dispose();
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
                            using (var ipc = new IpcServer(engine))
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
