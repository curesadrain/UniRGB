// Minimal Win32 HID transport: enumerate by VID/PID, output/feature/input
// reports and reads with a timeout (overlapped I/O so a silent device can
// never hang the control loop). Mirrors hidapi semantics: buffers start with
// the report id; a leading 0 is stripped from reads.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace UniRGB.Fans.Hw
{
    public sealed class HidInfo
    {
        public string Path;
        public int Vid, Pid;
        public int UsagePage, Usage;
        public int InputLen, OutputLen, FeatureLen;
    }

    public sealed class HidDevice : IDisposable
    {
        public HidInfo Info { get; }
        readonly SafeFileHandle _h;
        readonly object _io = new object();

        HidDevice(HidInfo info, SafeFileHandle h)
        {
            Info = info;
            _h = h;
        }

        public static HidDevice Open(HidInfo info)
        {
            var h = CreateFile(info.Path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                IntPtr.Zero, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, IntPtr.Zero);
            if (h.IsInvalid) throw new Win32Exception(Marshal.GetLastWin32Error(), "open " + info.Path);
            return new HidDevice(info, h);
        }

        static byte[] Padded(byte[] data, int len)
        {
            var b = new byte[Math.Max(len, data.Length)];
            Array.Copy(data, b, data.Length);
            return b;
        }

        public void SetFeature(byte[] data)
        {
            lock (_io)
            {
                var b = Padded(data, Info.FeatureLen);
                if (!HidD_SetFeature(_h, b, b.Length)) throw new Win32Exception(Marshal.GetLastWin32Error(), "SetFeature");
            }
        }

        public void SetOutputReport(byte[] data)
        {
            lock (_io)
            {
                var b = Padded(data, Info.OutputLen);
                if (!HidD_SetOutputReport(_h, b, b.Length)) throw new Win32Exception(Marshal.GetLastWin32Error(), "SetOutputReport");
            }
        }

        public byte[] GetInputReport(byte reportId)
        {
            lock (_io)
            {
                var b = new byte[Math.Max(2, Info.InputLen)];
                b[0] = reportId;
                if (!HidD_GetInputReport(_h, b, b.Length)) throw new Win32Exception(Marshal.GetLastWin32Error(), "GetInputReport");
                return b;
            }
        }

        public void FlushQueue()
        {
            lock (_io) HidD_FlushQueue(_h);
        }

        public void Write(byte[] data, int timeoutMs = 1000)
        {
            lock (_io)
            {
                var b = Padded(data, Info.OutputLen);
                Overlapped(b, true, timeoutMs, "write");
            }
        }

        /// <returns>The report (leading 0 report id stripped), or null on timeout.</returns>
        public byte[] Read(int timeoutMs)
        {
            lock (_io)
            {
                var b = new byte[Math.Max(1, Info.InputLen)];
                int n = Overlapped(b, false, timeoutMs, "read", allowTimeout: true);
                if (n <= 0) return null;
                if (b[0] == 0)
                {
                    var s = new byte[n - 1];
                    Array.Copy(b, 1, s, 0, n - 1);
                    return s;
                }
                if (n == b.Length) return b;
                var r = new byte[n];
                Array.Copy(b, r, n);
                return r;
            }
        }

        /// <summary>
        /// Overlapped read/write with a timeout. The buffer is pinned for the
        /// whole operation (the kernel writes into it after the call returns).
        /// </summary>
        int Overlapped(byte[] buf, bool write, int timeoutMs, string what, bool allowTimeout = false)
        {
            using (var ev = new ManualResetEvent(false))
            {
                var pin = GCHandle.Alloc(buf, GCHandleType.Pinned);
                var ov = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(NativeOverlapped)));
                try
                {
                    var no = new NativeOverlapped { EventHandle = ev.SafeWaitHandle.DangerousGetHandle() };
                    Marshal.StructureToPtr(no, ov, false);
                    var ptr = pin.AddrOfPinnedObject();
                    bool ok = write
                        ? WriteFile(_h, ptr, buf.Length, IntPtr.Zero, ov)
                        : ReadFile(_h, ptr, buf.Length, IntPtr.Zero, ov);
                    if (!ok)
                    {
                        int err = Marshal.GetLastWin32Error();
                        if (err != ERROR_IO_PENDING) throw new Win32Exception(err, what);
                        if (!ev.WaitOne(timeoutMs))
                        {
                            CancelIoEx(_h, ov);
                            GetOverlappedResult(_h, ov, out _, true);
                            if (allowTimeout) return 0;
                            throw new TimeoutException("HID " + what + " timed out");
                        }
                    }
                    if (!GetOverlappedResult(_h, ov, out int n, false))
                        throw new Win32Exception(Marshal.GetLastWin32Error(), what);
                    return n;
                }
                finally
                {
                    Marshal.FreeHGlobal(ov);
                    pin.Free();
                }
            }
        }

        public void Dispose() => _h.Dispose();

        // -------------------------------------------------------------------
        // Enumeration
        // -------------------------------------------------------------------

        public static List<HidInfo> Enumerate(Func<int, int, bool> filter)
        {
            var list = new List<HidInfo>();
            HidD_GetHidGuid(out Guid guid);
            var set = SetupDiGetClassDevs(ref guid, IntPtr.Zero, IntPtr.Zero, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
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
                        if (!SetupDiGetDeviceInterfaceDetail(set, ref did, buf, size, out _, IntPtr.Zero)) continue;
                        string path = Marshal.PtrToStringUni(buf + 4);
                        var info = Probe(path, filter);
                        if (info != null) list.Add(info);
                    }
                    finally
                    {
                        Marshal.FreeHGlobal(buf);
                    }
                }
            }
            finally
            {
                SetupDiDestroyDeviceInfoList(set);
            }
            return list;
        }

        static HidInfo Probe(string path, Func<int, int, bool> filter)
        {
            // Zero access: attributes/caps can be read even from devices opened exclusively.
            using (var h = CreateFile(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, IntPtr.Zero, OPEN_EXISTING, 0, IntPtr.Zero))
            {
                if (h.IsInvalid) return null;
                var attr = new HIDD_ATTRIBUTES { Size = Marshal.SizeOf(typeof(HIDD_ATTRIBUTES)) };
                if (!HidD_GetAttributes(h, ref attr)) return null;
                if (!filter(attr.VendorID, attr.ProductID)) return null;
                var info = new HidInfo { Path = path, Vid = attr.VendorID, Pid = attr.ProductID };
                if (HidD_GetPreparsedData(h, out IntPtr pp))
                {
                    try
                    {
                        if (HidP_GetCaps(pp, out HIDP_CAPS caps) == HIDP_STATUS_SUCCESS)
                        {
                            info.UsagePage = caps.UsagePage;
                            info.Usage = caps.Usage;
                            info.InputLen = caps.InputReportByteLength;
                            info.OutputLen = caps.OutputReportByteLength;
                            info.FeatureLen = caps.FeatureReportByteLength;
                        }
                    }
                    finally
                    {
                        HidD_FreePreparsedData(pp);
                    }
                }
                return info;
            }
        }

        // -------------------------------------------------------------------
        // Interop
        // -------------------------------------------------------------------

        const uint GENERIC_READ = 0x80000000, GENERIC_WRITE = 0x40000000;
        const uint FILE_SHARE_READ = 1, FILE_SHARE_WRITE = 2, OPEN_EXISTING = 3, FILE_FLAG_OVERLAPPED = 0x40000000;
        const int ERROR_IO_PENDING = 997;
        const int DIGCF_PRESENT = 2, DIGCF_DEVICEINTERFACE = 0x10;
        const int HIDP_STATUS_SUCCESS = 0x00110000;

        [StructLayout(LayoutKind.Sequential)]
        struct SP_DEVICE_INTERFACE_DATA
        {
            public int cbSize;
            public Guid InterfaceClassGuid;
            public int Flags;
            public IntPtr Reserved;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct HIDD_ATTRIBUTES
        {
            public int Size;
            public ushort VendorID;
            public ushort ProductID;
            public ushort VersionNumber;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct HIDP_CAPS
        {
            public ushort Usage;
            public ushort UsagePage;
            public ushort InputReportByteLength;
            public ushort OutputReportByteLength;
            public ushort FeatureReportByteLength;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)]
            public ushort[] Reserved;
            public ushort NumberLinkCollectionNodes, NumberInputButtonCaps, NumberInputValueCaps, NumberInputDataIndices;
            public ushort NumberOutputButtonCaps, NumberOutputValueCaps, NumberOutputDataIndices;
            public ushort NumberFeatureButtonCaps, NumberFeatureValueCaps, NumberFeatureDataIndices;
        }

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool ReadFile(SafeFileHandle h, IntPtr buf, int len, IntPtr read, IntPtr ov);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool WriteFile(SafeFileHandle h, IntPtr buf, int len, IntPtr written, IntPtr ov);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool GetOverlappedResult(SafeFileHandle h, IntPtr ov, out int n, bool wait);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool CancelIoEx(SafeFileHandle h, IntPtr ov);

        [DllImport("hid.dll")] static extern void HidD_GetHidGuid(out Guid g);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_GetAttributes(SafeFileHandle h, ref HIDD_ATTRIBUTES a);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr pp);
        [DllImport("hid.dll")] static extern bool HidD_FreePreparsedData(IntPtr pp);
        [DllImport("hid.dll")] static extern int HidP_GetCaps(IntPtr pp, out HIDP_CAPS caps);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_SetFeature(SafeFileHandle h, byte[] b, int len);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_SetOutputReport(SafeFileHandle h, byte[] b, int len);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_GetInputReport(SafeFileHandle h, byte[] b, int len);
        [DllImport("hid.dll", SetLastError = true)] static extern bool HidD_FlushQueue(SafeFileHandle h);

        [DllImport("setupapi.dll", SetLastError = true)]
        static extern IntPtr SetupDiGetClassDevs(ref Guid g, IntPtr enumerator, IntPtr parent, int flags);
        [DllImport("setupapi.dll", SetLastError = true)]
        static extern bool SetupDiEnumDeviceInterfaces(IntPtr set, IntPtr devInfo, ref Guid g, uint idx, ref SP_DEVICE_INTERFACE_DATA d);
        [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr set, ref SP_DEVICE_INTERFACE_DATA d, IntPtr detail, int size, out int required, IntPtr devInfo);
        [DllImport("setupapi.dll")] static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    }
}
