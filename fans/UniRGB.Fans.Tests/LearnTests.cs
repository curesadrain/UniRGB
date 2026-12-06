using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UniRGB.Fans.Core;
using Xunit;

public class LearnTests
{
    static readonly (string label, int[] c)[] Steps =
    {
        ("красный", new[] { 255, 0, 0 }),
        ("зелёный", new[] { 0, 255, 0 }),
        ("синий", new[] { 0, 0, 255 }),
        ("белый", new[] { 255, 255, 255 }),
        ("чёрный", new[] { 0, 0, 0 }),
        ("#336699", new[] { 0x33, 0x66, 0x99 }),
    };

    /// <summary>Simulates a vendor app: per step a few noise packets, then the "real" frame burst.</summary>
    static CaptureSession Simulate(Func<int[], int, List<UsbPacket>> frame, int vid = 0x3554, int pid = 0xf548)
    {
        var s = new CaptureSession { Device = "Test", Vid = vid, Pid = pid };
        double t = 0;
        int step = 0;
        foreach (var (label, c) in Steps)
        {
            s.Marks.Add(new CaptureMark { T = t, Label = label, Color = c });
            // an earlier half-applied attempt (other layout) that must be ignored
            s.Packets.Add(new UsbPacket { T = t + 100, Kind = "interrupt", Endpoint = 2, Interface = 1, Hex = "aa55" });
            double ft = t + 1000;
            foreach (var p in frame(c, step))
            {
                p.T = ft;
                ft += 5;
                s.Packets.Add(p);
            }
            t += 3000;
            step++;
        }
        s.Marks.Add(new CaptureMark { T = t, Label = "конец" });
        return s;
    }

    static UsbPacket Feature(int reportId, byte[] data) => new UsbPacket
    {
        Kind = "control", RequestType = 0x21, Request = 0x09, Value = (3 << 8) | reportId, Index = 1, Interface = 1,
        Hex = Bytes.ToHex(data),
    };

    [Fact]
    public void Interleaved_rgb_with_sum8()
    {
        var s = Simulate((c, _) =>
        {
            var d = new List<byte> { 0x07, 0x0e, 4 };
            for (int i = 0; i < 4; i++) d.AddRange(new[] { (byte)c[0], (byte)c[1], (byte)c[2] });
            d.Add((byte)d.Skip(1).Aggregate(0, (a, x) => (a + x) & 0xFF));
            return new List<UsbPacket> { Feature(7, d.ToArray()) };
        });
        var r = Learner.Learn(s);
        Assert.True(r.Ok, string.Join("\n", r.Log));
        Assert.Equal(4, r.Driver.Leds);
        Assert.Equal("feature", r.Driver.Packets[0].Kind);
        Assert.Equal(7, r.Driver.Packets[0].ReportId);
        Assert.Equal(1, r.Driver.Interface);
        var cs = Assert.Single(r.Driver.Packets[0].Checksums);
        Assert.Equal("sum8", cs.Type);
        // per-LED render: LED 2 red only
        var rgb = new byte[12];
        rgb[6] = 200;
        var b = DriverRender.Render(r.Driver, rgb)[0];
        Assert.Equal(200, b[3 + 6]);
        Assert.Equal((byte)b.Skip(1).Take(b.Length - 2).Aggregate(0, (a, x) => (a + x) & 0xFF), b[b.Length - 1]);
    }

    [Fact]
    public void Planar_grb_scaled_two_packets_plus_commit()
    {
        // 3 LEDs, 0..100 scale, G plane then R plane then B plane split over 2 interrupt packets, then a constant commit.
        var s = Simulate((c, _) =>
        {
            byte S(int v) => (byte)Math.Round(v * 100 / 255.0);
            var p1 = new byte[] { 0x01, S(c[1]), S(c[1]), S(c[1]), S(c[0]), S(c[0]) };
            var p2 = new byte[] { 0x02, S(c[0]), S(c[2]), S(c[2]), S(c[2]), 0 };
            return new List<UsbPacket>
            {
                new UsbPacket { Kind = "interrupt", Endpoint = 3, Interface = 2, Hex = Bytes.ToHex(p1) },
                new UsbPacket { Kind = "interrupt", Endpoint = 3, Interface = 2, Hex = Bytes.ToHex(p2) },
                new UsbPacket { Kind = "interrupt", Endpoint = 3, Interface = 2, Hex = "0f0001" },
            };
        });
        var r = Learner.Learn(s);
        Assert.True(r.Ok, string.Join("\n", r.Log));
        Assert.Equal(3, r.Driver.Leds);
        Assert.Equal(3, r.Driver.Packets.Count);
        Assert.Equal(2, r.Driver.Interface);
        Assert.InRange(r.Driver.Packets[0].Fields[0].Scale, 0.39, 0.40);
        // LED 0 pure red at 255 → R plane first byte = 100
        var b = DriverRender.Render(r.Driver, DriverRender.Uniform(3, new[] { 255, 0, 0 }));
        Assert.Equal("010000006464", Bytes.ToHex(b[0]));
        Assert.Equal("0f0001", Bytes.ToHex(b[2]));
    }

