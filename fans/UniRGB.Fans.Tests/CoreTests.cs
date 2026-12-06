using System.IO;
using System.Xml.Linq;
using System.Collections.Generic;
using System.Linq;
using UniRGB.Fans.Core;
using Xunit;

public class CurveTests
{
    static List<CurvePoint> Pts(params double[] tp)
    {
        var l = new List<CurvePoint>();
        for (int i = 0; i < tp.Length; i += 2) l.Add(new CurvePoint(tp[i], tp[i + 1]));
        return l;
    }

    [Fact]
    public void Interpolates_and_clamps()
    {
        var p = Pts(30, 20, 70, 100);
        Assert.Equal(20, CurveMath.Evaluate(p, 10));
        Assert.Equal(60, CurveMath.Evaluate(p, 50));
        Assert.Equal(100, CurveMath.Evaluate(p, 95));
        Assert.Equal(100, CurveMath.Evaluate(new List<CurvePoint>(), 40)); // no points = full speed
    }

    [Fact]
    public void Unsorted_points_are_sorted()
    {
        Assert.Equal(60, CurveMath.Evaluate(Pts(70, 100, 30, 20), 50));
    }

    [Fact]
    public void Hysteresis_delays_spin_down_only()
    {
        var p = Pts(30, 20, 70, 100);
        var (d1, a1) = CurveMath.WithHysteresis(p, 60, 3, null, 0);
        Assert.Equal(80, d1);
        var (d2, _) = CurveMath.WithHysteresis(p, 58, 3, d1, a1); // within band: hold
        Assert.Equal(80, d2);
        var (d3, _) = CurveMath.WithHysteresis(p, 56, 3, d1, a1); // dropped 4°: follow
        Assert.Equal(72, d3);
        var (d4, _) = CurveMath.WithHysteresis(p, 61, 3, d1, a1); // rising: immediate
        Assert.Equal(82, d4);
    }

    [Fact]
    public void Presets_are_monotonic_and_end_high()
    {
        foreach (var name in new[] { "silent", "balanced", "performance", "full" })
        {
            var p = CurveMath.Preset(name);
            Assert.True(p.Zip(p.Skip(1), (a, b) => b.T > a.T && b.P >= a.P).All(x => x), name);
            Assert.Equal(100, p.Last().P);
        }
    }
}

public class PolicyTests
{
    [Fact]
    public void Default_mode_hands_back()
    {
        Assert.Null(Policy.Target(null, 0, _ => 50, false));
        Assert.Null(Policy.Target(new Assignment { Mode = Modes.Default }, 0, _ => 50, false));
    }

    [Fact]
    public void Floors_apply()
    {
        Assert.Equal(50, Policy.Target(new Assignment { Mode = Modes.Fixed, Percent = 10 }, 50, _ => null, false));
        Assert.Equal(35, Policy.Target(new Assignment { Mode = Modes.Fixed, Percent = 10, MinPercent = 35 }, 0, _ => null, false));
    }

    [Fact]
    public void Lost_sensor_or_missing_curve_fails_safe()
    {
        var a = new Assignment { Mode = Modes.Curve, Curve = "c" };
        Assert.Equal(100, Policy.Target(a, 0, _ => 40, true));
        Assert.Equal(100, Policy.Target(a, 0, _ => null, false));
        Assert.Equal(40, Policy.Target(a, 0, _ => 40, false));
    }
}

public class LianLiTests
{
    [Fact]
    public void Families()
    {
        Assert.Equal(UniFamily.SLI, LianLiUniProtocol.FamilyFor(0xA102));
        Assert.Equal(UniFamily.SLV2, LianLiUniProtocol.FamilyFor(0xA105));
        Assert.Null(LianLiUniProtocol.FamilyFor(0x1234));
    }

    [Fact]
    public void Duty_mapping_raw_vs_floored()
    {
        Assert.Equal(0, LianLiUniProtocol.DutyByte(UniFamily.SL, 0));
        Assert.Equal(5, LianLiUniProtocol.DutyByte(UniFamily.AL, 5));
        Assert.Equal(1, LianLiUniProtocol.DutyByte(UniFamily.SLI, 0));
        Assert.Equal(10, LianLiUniProtocol.DutyByte(UniFamily.SLI, 3));
        Assert.Equal(55, LianLiUniProtocol.DutyByte(UniFamily.SLV2, 55));
        Assert.Equal(100, LianLiUniProtocol.DutyByte(UniFamily.ALV2, 140));
    }

