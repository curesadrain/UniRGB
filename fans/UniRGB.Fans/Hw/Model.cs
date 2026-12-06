using System;
using System.Collections.Generic;

namespace UniRGB.Fans.Hw
{
    /// <summary>A fan or pump output UniRGB can drive.</summary>
    public interface IFanControl
    {
        string Id { get; }
        string Name { get; }
        string Device { get; }
        /// <summary>"fan" or "pump".</summary>
        string Kind { get; }
        /// <summary>Device safety floor in percent (pumps).</summary>
        double Floor { get; }
        double? Rpm { get; }
        /// <summary>Last duty commanded by us (or read back), percent.</summary>
        double? Duty { get; }
        /// <summary>True while the channel is under software control.</summary>
        bool Managed { get; }
        /// <summary>Re-send period for devices that may drop the setting (0 = only on change).</summary>
        double KeepaliveSeconds { get; }
        /// <summary>What <see cref="Reset"/> leaves the channel at, for the UI.</summary>
        string ResetDescription { get; }
        void Set(double percent);
        void Reset();
    }

    public sealed class TempReading
    {
        public string Id { get; set; }
        public string Name { get; set; }
        public string Device { get; set; }
        public double? Value { get; set; }
    }

    public sealed class RpmReading
    {
        public string Id { get; set; }
        public string Name { get; set; }
        public string Device { get; set; }
        public double? Rpm { get; set; }
    }

    /// <summary>A hub that must be told how many fans hang off each group.</summary>
    public interface IHubProvider
    {
        string HubKey { get; }
        string Name { get; }
        int Groups { get; }
        int[] Fans { get; }
        void ApplyFans(int[] fans);
    }

    public interface IProvider : IDisposable
    {
        string Name { get; }
        IReadOnlyList<IFanControl> Controls { get; }
        IReadOnlyList<TempReading> Temps { get; }
        IReadOnlyList<RpmReading> Rpms { get; }
        void Update();
    }

    public static class Ids
    {
        /// <summary>Stable short id from a device path (USB port location).</summary>
        public static string Hash(string s)
        {
            unchecked
            {
                uint h = 2166136261;
                foreach (char c in s.ToLowerInvariant()) { h ^= c; h *= 16777619; }
                return h.ToString("x8");
            }
        }
    }
}