    [Fact]
    public void Crc16_is_found()
    {
        var s = Simulate((c, _) =>
        {
            var d = new List<byte> { 0x05, 0x01, (byte)c[0], (byte)c[1], (byte)c[2] };
            int crc = Checksums.Compute("crc16-modbus", d.ToArray(), 0, d.Count);
            d.Add((byte)crc);
            d.Add((byte)(crc >> 8));
            return new List<UsbPacket> { Feature(5, d.ToArray()) };
        });
        var r = Learner.Learn(s);
        Assert.True(r.Ok, string.Join("\n", r.Log));
        Assert.Equal("crc16-modbus", r.Driver.Packets[0].Checksums[0].Type);
    }

    [Fact]
    public void Rolling_counter_is_rejected_with_reason()
    {
        var s = Simulate((c, step) => new List<UsbPacket> { Feature(1, new byte[] { 0x01, (byte)(step * 37 + 11), (byte)c[0], (byte)c[1], (byte)c[2] }) });
        var r = Learner.Learn(s);
        Assert.False(r.Ok);
        Assert.Contains(r.Log, l => l.Contains("не удалось объяснить"));
    }

    [Fact]
    public void Vendor_request_is_rejected()
    {
        var s = Simulate((c, _) => new List<UsbPacket>
        {
            new UsbPacket { Kind = "control", RequestType = 0x40, Request = 0x01, Hex = Bytes.ToHex(new[] { (byte)c[0], (byte)c[1], (byte)c[2] }) },
        });
        var r = Learner.Learn(s);
        Assert.False(r.Ok);
        Assert.Contains(r.Log, l => l.Contains("нестандартный запрос"));
    }

    static byte[] Record(double tMs, ushort device, byte endpoint, byte transfer, byte info, byte[] payload, bool control = false, byte stage = 0)
    {
        var ms = new MemoryStream();
        var w = new BinaryWriter(ms);
        int headerLen = control ? 28 : 27;
        w.Write((uint)(tMs / 1000)); w.Write((uint)(tMs % 1000 * 1000));
        w.Write((uint)(headerLen + payload.Length)); w.Write((uint)(headerLen + payload.Length));
        w.Write((ushort)headerLen); w.Write((ulong)1); w.Write((uint)0); w.Write((ushort)9); w.Write(info);
        w.Write((ushort)1); w.Write(device); w.Write(endpoint); w.Write(transfer); w.Write((uint)payload.Length);
        if (control) w.Write(stage);
        w.Write(payload);
        return ms.ToArray();
    }

    [Fact]
    public void Pcap_stream_keeps_only_host_to_device()
    {
        var ms = new MemoryStream();
        var w = new BinaryWriter(ms);
        w.Write(0xA1B2C3D4); w.Write((ushort)2); w.Write((ushort)4); w.Write(0); w.Write(0u); w.Write(65535u); w.Write(249u);
        // SET_REPORT feature id 7 to interface 1 with 3 data bytes
        w.Write(Record(1000, 5, 0, 2, 0, new byte[] { 0x21, 0x09, 0x07, 0x03, 0x01, 0x00, 0x03, 0x00, 0x07, 0xAA, 0xBB }, control: true));
        // keystroke: interrupt IN completion — must be dropped
        w.Write(Record(1001, 5, 0x81, 1, 1, new byte[] { 0, 0, 0x04, 0, 0, 0, 0, 0 }));
        // interrupt OUT to EP 2
        w.Write(Record(1002, 5, 0x02, 1, 0, new byte[] { 0x10, 0x20 }));
        // other device — dropped
        w.Write(Record(1003, 6, 0x02, 1, 0, new byte[] { 0x99 }));
        // GET_REPORT (device→host) — dropped
        w.Write(Record(1004, 5, 0x80, 2, 0, new byte[] { 0xA1, 0x01, 0x07, 0x03, 0x01, 0x00, 0x03, 0x00, 0xFF }, control: true));
        var all = ms.ToArray();
        var parser = new UsbPcapParser(5, ep => ep == 2 ? 3 : -1);
        // feed in awkward chunks
        var got = new List<UsbPacket>();
        for (int i = 0; i < all.Length; i += 7)
        {
            var chunk = all.Skip(i).Take(7).ToArray();
            got.AddRange(parser.Feed(chunk, chunk.Length));
        }
        Assert.Equal(2, got.Count);
        Assert.Equal("control", got[0].Kind);
        Assert.Equal(0x0307, got[0].Value);
        Assert.Equal(1, got[0].Interface);
        Assert.Equal("07aabb", got[0].Hex);
        Assert.Equal(0, got[0].T);
        Assert.Equal("interrupt", got[1].Kind);
        Assert.Equal(3, got[1].Interface);
        Assert.Equal("1020", got[1].Hex);
        Assert.Equal(2, got[1].T, 3);
    }
}
