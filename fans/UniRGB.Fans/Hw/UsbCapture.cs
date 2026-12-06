// USB topology and capture through the USBPcap filter driver
// (https://desowin.org/usbpcap/). The driver is installed separately by
// UniRGB's elevated helper; this service (LocalSystem) talks to its control
// devices \\.\USBPcapN directly, so no capture tool has to be shipped.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.ServiceProcess;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;
using UniRGB.Fans.Core;

namespace UniRGB.Fans.Hw
{
    public sealed class UsbDeviceInfo
    {
        public int Vid { get; set; }
        public int Pid { get; set; }
        public string Name { get; set; }
        public string Manufacturer { get; set; }
        /// <summary>USBPcap control device of the root hub, e.g. \\.\USBPcap2.</summary>
        public string Filter { get; set; }
        public int Address { get; set; }
        public bool IsHub { get; set; }
        /// <summary>OUT endpoint address → interface number.</summary>
        public Dictionary<int, int> EndpointInterface { get; set; } = new Dictionary<int, int>();
        public List<int> HidInterfaces { get; set; } = new List<int>();
    }

    public static class UsbTree
    {
        public static bool DriverInstalled()
        {
            try
            {
                using (var sc = new ServiceController("USBPcap")) { var _ = sc.Status; return true; }
            }
            catch { return false; }
        }

