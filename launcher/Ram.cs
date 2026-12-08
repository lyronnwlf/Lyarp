// The installed memory's part of the automatic preset.
//
// The card's row decides how the title looks and the processor's class decides how far it can
// reach before it stutters. What is left is what the host can hold: the kept mip cache (host
// memory, megabytes of textures read once and kept), DirectStorage's staging (host memory, the
// window reads land in), the buffers prepared ahead of use, and the title's own texture
// streaming, which pages every texture through host memory on its way to the card. A host of
// 8 GB cannot hold what a host of 64 can, so those are held to the class here.
//
// Nothing visual is decided here. Lighting, shadows and global illumination stay where the card's
// row put them: a small host loses distance and caching, not the look of the scene.
//
// The classes are sizing decisions from the installed figures, not measurements.
using System;
using System.Collections.Generic;
using System.Globalization;

namespace Larp
{
    // The installed memory, as a profile sees it.
    public sealed class Ram
    {
        public double Gb;
        public int Step;            // Rams.Tight .. Rams.Large
        public string Class = "";    // Tight, Standard, Comfortable, Ample, Large
        public string Label = "";    // `16.0 GB (Standard)`

        public override string ToString() { return Label; }
    }

    // One class of host memory and what it can hold.
    public sealed class RamPreset
    {
        public string Name = "";
        public int MipsMb;          // ceiling for the kept mip cache (host memory)
        public int StagingMb;       // DirectStorage staging window (host memory)
        public string Streaming = "high";   // ceiling for texture_streaming_quality
        public bool Textures;       // one step down on every texture cap
        public bool Ahead;          // buffers prepared ahead of use
    }

    public static class Rams
    {
        public const int Tight = 0;
        public const int Standard = 1;
        public const int Comfortable = 2;
        public const int Ample = 3;
        public const int Large = 4;

        public static readonly string[] Classes = { "Tight", "Standard", "Comfortable", "Ample", "Large" };

        static readonly RamPreset[] Presets = Build();

        static RamPreset[] Build()
        {
            // name, kept mips MiB, staging MiB, streaming ceiling, one texture step down, buffers ahead
            var list = new List<RamPreset>();
            list.Add(Make("Tight", 128, 32, "medium", true, false));
            list.Add(Make("Standard", 256, 32, "high", false, true));
            list.Add(Make("Comfortable", 384, 64, "high", false, true));
            list.Add(Make("Ample", 512, 128, "ultra", false, true));
            list.Add(Make("Large", 512, 256, "ultra", false, true));
            return list.ToArray();
        }

        static RamPreset Make(string name, int mips, int staging, string streaming, bool textures, bool ahead)
        {
            var preset = new RamPreset();
            preset.Name = name; preset.MipsMb = mips; preset.StagingMb = staging;
            preset.Streaming = streaming; preset.Textures = textures; preset.Ahead = ahead;
            return preset;
        }

        // 8 GB is where Windows, the title and its host copies stop sharing comfortably;
        // 16 is the common desktop, 32 has room, 64 and above have room to hold textures.
        public static int StepFor(double gb)
        {
            if (gb <= 0) return Standard;
            if (gb <= 8) return Tight;
            if (gb <= 16) return Standard;
            if (gb <= 32) return Comfortable;
            if (gb <= 64) return Ample;
            return Large;
        }

        public static Ram Detect()
        {
            var ram = new Ram();
            ram.Gb = Profiles.RamGb();
            ram.Step = StepFor(ram.Gb);
            ram.Class = Classes[ram.Step];
            ram.Label = (ram.Gb > 0 ? ram.Gb.ToString("0.0", CultureInfo.InvariantCulture) + " GB" : "unknown")
                + " (" + ram.Class + ")";
            return ram;
        }

        static Ram cached;
        public static Ram Detected()
        {
            if (cached == null) cached = Detect();
            return cached;
        }

        public static RamPreset PresetFor(Ram ram)
        {
            return Presets[ram == null ? Standard : ram.Step];
        }

        // The memory's share of the engine settings: what the title streams and keeps.
        public static void Fit(Dictionary<string, string> s, Ram ram)
        {
            if (ram == null) return;
            RamPreset preset = PresetFor(ram);
            if (preset.Textures)
                foreach (string key in Profiles.TextureKeys)
                    if (s.ContainsKey(key)) s[key] = Profiles.Coarser(s[key]);
            if (s.ContainsKey("texture_streaming_quality"))
                s["texture_streaming_quality"] = Profiles.LowerQuality(s["texture_streaming_quality"], preset.Streaming);
            // Distances are paid twice here: host memory holds what the card is about to stream.
            if (preset.Streaming == "medium" && s.ContainsKey("tex_lod_scale_global"))
                s["tex_lod_scale_global"] = Profiles.Lower(s["tex_lod_scale_global"], "0.75");
        }

        // The launch variables the installed memory decides. A value already in `env` is the
        // player's and is left alone; where the processor's preset disagrees, memory wins.
        public static Dictionary<string, string> Launch(Ram ram)
        {
            RamPreset preset = PresetFor(ram);
            var e = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            e["LARP_DSTORAGE_STAGING_MB"] = preset.StagingMb.ToString(CultureInfo.InvariantCulture);
            // Buffers prepared ahead of use are host copies: a tight host stops preparing them.
            if (!preset.Ahead) e["LARP_BUFFER_AHEAD"] = "0";
            return e;
        }
    }
}