    [Fact]
    public void Reports()
    {
        Assert.Equal(new byte[] { 0xE0, 34, 0, 60 }, LianLiUniProtocol.SetSpeed(UniFamily.SLI, 2, 60));
        Assert.Equal(new byte[] { 0xE0, 16, 98, 0x80, 0, 0 }, LianLiUniProtocol.Manual(UniFamily.SLI, 3));
        Assert.Equal(new byte[] { 0xE0, 16, 49, 0x11, 0, 0 }, LianLiUniProtocol.MotherboardSync(UniFamily.SL, 0));
        Assert.Equal(new byte[] { 0xE0, 16, 66, 0x88, 0, 0 }, LianLiUniProtocol.MotherboardSync(UniFamily.AL, 3));
        Assert.Equal(new byte[] { 0xE0, 80, 0 }, LianLiUniProtocol.RpmPrimer());
        // L-Connect setFanQuantity, as documented by FanControl.LianLi (SlInfinityLightingEncoder.EncodeQuantity).
        Assert.Equal(new byte[] { 0xE0, 16, 96, 1, 3, 0, 0 }, LianLiUniProtocol.FanQuantity(0, 3));
        Assert.Equal(new byte[] { 0xE0, 16, 96, 4, 4, 0, 0 }, LianLiUniProtocol.FanQuantity(3, 9));
        Assert.True(LianLiUniProtocol.HasQuantity(UniFamily.SLI));
        Assert.False(LianLiUniProtocol.HasQuantity(UniFamily.SL));
    }

    [Fact]
    public void Rpm_decode_and_plausibility()
    {
        var r = new byte[65];
        r[0] = 0xE0; r[1] = 0x04; r[2] = 0x4C; // ch0 = 1100 (offset 1)
        r[3] = 0xC3; r[4] = 0x50;              // ch1 = 50000 → garbage
        Assert.Equal(1100, LianLiUniProtocol.DecodeRpm(UniFamily.SLI, r, 0));
        Assert.Null(LianLiUniProtocol.DecodeRpm(UniFamily.SLI, r, 1));
        Assert.Equal(0x4CC3, (r[2] << 8) | r[3]);
        Assert.Equal(0x044C >> 8, r[1]);
        Assert.Null(LianLiUniProtocol.DecodeRpm(UniFamily.SLV2, new byte[3], 0));
    }
}

public class GalahadTests
{
    [Fact]
    public void Frames()
    {
        var f = Galahad2Protocol.SetFan(42);
        Assert.Equal(64, f.Length);
        Assert.Equal(new byte[] { 0x01, 0x8B, 0, 0, 0, 2, 0, 42 }, f.Take(8).ToArray());
        Assert.Equal(50, Galahad2Protocol.SetPump(10)[7]); // pump floor
        Assert.Equal(100, Galahad2Protocol.SetPump(100)[7]);
        Assert.Equal(new byte[] { 0x01, 0x81, 0, 0, 0, 0 }, Galahad2Protocol.Handshake().Take(6).ToArray());
    }

    [Fact]
    public void Handshake_reply_from_published_capture()
    {
        // "01 81 00 00 00 07 00 00 0b 5e 01 15 06": fan 0 rpm, pump 2910 rpm.
        var r = new byte[] { 0x01, 0x81, 0, 0, 0, 0x07, 0x00, 0x00, 0x0B, 0x5E, 0x01, 0x15, 0x06 };
        Assert.Equal((0, 2910), Galahad2Protocol.DecodeHandshake(r));
        r[1] = 0x85;
        Assert.Null(Galahad2Protocol.DecodeHandshake(r));
    }
}

public class CorsairNzxtTests
{
    [Fact]
    public void Commander_pro()
    {
        var c = CommanderProProtocol.SetDuty(2, 55);
        Assert.Equal(65, c.Length);
        Assert.Equal(new byte[] { 0, 0x23, 2, 55 }, c.Take(4).ToArray());
        Assert.Equal(1234, CommanderProProtocol.U16(new byte[] { 0x00, 0x04, 0xD2 }));
        Assert.True(CommanderProProtocol.Connected(new byte[] { 0, 2, 0, 1 }, 0));
        Assert.False(CommanderProProtocol.Connected(new byte[] { 0, 2, 0, 1 }, 1));
    }

    [Fact]
    public void Nzxt_smart2()
    {
        var d = NzxtSmart2Protocol.SetDuty(1, 65);
        Assert.Equal(new byte[] { 0x62, 0x01, 0x02, 0, 65, 0 }, d.Take(6).ToArray());
        var s = new byte[64];
        s[0] = 0x67; s[1] = 0x02; s[16] = 2; s[24] = 0xDC; s[25] = 0x05; // fan1 = 1500 (LE)
        Assert.Equal(1500, NzxtSmart2Protocol.DecodeStatus(s)[0]);
        Assert.True(NzxtSmart2Protocol.Connected(s, 0));
        Assert.False(NzxtSmart2Protocol.Connected(s, 1));
    }
}

public class PackagingTests
{
    // A malformed manifest makes Windows refuse to start the service at all
    // (SideBySide error, "service not started"), so guard it in CI.
    [Fact]
    public void Manifest_is_well_formed_xml()
    {
        var dir = System.AppContext.BaseDirectory;
        while (dir != null && !File.Exists(Path.Combine(dir, "UniRGB.Fans", "app.manifest")))
            dir = Path.GetDirectoryName(dir);
        Assert.NotNull(dir);
        var doc = XDocument.Load(Path.Combine(dir, "UniRGB.Fans", "app.manifest"));
        Assert.Equal("assembly", doc.Root.Name.LocalName);
    }
}