        public static List<string> Filters()
        {
            var list = new List<string>();
            for (int i = 1; i <= 32; i++)
            {
                var name = @"\\.\USBPcap" + i;
                using (var h = Native.CreateFile(name, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
                    if (!h.IsInvalid) list.Add(name);
            }
            return list;
        }

        // "\\.\USB#ROOT_HUB30#..." and "\??\USB#ROOT_HUB30#..." name the same hub.
        static string Norm(string path) => path?.TrimStart('\\', '.', '?').ToLowerInvariant();

        /// <summary>
        /// Every USB device under every root hub. Root hubs come from the host
        /// controllers, so the list works before USBPcap is installed;
        /// <see cref="UsbDeviceInfo.Filter"/> is set only when USBPcap watches that hub.
        /// </summary>
        public static List<UsbDeviceInfo> Devices()
        {
            var filters = new Dictionary<string, string>();
            foreach (var f in Filters())
            {
                var hub = HubSymlink(f);
                if (hub != null) filters[Norm(hub)] = f;
            }
            var all = new List<UsbDeviceInfo>();
            foreach (var root in RootHubs())
            {
                filters.TryGetValue(Norm(root), out var filter);
                try { WalkHub(root, filter, all, 0); }
                catch (Exception e) { Log.Write($"usb walk {root}: {e.Message}"); }
            }
            return all;
        }

        static readonly Guid HostControllerGuid = new Guid("3ABF6F2D-71C4-462A-8A92-1E6861E6AF27");

        static IEnumerable<string> RootHubs()
        {
            foreach (var hcd in Native.InterfacePaths(HostControllerGuid))
            {
                using (var h = Native.CreateFile(hcd, Native.GENERIC_WRITE, 2, IntPtr.Zero, 3, 0, IntPtr.Zero))
                {
                    if (h.IsInvalid) continue;
                    var buf = new byte[1024];
                    if (!Native.DeviceIoControl(h, Native.IOCTL_USB_GET_ROOT_HUB_NAME, buf, buf.Length, buf, buf.Length, out int n, IntPtr.Zero) || n <= 4)
                        continue;
                    var name = Encoding.Unicode.GetString(buf, 4, n - 4).TrimEnd('\0');
                    if (name.Length > 0) yield return @"\\.\" + name;
                }
            }
        }

        static string HubSymlink(string filter)
        {
            using (var h = Native.CreateFile(filter, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
            {
                if (h.IsInvalid) return null;
                var outBuf = new byte[2048];
                if (!Native.DeviceIoControl(h, Native.IOCTL_USBPCAP_GET_HUB_SYMLINK, null, 0, outBuf, outBuf.Length, out int n, IntPtr.Zero) || n < 4)
                    return null;
                var s = Encoding.Unicode.GetString(outBuf, 0, n).TrimEnd('\0');
                if (s.StartsWith(@"\??\")) s = s.Substring(4);
                return @"\\.\" + s.TrimStart('\\', '.');
            }
        }

        static void WalkHub(string hubPath, string filter, List<UsbDeviceInfo> all, int depth)
        {
            if (depth > 6) return;
            using (var hub = Native.CreateFile(hubPath, Native.GENERIC_WRITE, 2, IntPtr.Zero, 3, 0, IntPtr.Zero))
            {
                if (hub.IsInvalid) return;
                var node = new byte[76];
                if (!Native.DeviceIoControl(hub, Native.IOCTL_USB_GET_NODE_INFORMATION, node, node.Length, node, node.Length, out _, IntPtr.Zero))
                    return;
                int ports = node[6];
                for (int port = 1; port <= ports; port++)
                {
                    var ci = new byte[35 + 32 * 11];
                    BitConverter.GetBytes(port).CopyTo(ci, 0);
                    if (!Native.DeviceIoControl(hub, Native.IOCTL_USB_GET_NODE_CONNECTION_INFORMATION, ci, ci.Length, ci, ci.Length, out _, IntPtr.Zero))
                        continue;
                    int status = BitConverter.ToInt32(ci, 31);
                    if (status != 1) continue; // DeviceConnected
                    var dev = new UsbDeviceInfo
                    {
                        Vid = BitConverter.ToUInt16(ci, 12),
                        Pid = BitConverter.ToUInt16(ci, 14),
                        IsHub = ci[24] != 0,
                        Address = BitConverter.ToUInt16(ci, 25),
                        Filter = filter,
                    };
                    int iManufacturer = ci[4 + 14], iProduct = ci[4 + 15];
                    dev.Name = StringDescriptor(hub, port, iProduct);
                    dev.Manufacturer = StringDescriptor(hub, port, iManufacturer);
                    ParseConfig(ConfigDescriptor(hub, port), dev);
                    all.Add(dev);
                    if (dev.IsHub)
                    {
                        var nameBuf = new byte[1024];
                        BitConverter.GetBytes(port).CopyTo(nameBuf, 0);
                        if (Native.DeviceIoControl(hub, Native.IOCTL_USB_GET_NODE_CONNECTION_NAME, nameBuf, nameBuf.Length, nameBuf, nameBuf.Length, out int n, IntPtr.Zero) && n > 8)
                        {
                            var child = Encoding.Unicode.GetString(nameBuf, 8, n - 8).TrimEnd('\0');
                            if (child.Length > 0) WalkHub(@"\\.\" + child, filter, all, depth + 1);
                        }
                    }
                }
            }
        }

        static byte[] Descriptor(SafeFileHandle hub, int port, int type, int index, int lang, int len)
        {
            var buf = new byte[12 + len];
            BitConverter.GetBytes(port).CopyTo(buf, 0);
            buf[4] = 0x80; // bmRequest
            buf[5] = 0x06; // GET_DESCRIPTOR
            BitConverter.GetBytes((ushort)((type << 8) | index)).CopyTo(buf, 6);
            BitConverter.GetBytes((ushort)lang).CopyTo(buf, 8);
            BitConverter.GetBytes((ushort)len).CopyTo(buf, 10);
            if (!Native.DeviceIoControl(hub, Native.IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION, buf, buf.Length, buf, buf.Length, out int n, IntPtr.Zero) || n <= 12)
                return null;
            var d = new byte[n - 12];
            Array.Copy(buf, 12, d, 0, d.Length);
            return d;
        }

        static string StringDescriptor(SafeFileHandle hub, int port, int index)
        {
            if (index == 0) return null;
            var d = Descriptor(hub, port, 3, index, 0x0409, 255);
            if (d == null || d.Length < 2 || d[1] != 3) return null;
            int len = Math.Min(d[0], d.Length);
            return Encoding.Unicode.GetString(d, 2, Math.Max(0, len - 2)).Trim();
        }

        static byte[] ConfigDescriptor(SafeFileHandle hub, int port)
        {
            var head = Descriptor(hub, port, 2, 0, 0, 9);
            if (head == null || head.Length < 4) return null;
            int total = BitConverter.ToUInt16(head, 2);
            return Descriptor(hub, port, 2, 0, 0, Math.Min(total, 4096));
        }

        static void ParseConfig(byte[] cfg, UsbDeviceInfo dev)
        {
            if (cfg == null) return;
            int iface = -1;
            for (int i = 0; i + 1 < cfg.Length && cfg[i] > 0; i += cfg[i])
            {
                int type = cfg[i + 1];
                if (type == 4 && i + 5 < cfg.Length)
                {
                    iface = cfg[i + 2];
                    if (cfg[i + 5] == 3 && !dev.HidInterfaces.Contains(iface)) dev.HidInterfaces.Add(iface);
                }
                else if (type == 5 && i + 2 < cfg.Length && iface >= 0)
                {
                    int ep = cfg[i + 2];
                    if ((ep & 0x80) == 0) dev.EndpointInterface[ep] = iface;
                }
            }
        }
    }

    /// <summary>One running capture of one device. Keeps only host→device data.</summary>
    public sealed class UsbCapture : IDisposable
    {
        public static readonly TimeSpan MaxDuration = TimeSpan.FromMinutes(10);
        readonly SafeFileHandle _h;
        readonly Thread _thread;
        readonly UsbPcapParser _parser;
        readonly DateTime _started = DateTime.UtcNow;
        volatile bool _stop;
        readonly object _gate = new object();
        public CaptureSession Session { get; }
        public string Error { get; private set; }

        public UsbCapture(UsbDeviceInfo dev)
        {
            Session = new CaptureSession
            {
                Device = string.Join(" ", new[] { dev.Manufacturer, dev.Name }.Where(x => !string.IsNullOrWhiteSpace(x))),
                Vid = dev.Vid,
                Pid = dev.Pid,
                Started = DateTime.UtcNow.ToString("o"),
            };
            _parser = new UsbPcapParser(dev.Address, ep => dev.EndpointInterface.TryGetValue(ep, out var i) ? i : -1);
            _h = Native.CreateFile(dev.Filter, Native.GENERIC_READ | Native.GENERIC_WRITE, 0, IntPtr.Zero, 3, Native.FILE_FLAG_OVERLAPPED, IntPtr.Zero);
            if (_h.IsInvalid)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Не удалось открыть USBPcap (занят Wireshark'ом?)");
            Ioctl(Native.IOCTL_USBPCAP_SET_SNAPLEN_SIZE, BitConverter.GetBytes(65535u));
            Ioctl(Native.IOCTL_USBPCAP_SETUP_BUFFER, BitConverter.GetBytes(1u << 20));
            var filter = new byte[17];
            int a = dev.Address & 127;
            BitConverter.GetBytes(1u << (a % 32)).CopyTo(filter, (a / 32) * 4);
            Ioctl(Native.IOCTL_USBPCAP_START_FILTERING, filter);
            _thread = new Thread(Run) { IsBackground = true, Name = "usb-capture" };
            _thread.Start();
            Log.Write($"capture started: {dev.Vid:x4}:{dev.Pid:x4} addr {dev.Address} on {dev.Filter}");
        }

        void Ioctl(uint code, byte[] input)
        {
            // The handle is overlapped: give every ioctl its own event and wait for it.
            using (var ev = new ManualResetEvent(false))
            {
                var ov = Marshal.AllocHGlobal(32);
                try
                {
                    for (int i = 0; i < 32; i++) Marshal.WriteByte(ov, i, 0);
                    Marshal.WriteIntPtr(ov, 24, ev.SafeWaitHandle.DangerousGetHandle());
                    if (!Native.DeviceIoControl(_h, code, input, input?.Length ?? 0, null, 0, out _, ov))
                    {
                        int err = Marshal.GetLastWin32Error();
                        if (err != 997 || !Native.GetOverlappedResult(_h, ov, out _, true))
                            throw new Win32Exception(err == 997 ? Marshal.GetLastWin32Error() : err, $"USBPcap ioctl 0x{code:x}");
                    }
                }
                finally
                {
                    Marshal.FreeHGlobal(ov);
                }
            }
        }

        public double NowMs => (DateTime.UtcNow - _started).TotalMilliseconds;

        void Run()
        {
            const int size = 1 << 16;
            var buf = Marshal.AllocHGlobal(size);
            var ov = Marshal.AllocHGlobal(32);
            var managed = new byte[size];
            // Timestamps in the stream are relative to the first packet; re-base
            // them to the session start so marks (wall clock) line up.
            double? offset = null;
            using (var ev = new ManualResetEvent(false))
            {
                try
                {
                    while (!_stop)
                    {
                        if (DateTime.UtcNow - _started > MaxDuration)
                        {
                            Error = "Захват остановлен: прошло 10 минут";
                            break;
                        }
                        for (int i = 0; i < 32; i++) Marshal.WriteByte(ov, i, 0);
                        ev.Reset();
                        Marshal.WriteIntPtr(ov, 24, ev.SafeWaitHandle.DangerousGetHandle());
                        int n;
                        if (!Native.ReadFile(_h, buf, size, IntPtr.Zero, ov))
                        {
                            int err = Marshal.GetLastWin32Error();
                            if (err != 997)
                            {
                                if (!_stop) Error = "Чтение USBPcap: " + new Win32Exception(err).Message;
                                break;
                            }
                            while (!ev.WaitOne(200))
                            {
                                if (_stop)
                                {
                                    Native.CancelIoEx(_h, ov);
                                    Native.GetOverlappedResult(_h, ov, out _, true);
                                    return;
                                }
                            }
                        }
                        if (!Native.GetOverlappedResult(_h, ov, out n, false)) break;
                        if (n <= 0) continue;
                        Marshal.Copy(buf, managed, 0, n);
                        var pkts = _parser.Feed(managed, n);
                        if (pkts.Count == 0) continue;
                        lock (_gate)
                        {
                            if (offset == null) offset = NowMs - pkts[0].T;
                            foreach (var p in pkts)
                            {
                                p.T += offset.Value;
                                if (Session.Packets.Count < 200000) Session.Packets.Add(p);
                            }
                        }
                    }
                }
                catch (Exception e)
                {
                    Error = "Разбор потока USBPcap: " + e.Message;
                }
                finally
                {
                    Marshal.FreeHGlobal(ov);
                    Marshal.FreeHGlobal(buf);
                }
            }
        }

        public void Mark(string label, int[] color)
        {
            lock (_gate) Session.Marks.Add(new CaptureMark { T = NowMs, Label = label, Color = color });
        }

        public int PacketCount
        {
            get { lock (_gate) return Session.Packets.Count; }
        }

        public CaptureSession Stop()
        {
            if (_stop) { lock (_gate) return Session; }
            _stop = true;
            _thread.Join(3000);
            try { Ioctl(Native.IOCTL_USBPCAP_STOP_FILTERING, null); } catch { }
            _h.Dispose();
            Log.Write($"capture stopped: {Session.Packets.Count} packets");
            lock (_gate) return Session;
        }

        public void Dispose()
        {
            if (!_stop) Stop();
        }
    }

    static class Native
    {
        public const uint GENERIC_READ = 0x80000000, GENERIC_WRITE = 0x40000000, FILE_FLAG_OVERLAPPED = 0x40000000;

        static uint Ctl(uint dev, uint fn, uint method, uint access) => (dev << 16) | (access << 14) | (fn << 2) | method;

        public static readonly uint IOCTL_USBPCAP_SETUP_BUFFER = Ctl(0x22, 0x800, 0, 1);
        public static readonly uint IOCTL_USBPCAP_START_FILTERING = Ctl(0x22, 0x801, 0, 3);
        public static readonly uint IOCTL_USBPCAP_STOP_FILTERING = Ctl(0x22, 0x802, 0, 3);
        public static readonly uint IOCTL_USBPCAP_GET_HUB_SYMLINK = Ctl(0x22, 0x803, 0, 0);
        public static readonly uint IOCTL_USBPCAP_SET_SNAPLEN_SIZE = Ctl(0x22, 0x804, 0, 1);
        public static readonly uint IOCTL_USB_GET_NODE_INFORMATION = Ctl(0x22, 258, 0, 0);
        /// <summary>Sent to a host controller (same code as GET_NODE_INFORMATION on a hub).</summary>
        public static readonly uint IOCTL_USB_GET_ROOT_HUB_NAME = Ctl(0x22, 258, 0, 0);
        public static readonly uint IOCTL_USB_GET_NODE_CONNECTION_INFORMATION = Ctl(0x22, 259, 0, 0);
        public static readonly uint IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION = Ctl(0x22, 260, 0, 0);
        public static readonly uint IOCTL_USB_GET_NODE_CONNECTION_NAME = Ctl(0x22, 261, 0, 0);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        public static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);

        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool DeviceIoControl(SafeFileHandle h, uint code, byte[] inBuf, int inLen, byte[] outBuf, int outLen, out int returned, IntPtr ov);

        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool ReadFile(SafeFileHandle h, IntPtr buf, int len, IntPtr read, IntPtr ov);

        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool GetOverlappedResult(SafeFileHandle h, IntPtr ov, out int n, bool wait);

        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool CancelIoEx(SafeFileHandle h, IntPtr ov);

        [StructLayout(LayoutKind.Sequential)]
        struct SP_DEVICE_INTERFACE_DATA
        {
            public int cbSize;
            public Guid InterfaceClassGuid;
            public int Flags;
            public IntPtr Reserved;
        }

        [DllImport("setupapi.dll", SetLastError = true)]
        static extern IntPtr SetupDiGetClassDevs(ref Guid g, IntPtr e, IntPtr hwnd, int flags);
        [DllImport("setupapi.dll", SetLastError = true)]
        static extern bool SetupDiEnumDeviceInterfaces(IntPtr set, IntPtr info, ref Guid g, uint i, ref SP_DEVICE_INTERFACE_DATA d);
        [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr set, ref SP_DEVICE_INTERFACE_DATA d, IntPtr detail, int size, out int req, IntPtr info);
        [DllImport("setupapi.dll")]
        static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);

        public static List<string> InterfacePaths(Guid guid)
        {
            var list = new List<string>();
            var set = SetupDiGetClassDevs(ref guid, IntPtr.Zero, IntPtr.Zero, 0x12); // PRESENT | DEVICEINTERFACE
            if (set == new IntPtr(-1)) return list;
            try
            {
                var did = new SP_DEVICE_INTERFACE_DATA { cbSize = Marshal.SizeOf(typeof(SP_DEVICE_INTERFACE_DATA)) };
                for (uint i = 0; SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref guid, i, ref did); i++)
                {
                    SetupDiGetDeviceInterfaceDetail(set, ref did, IntPtr.Zero, 0, out int size, IntPtr.Zero);
                    if (size <= 0) continue;
                    var buf = Marshal.AllocHGlobal(size);
                    try
                    {
                        Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 6);
                        if (SetupDiGetDeviceInterfaceDetail(set, ref did, buf, size, out _, IntPtr.Zero))
                            list.Add(Marshal.PtrToStringUni(buf + 4));
                    }
                    finally { Marshal.FreeHGlobal(buf); }
                }
            }
            finally { SetupDiDestroyDeviceInfoList(set); }
            return list;
        }
    }
}
