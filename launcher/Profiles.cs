// Performance profiles for the launcher: which GPU is present, which profile suits it,
// and what each profile writes into the layer's settings.ini and options.ini.
// Each gaming Radeon card in RDNA 2, 3 and 4 has its own authored row: output size,
// upscaler step, texture level, quality ladder, ray-tracing step and streaming
// budget. The values are sizing decisions from each card's memory and class, not
// benchmarks of this game.
// C# 5 only.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32;

namespace Larp
{
    public enum Tier { Potato = 0, Low = 1, Mid = 2, High = 3, Ultra = 4 }

    public sealed class Gpu
    {
        public string Name = "";
        public double VramGb; // 0 when Windows does not say
        public override string ToString()
        {
            return VramGb > 0 ? Name + " (" + VramGb.ToString("0", CultureInfo.InvariantCulture) + " GB)" : Name;
        }
    }

    // One gaming card. Authored values are the profile; the rest is derived.
    public sealed class Card
    {
        public string Model = "";   // after "RX ", e.g. "6700 XT"
        public int Gen;             // 2, 3 or 4
        public Tier Tier;
        public double VramGb;
        public int Cu;              // compute units, for display only
        public bool Mobile;
        public string Resolution = "1920x1080";
        public string Upscaler = "balanced";   // FSR render step
        public string TextureDetail = "full";  // title's own texture detail row
        public string TextureQuality = "high"; // texture_quality and the per-class caps
        public string Quality = "high";        // the general per-pixel ladder
        public int Rt;                          // 0..3 ray-tracing step
        public string Grass = "0.75";
        public string Lod = "0.75";
        public int StreamMb = 4000;             // title's streamed pool
        public int KeptMipsMb;                  // estimated unused-texture cache
        public int ShaderHeapMb;                // NVIDIA shader heap the row asks for, 0 elsewhere
        public string Label { get { return Model.StartsWith("RTX ", StringComparison.Ordinal) ? Model : "RX " + Model + (Mobile ? " (mobile)" : ""); } }
    }

    public static class Profiles
    {
        public const string Revision = "nvidia-1.1";
        // The dedicated 8 GB VRAM / 16 GB RAM profile for RDNA 2, 3 and 4.
        public const string Rdna8 = "rdna8";

        // The authoring table. Column order:
        // model, gen, tier, vram, CU, mobile, resolution, upscaler, texture detail,
        // texture quality, quality, RT step, grass LOD, object LOD, stream MiB.
        static readonly Card[] Table = Build();

        static Card[] Build()
        {
            var c = new List<Card>();
            // Conservative starting points, not measured performance. Use the
            // smaller shipping memory variant where the name is ambiguous.
            Rtx(c, 30, Tier.Low, 6, "3050");
            Rtx(c, 30, Tier.Low, 8, "3060", "3060 TI", "3070", "3070 TI");
            Rtx(c, 30, Tier.High, 10, "3080");
            Rtx(c, 30, Tier.High, 12, "3080 TI");
            Rtx(c, 30, Tier.High, 24, "3090", "3090 TI");
            Rtx(c, 40, Tier.Low, 8, "4060", "4060 TI");
            Rtx(c, 40, Tier.Mid, 12, "4070", "4070 SUPER", "4070 TI");
            Rtx(c, 40, Tier.High, 16, "4070 TI SUPER", "4080", "4080 SUPER");
            Rtx(c, 40, Tier.Ultra, 24, "4090");
            Rtx(c, 50, Tier.Low, 8, "5050", "5060", "5060 TI");
            Rtx(c, 50, Tier.Mid, 12, "5070");
            Rtx(c, 50, Tier.High, 16, "5070 TI", "5080");
            Rtx(c, 50, Tier.Ultra, 32, "5090");
            Rtx(c, 40, Tier.High, 24, "4090 D");
            Rtx(c, 50, Tier.High, 24, "5090 D", "5090 D V2");
            Rtx(c, 30, Tier.Potato, 4, "3050 LAPTOP", "3050 TI LAPTOP");
            Rtx(c, 30, Tier.Low, 6, "3060 LAPTOP");
            Rtx(c, 30, Tier.Low, 8, "3070 LAPTOP", "3070 TI LAPTOP", "3080 LAPTOP");
            Rtx(c, 30, Tier.Mid, 16, "3080 TI LAPTOP");
            Rtx(c, 40, Tier.Low, 6, "4050 LAPTOP");
            Rtx(c, 40, Tier.Low, 8, "4060 LAPTOP", "4070 LAPTOP");
            Rtx(c, 40, Tier.Mid, 12, "4080 LAPTOP");
            Rtx(c, 40, Tier.High, 16, "4090 LAPTOP");
            Rtx(c, 50, Tier.Low, 8, "5050 LAPTOP", "5060 LAPTOP", "5070 LAPTOP");
            Rtx(c, 50, Tier.Mid, 12, "5070 TI LAPTOP");
            Rtx(c, 50, Tier.High, 16, "5080 LAPTOP");
            Rtx(c, 50, Tier.High, 24, "5090 LAPTOP");

            // ---- RDNA 2: Navi 24 and 23 entry cards ----
            Add(c, "6400", 2, Tier.Potato, 4, 12, false, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6500 XT", 2, Tier.Potato, 4, 16, false, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6300M", 2, Tier.Potato, 4, 12, true, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6450M", 2, Tier.Potato, 4, 12, true, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6500M", 2, Tier.Potato, 4, 16, true, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6550M", 2, Tier.Potato, 4, 16, true, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);

            // ---- RDNA 2: 8 GB mainline ----
            Add(c, "6600", 2, Tier.Low, 8, 28, false, "1920x1080", "performance", "1 level down", "medium", "low", 0, "0.5", "0.5", 3000);
            Add(c, "6600 XT", 2, Tier.Low, 8, 32, false, "1920x1080", "performance", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "6650 XT", 2, Tier.Low, 8, 32, false, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "6600M", 2, Tier.Low, 8, 28, true, "1920x1080", "performance", "1 level down", "medium", "low", 0, "0.5", "0.5", 3000);
            Add(c, "6650M", 2, Tier.Low, 8, 32, true, "1920x1080", "performance", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "6650M XT", 2, Tier.Low, 8, 32, true, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "6600S", 2, Tier.Potato, 4, 28, true, "1280x720", "performance", "2 levels down", "low", "low", 0, "0.25", "0.25", 2000);
            Add(c, "6700S", 2, Tier.Low, 8, 28, true, "1920x1080", "performance", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "6800S", 2, Tier.Low, 8, 32, true, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);

            // ---- RDNA 2: 10 and 12 GB ----
            Add(c, "6700", 2, Tier.Mid, 10, 36, false, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.75", "0.75", 3500);
            Add(c, "6700 XT", 2, Tier.Mid, 12, 40, false, "2560x1440", "performance", "1 level down", "high", "medium", 1, "0.75", "0.75", 4000);
            Add(c, "6750 XT", 2, Tier.Mid, 12, 40, false, "2560x1440", "balanced", "1 level down", "high", "medium", 1, "0.75", "0.75", 4000);
            Add(c, "6750 GRE", 2, Tier.Mid, 10, 36, false, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.75", "0.75", 3500);
            Add(c, "6700M", 2, Tier.Mid, 10, 36, true, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.75", "0.75", 3500);
            Add(c, "6800M", 2, Tier.Mid, 12, 40, true, "1920x1080", "balanced", "1 level down", "high", "medium", 1, "0.75", "0.75", 4000);
            Add(c, "6850M XT", 2, Tier.Mid, 12, 40, true, "1920x1080", "balanced", "1 level down", "high", "medium", 1, "0.75", "0.75", 4000);

            // ---- RDNA 2: 16 GB ----
            Add(c, "6800", 2, Tier.High, 16, 60, false, "2560x1440", "balanced", "full", "high", "high", 2, "1", "1", 5000);
            Add(c, "6800 XT", 2, Tier.High, 16, 72, false, "2560x1440", "quality", "full", "high", "high", 2, "1", "1", 5000);
            Add(c, "6900 XT", 2, Tier.High, 16, 80, false, "2560x1440", "quality", "full", "ultra", "high", 2, "1", "1", 5000);
            Add(c, "6950 XT", 2, Tier.High, 16, 80, false, "2560x1440", "quality", "full", "ultra", "high", 2, "1", "1", 5000);

            // ---- RDNA 3 ----
            Add(c, "7600", 3, Tier.Low, 8, 32, false, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "7600 XT", 3, Tier.Mid, 16, 32, false, "2560x1440", "balanced", "full", "high", "high", 2, "0.75", "0.75", 5000);
            Add(c, "7700 XT", 3, Tier.Mid, 12, 54, false, "2560x1440", "balanced", "full", "high", "high", 2, "0.75", "0.75", 4000);
            Add(c, "7800 XT", 3, Tier.High, 16, 60, false, "2560x1440", "quality", "full", "high", "high", 2, "1", "1", 5000);
            Add(c, "7900 GRE", 3, Tier.High, 16, 80, false, "2560x1440", "quality", "full", "ultra", "high", 3, "1", "1", 5000);
            Add(c, "7900 XT", 3, Tier.Ultra, 20, 84, false, "3840x2160", "performance", "full", "ultra", "ultra", 3, "1.5", "1.5", 6000);
            Add(c, "7900 XTX", 3, Tier.Ultra, 24, 96, false, "3840x2160", "quality", "full", "ultra", "ultra", 3, "1.5", "1.5", 6000);
            Add(c, "7600S", 3, Tier.Low, 8, 28, true, "1920x1080", "performance", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "7600M", 3, Tier.Low, 8, 28, true, "1920x1080", "performance", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "7600M XT", 3, Tier.Low, 8, 32, true, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "7700S", 3, Tier.Low, 8, 32, true, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "7900M", 3, Tier.High, 16, 72, true, "2560x1440", "balanced", "full", "high", "high", 2, "1", "1", 5000);

            // ---- RDNA 4 ----
            Add(c, "9050", 4, Tier.Low, 8, 16, false, "1920x1080", "performance", "1 level down", "low", "low", 0, "0.5", "0.5", 3000);
            Add(c, "9060", 4, Tier.Low, 8, 28, false, "1920x1080", "balanced", "1 level down", "medium", "medium", 1, "0.5", "0.5", 3000);
            Add(c, "9060 XT", 4, Tier.Mid, 16, 32, false, "2560x1440", "balanced", "full", "high", "high", 2, "0.75", "0.75", 5000);
            Add(c, "9070 GRE", 4, Tier.Mid, 12, 48, false, "2560x1440", "balanced", "full", "high", "high", 2, "0.75", "0.75", 4000);
            Add(c, "9070", 4, Tier.Ultra, 16, 56, false, "3840x2160", "performance", "full", "ultra", "ultra", 3, "1.5", "1.5", 6000);
            Add(c, "9070 XT", 4, Tier.Ultra, 16, 64, false, "3840x2160", "quality", "full", "ultra", "ultra", 3, "1.5", "1.5", 6000);

            // Newest and strongest first is not needed: the lookup is by name.
            return c.ToArray();
        }

        static void Rtx(List<Card> list, int gen, Tier tier, int vram, params string[] models)
        {
            int stream = vram <= 4 ? 2000 : vram <= 8 ? 3000 : vram <= 12 ? 4000 : 5000;
            foreach (string model in models)
            {
                Card row = Ladder(tier);
                string res = tier == Tier.Potato ? "1280x720" : tier <= Tier.Low ? "1920x1080" : "2560x1440";
                Add(list, "RTX " + model, gen, tier, vram, 0, model.EndsWith(" LAPTOP", StringComparison.Ordinal),
                    res, row.Upscaler, vram <= 4 ? "2 levels down" : vram <= 8 ? "1 level down" : "full",
                    row.TextureQuality, row.Quality, row.Rt, row.Grass, row.Lod, stream);
            }
        }

        static void Add(List<Card> list, string model, int gen, Tier tier, double vram, int cu, bool mobile,
            string res, string up, string texDetail, string texQuality, string quality, int rt,
            string grass, string lod, int stream)
        {
            var card = new Card();
            card.Model = model; card.Gen = gen; card.Tier = tier; card.VramGb = vram; card.Cu = cu; card.Mobile = mobile;
            card.Resolution = res; card.Upscaler = up; card.TextureDetail = texDetail; card.TextureQuality = texQuality;
            card.Quality = quality; card.Rt = rt; card.Grass = grass; card.Lod = lod; card.StreamMb = stream;
            // Initial estimates from the card row, not measured per-model results.
            card.KeptMipsMb = vram <= 4 ? 128 : vram <= 8 ? 256 : vram <= 12 ? 384 : 512;
            // NVIDIA's driver keeps the compiled code of every pipeline in a shader heap of
            // 512 MiB. The boat scene's pipelines fill it and the device is removed
            // (0x887A0005); 1024 MiB is the documented step on an 8 GB card, 2048 above.
            card.ShaderHeapMb = model.StartsWith("RTX ", StringComparison.Ordinal) ? (vram <= 8 ? 1024 : 2048) : 0;
            list.Add(card);
        }

        static Dictionary<string, Card> byModel;
        static Dictionary<string, Card> ByModel()
        {
            if (byModel != null) return byModel;
            var map = new Dictionary<string, Card>(StringComparer.OrdinalIgnoreCase);
            foreach (Card card in Table) map[card.Model] = card;
            byModel = map;
            return map;
        }

        // The card in the authoring table, or null when the GPU is not one of ours.
        public static Card CardFor(Gpu gpu)
        {
            if (gpu == null) return null;
            Card card;
            return ByModel().TryGetValue(Model(gpu.Name), out card) ? card : null;
        }

        // A lower-memory board variant must not inherit the larger board's cache estimate, and
        // the cache itself lives in host memory: the installed memory has the last word.
        public static int KeptMipsFor(Gpu gpu, Ram ram)
        {
            Card card = CardFor(gpu);
            if (card == null) return 0;
            int mips = card.KeptMipsMb;
            if (gpu.VramGb > 0 && gpu.VramGb < card.VramGb)
            {
                int measured = gpu.VramGb <= 4 ? 128 : gpu.VramGb <= 8 ? 256 : gpu.VramGb <= 12 ? 384 : 512;
                mips = Math.Min(card.KeptMipsMb, measured);
            }
            if (ram != null) mips = Math.Min(mips, Rams.PresetFor(ram).MipsMb);
            return mips;
        }

        public static int KeptMipsFor(Gpu gpu) { return KeptMipsFor(gpu, null); }

        public static string Model(string name)
        {
            Match rtx = Regex.Match(name ?? "", @"\bRTX\s*([345]\d{3})(?:\s+(TI(?:\s+SUPER)?|SUPER|D(?:\s+V2)?))?\b", RegexOptions.IgnoreCase);
            if (rtx.Success)
            {
                string suffix = rtx.Groups[2].Success ? " " + Regex.Replace(rtx.Groups[2].Value.ToUpperInvariant(), @"\s+", " ") : "";
                bool mobile = Regex.IsMatch(name, @"\b(Laptop|Mobile|Max[- ]Q)\b", RegexOptions.IgnoreCase);
                return "RTX " + rtx.Groups[1].Value + suffix + (mobile ? " LAPTOP" : "");
            }
            Match m = Regex.Match(name ?? "", @"\bRX\s*([679]\d{3})(M\s+XT\b|M\b|S\b|\s+XTX\b|\s+XT\b|\s+GRE\b)?", RegexOptions.IgnoreCase);
            if (!m.Success) return "";
            return Regex.Replace(m.Groups[1].Value + m.Groups[2].Value.ToUpperInvariant(), @"\s+", " ");
        }

        // Video memory limits the tier whatever the chip: textures and targets must fit.
        static Tier VramLimit(double gb)
        {
            if (gb <= 0) return Tier.Ultra;
            if (gb < 5.5) return Tier.Potato;
            if (gb < 9.5) return Tier.Low;
            if (gb < 11.5) return Tier.Mid;
            if (gb < 15.5) return Tier.High;
            return Tier.Ultra;
        }

        public static Tier Recommend(Gpu gpu)
        {
            if (gpu == null) return Tier.Low;
            Card card = CardFor(gpu);
            Tier byChip;
            if (card != null) byChip = card.Tier;
            else
            {
                // Not in the table: integrated graphics is Potato; anything else is held to Mid.
                if (Regex.IsMatch(gpu.Name, @"Radeon(\(TM\))? (\d{3}M )?Graphics|Vega|UHD|Iris", RegexOptions.IgnoreCase)) return Tier.Potato;
                byChip = gpu.VramGb > 0 ? Tier.Mid : Tier.Low;
            }
            Tier limit = VramLimit(gpu.VramGb);
            return byChip < limit ? byChip : limit;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct DISPLAY_DEVICE
        {
            public int cb;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
            public int StateFlags;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
        }

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        static extern bool EnumDisplayDevices(string device, uint index, ref DISPLAY_DEVICE info, uint flags);

        // The cards present now, with the memory their drivers record. Null if none is found.
        public static Gpu Detect()
        {
            var present = new List<string>();
            for (uint i = 0; i < 64; i++)
            {
                var d = new DISPLAY_DEVICE();
                d.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
                if (!EnumDisplayDevices(null, i, ref d, 0)) break;
                if (!present.Contains(d.DeviceString)) present.Add(d.DeviceString);
            }

            Gpu best = null;
            foreach (string name in present)
            {
                var gpu = new Gpu();
                gpu.Name = name;
                gpu.VramGb = Memory(name);
                if (best == null || gpu.VramGb > best.VramGb) best = gpu;
            }
            return best;
        }

        static double Memory(string name)
        {
            const string path = @"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
            long most = 0;
            try
            {
                using (RegistryKey root = Registry.LocalMachine.OpenSubKey(path))
                {
                    if (root == null) return 0;
                    foreach (string sub in root.GetSubKeyNames())
                    {
                        if (!Regex.IsMatch(sub, @"^\d{4}$")) continue;
                        using (RegistryKey k = root.OpenSubKey(sub))
                        {
                            if (k == null || !name.Equals(k.GetValue("DriverDesc") as string, StringComparison.OrdinalIgnoreCase)) continue;
                            object size = k.GetValue("HardwareInformation.qwMemorySize");
                            if (size is long) most = Math.Max(most, (long)size);
                        }
                    }
                }
            }
            catch (System.Security.SecurityException) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return most / (double)(1L << 30);
        }

        // Installed physical memory in GB, 0 when Windows does not say.
        [StructLayout(LayoutKind.Sequential)]
        struct MEMORYSTATUSEX
        {
            public uint dwLength;
            public uint dwMemoryLoad;
            public ulong ullTotalPhys;
            public ulong ullAvailPhys;
            public ulong ullTotalPageFile;
            public ulong ullAvailPageFile;
            public ulong ullTotalVirtual;
            public ulong ullAvailVirtual;
            public ulong ullAvailExtendedVirtual;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX buffer);

        public static double RamGb()
        {
            try
            {
                var m = new MEMORYSTATUSEX();
                m.dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX));
                if (!GlobalMemoryStatusEx(ref m)) return 0;
                return m.ullTotalPhys / (double)(1L << 30);
            }
            catch (EntryPointNotFoundException) { return 0; }
        }

        public static string FrameRate(Tier tier)
        {
            if (tier == Tier.Ultra) return "60";
            if (tier == Tier.High) return "40";
            return "30";
        }

        public static Tier SelectedTier(string choice, Gpu gpu)
        {
            Tier tier;
            return Enum.TryParse(choice, true, out tier) && Enum.IsDefined(typeof(Tier), tier)
                ? tier : Recommend(gpu);
        }

        public static bool IsNvidia(Gpu gpu)
        {
            return gpu != null && Regex.IsMatch(gpu.Name ?? "", @"\b(NVIDIA|GeForce|RTX)\b", RegexOptions.IgnoreCase);
        }

        public static bool IsAmd(Gpu gpu)
        {
            return gpu != null && !IsNvidia(gpu) && Regex.IsMatch(gpu.Name ?? "", @"\b(Radeon|AMD)\b", RegexOptions.IgnoreCase);
        }

        // The driver's shader heap this machine's profile asks for, MiB; 0 on a card whose
        // driver has none. A card not in the table is sized by its memory the same way.
        public static int ShaderHeapFor(Gpu gpu)
        {
            if (!IsNvidia(gpu)) return 0;
            Card card = CardFor(gpu);
            if (card != null && card.ShaderHeapMb > 0) return card.ShaderHeapMb;
            double vram = gpu.VramGb > 0 ? gpu.VramGb : 8;
            return vram <= 8 ? 1024 : 2048;
        }

        // The heap `larp.exe nv-profile` reports for larp.exe itself, read from its own line:
        // `larp.exe: profile "Larp (shader heap)", shader heap 2048 MiB (0x80000000)` or
        // `larp.exe: in no profile, shader heap not set (the driver's 512 MiB)`. The first line
        // is larp.exe's; the title's executable may follow it. 0 is the driver's 512 MiB
        // default, -1 a report that names neither (no NVIDIA driver, or an older runtime).
        public static int HeapFromReport(string text)
        {
            if (text == null) return -1;
            int at = text.IndexOf("shader heap", StringComparison.OrdinalIgnoreCase);
            if (at < 0) return -1;
            string rest = text.Substring(at + "shader heap".Length);
            // Only the line that holds the figure: the title's executable is reported after
            // larp.exe's and may say its own heap is not set.
            int line = rest.IndexOfAny(new char[] { '\r', '\n' });
            if (line >= 0) rest = rest.Substring(0, line);
            if (rest.IndexOf("not set", StringComparison.OrdinalIgnoreCase) >= 0) return 0;
            Match m = Regex.Match(rest, @"(\d{2,5})\s*MiB");
            int mb;
            return m.Success && int.TryParse(m.Groups[1].Value, out mb) ? mb : -1;
        }

        public static bool IsRdna8(string choice)
        {
            return string.Equals(choice, Rdna8, StringComparison.OrdinalIgnoreCase);
        }

        static Gpu cached;
        public static Gpu Detected()
        {
            if (cached == null) cached = Detect();
            return cached;
        }

        public static string ProfileMark(string choice, Gpu gpu, string root)
        {
            Tier tier = SelectedTier(choice, gpu);
            return Revision + "|" + choice + "|" + tier + "|" + (gpu == null ? "" : gpu.ToString()) + "|" + root;
        }

        static string Pick(Tier t, params string[] byTier) { return byTier[(int)t]; }

        static int QualityIndex(string quality)
        {
            if (quality == "ultra") return 3;
            if (quality == "high") return 2;
            if (quality == "medium") return 1;
            return 0;
        }

        static string StepDown(string resolution)
        {
            if (resolution == "3840x2160") return "2560x1440";
            if (resolution == "2560x1440") return "1920x1080";
            if (resolution == "1920x1080") return "1664x936";
            return "1280x720";
        }

        // The authored row, adjusted for the card actually present (a 9060 XT may be the 8 GB
        // board) and for the connected screen.
        public static Dictionary<string, string> SettingsFor(string choice, Tier tier, Gpu gpu, int screenHeight)
        {
            return SettingsFor(choice, tier, gpu, null, null, screenHeight);
        }

        // The card's row sets the look; the processor's class and the installed memory hold back
        // only what they must pay for (`FitCpu`, `Rams.Fit`). Lighting, shadows and global
        // illumination are never part of that: they stay where the row put them.
        public static Dictionary<string, string> SettingsFor(string choice, Tier tier, Gpu gpu, Cpu cpu, Ram ram, int screenHeight)
        {
            // Hand-picked tiers keep the tier ladder; the automatic profile is the
            // detected card's row.
            bool automatic = choice == "auto" || IsRdna8(choice);
            Card card = automatic ? CardFor(gpu) : null;
            Dictionary<string, string> s;
            if (card == null || (card.Model.StartsWith("RTX ", StringComparison.Ordinal) && tier < card.Tier))
            {
                s = Settings(tier, gpu, screenHeight);
            }
            else
            {
                string resolution = card.Resolution;
                // A board sold with less memory than the row assumes steps down.
                bool lowVram = gpu != null && gpu.VramGb > 0 && gpu.VramGb < card.VramGb - 3;
                if (lowVram) resolution = StepDown(resolution);
                if (resolution == "3840x2160" && screenHeight < 2160) resolution = StepDown(resolution);
                if (resolution == "2560x1440" && screenHeight < 1440) resolution = StepDown(resolution);
                if (resolution == "1920x1080" && screenHeight < 1080) resolution = StepDown(resolution);

                s = CardSettings(card, resolution, gpu);
                if (lowVram)
                {
                    s["texture_detail"] = Coarser(s["texture_detail"]);
                    foreach (string key in TextureKeys) s[key] = Coarser(s[key]);
                }
            }
            FitCpu(s, cpu);
            Rams.Fit(s, ram);
            return DisplayDefaults(s);
        }

        static Dictionary<string, string> DisplayDefaults(Dictionary<string, string> settings)
        {
            settings["hdr"] = "off";
            settings["aspect"] = "stretch";
            return settings;
        }

        // Global illumination's floor: the title's low step makes the sun's shadows flicker
        // (the sky probe's updates and the shadow cascades drift out of step).
        static string Illuminate(string quality)
        {
            return quality == "low" ? "medium" : quality;
        }

        public static string Coarser(string value)
        {
            if (value == "full") return "1 level down";
            if (value == "1 level down") return "2 levels down";
            if (value == "ultra") return "high";
            if (value == "high") return "medium";
            if (value == "medium") return "low";
            return value;
        }

        // Every texture cap a row writes, in the two vocabularies the title uses for them.
        public static readonly string[] TextureKeys = {
            "texture_quality", "texture_streaming_quality", "ped_max_texture_quality", "ped_prop_max_texture_quality",
            "vehicle_max_texture_quality", "weapon_max_texture_quality", "hair_gpu_memory_budget" };

        // The lower of two authored numbers (`0.75` and `1` compare as numbers, not as text).
        public static string Lower(string value, string cap)
        {
            double a, b;
            if (value != null && cap != null
                && double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out a)
                && double.TryParse(cap, NumberStyles.Float, CultureInfo.InvariantCulture, out b))
                return a <= b ? value : cap;
            return value;
        }

        // The lower of two steps of the low/medium/high/ultra ladder.
        public static string LowerQuality(string value, string cap)
        {
            string[] levels = { "low", "medium", "high", "ultra" };
            int a = Array.IndexOf(levels, value);
            int b = Array.IndexOf(levels, cap);
            if (a < 0 || b < 0) return value;
            return a <= b ? value : cap;
        }

        // 0 for four cores, 1 for six, 2 for eight, 3 for twelve and more. A part Windows
        // does not describe is given the middle: the row's own values stand.
        public static int CpuStep(Cpu cpu)
        {
            if (cpu == null || cpu.Cores <= 0) return 2;
            if (cpu.Cores <= 4) return 0;
            if (cpu.Cores <= 6) return 1;
            if (cpu.Cores <= 8) return 2;
            return 3;
        }

        // What the processor pays for every frame: the geometry and the entities it loads,
        // sorts and culls, the texture upgrades it issues, and the streaming that feeds them.
        // The card's row decides the look; these keys are held to what the cores keep up with,
        // so a strong card on a small processor keeps its lighting and loses distance instead.
        public static void FitCpu(Dictionary<string, string> s, Cpu cpu)
        {
            if (cpu == null) return;
            int step = CpuStep(cpu);
            string[] lod = { "0.5", "0.75", "1.5", "2" };
            string[] grass = { "0.5", "0.75", "1", "1.5" };
            string[] imposter = { "medium", "high", "high", "ultra" };
            string[] streaming = { "medium", "high", "high", "ultra" };
            string[] upgrades = { "5", "10", "10", "20" };
            string[] vehicles = { "2", "4", "4", "8" };
            Hold(s, "lod_scale", lod[step]);
            Hold(s, "grass_lod", grass[step]);
            Hold(s, "imposter_quality", imposter[step]);
            Hold(s, "texture_streaming_quality", streaming[step]);
            Hold(s, "max_tex_upgrades_per_frame", upgrades[step]);
            Hold(s, "vehicle_hd_count", vehicles[step]);
            // Twelve cores or more finish a pipeline in the frame it is first drawn; fewer skip
            // that draw (`smooth`) and keep the frame time.
            s["shader_compile"] = step >= 3 ? "complete" : "smooth";
        }

        // The key's value held to the cap, in whichever vocabulary the key uses.
        static void Hold(Dictionary<string, string> s, string key, string cap)
        {
            string value;
            if (!s.TryGetValue(key, out value)) return;
            s[key] = value == "low" || value == "medium" || value == "high" || value == "ultra"
                ? LowerQuality(value, cap) : Lower(value, cap);
        }

        // Full setting set from an authored row.
        static Dictionary<string, string> CardSettings(Card card, string resolution, Gpu gpu)
        {
            int q = QualityIndex(card.Quality);
            var s = new Dictionary<string, string>();
            s["resolution"] = resolution;
            s["frame_rate"] = "30";
            s["upscaler"] = "fsr";
            s["upscaler_mode"] = card.Upscaler;
            s["upscaler_sharpening"] = q >= 2 ? "0.3" : "0.2";
            s["hud_placement"] = "centered";
            s["hud_scale"] = "100%";
            s["exposure"] = "0.0";
            s["frame_generation"] = "off";
            s["frame_generator"] = "fsr";
            bool nvidia = IsNvidia(gpu);
            bool amd = IsAmd(gpu);
            s["antilag2"] = amd ? "on" : "off";
            if (nvidia)
            {
                // DLSS where the adapter has it; the runtime still falls back
                // when the model folder or the card cannot take it.
                s["upscaler"] = "dlss";
                s["frame_generator"] = "dlss";
                s["reflex"] = "on";
                s["frame_generation"] = "off";
            }
            s["texture_detail"] = card.TextureDetail;
            s["scaling_mode"] = "1/1";
            s["taa"] = q >= 2 ? "2" : "1";
            s["motion_blur"] = "off";
            s["motion_blur_limit"] = "8";
            s["motion_blur_scale"] = "0.5";
            s["gamma"] = "15";
            s["sync_interval"] = "1";
            s["desired_fps"] = "30";

            string[] levels = { "low", "medium", "high", "ultra" };
            string quality = levels[q];

            s["directional_shadow_quality"] = levels[Math.Min(3, q)];
            // Global illumination: never below medium. At low the sky probe's updates and the
            // title's shadow cascades drift out of step and the sun's shadows flicker.
            s["global_illumination_quality"] = levels[Math.Max(1, q - 1)];
            s["graphics_quality_preset"] = q.ToString(CultureInfo.InvariantCulture);
            s["lighting_quality"] = levels[Math.Min(3, q)];
            s["local_shadow_quality"] = levels[Math.Min(3, q)];
            s["mirror_quality"] = levels[Math.Max(0, q - 1)];
            s["particle_quality"] = levels[Math.Min(3, q)];
            s["reflection_quality"] = levels[Math.Max(0, q - 1)];
            s["subsurface_scatter_quality"] = levels[Math.Max(0, q - 1)];
            s["tessellation"] = levels[Math.Min(3, q)];
            s["volumetrics_quality"] = levels[Math.Max(0, q - 1)];
            s["volumetrics_lighting_quality"] = levels[Math.Max(0, q - 1)];
            s["volumetrics_raymarch_resolution_unclamped"] = q >= 3 ? "on" : "off";
            s["alpha_transmission"] = levels[Math.Max(0, q - 1)];
            s["decal_quality"] = levels[Math.Min(3, q)];
            s["deepsurface_quality"] = levels[Math.Max(0, q - 1)];
            // #340: screen-space sun shadows off and soft shadows low on a card
            // whose memory is tight clears the shadow acne the traced path adds.
            bool tight = (gpu != null && gpu.VramGb > 0 ? gpu.VramGb : card.VramGb) < 10;
            s["directional_screen_space_shadow_quality"] = tight ? "0" : q.ToString(CultureInfo.InvariantCulture);
            s["world_height_shadow_quality"] = q.ToString(CultureInfo.InvariantCulture);
            s["shadow_alpha_shadow_quality"] = levels[Math.Max(0, q - 1)];
            s["shadow_alpha_tinted_shadows"] = q >= 3 ? "on" : "off";
            s["shadow_grass_shadows"] = levels[Math.Max(0, q - 1)];
            s["shadow_long_shadows"] = q >= 1 ? "on" : "off";
            s["shadow_particle_shadows"] = q >= 3 ? "on" : "off";
            s["shadow_soft_shadows"] = tight ? "low" : levels[Math.Max(0, Math.Min(3, q))];

            // Ray tracing: the authored step, capped by generation. RDNA 2 traces
            // rays far more slowly than 3 and 4, and never gets the top step.
            int rt = card.Rt;
            if (card.Gen == 2) rt = Math.Min(2, rt);
            if (card.Gen == 3) rt = Math.Min(3, rt);
            if (gpu != null && gpu.VramGb > 0 && gpu.VramGb < 8) rt = Math.Min(1, rt);
            s["bvh_quality"] = levels[rt];
            // Ray-traced sun and local shadows stay at the title's own value: any
            // explicit step makes blocky squares around lights (#903) and stepped
            // shadow-map edges (#843) on RDNA, and only `default` clears them.
            s["rt_local_shadows"] = "default";
            s["rt_directional_shadows"] = "default";
            s["rt_dynamic_shadows"] = rt >= 3 ? "on" : "off";
            s["rt_lod_light_shadows"] = rt >= 3 ? "on" : rt >= 2 ? "default" : "off";

            // Textures: the authored class fills every per-class cap.
            foreach (string key in new[] {
                "texture_quality", "texture_streaming_quality", "ped_max_texture_quality", "ped_prop_max_texture_quality",
                "vehicle_max_texture_quality", "weapon_max_texture_quality" })
                s[key] = card.TextureQuality;
            s["hair_gpu_memory_budget"] = card.TextureQuality;
            s["hair_simulation_quality"] = levels[Math.Max(0, q - 1)];
            s["fur_display_quality"] = levels[Math.Max(0, q - 1)];
            s["pom_quality"] = levels[Math.Max(0, q - 1)];
            s["manual_mip_bias"] = "0";
            s["lod_scale"] = card.Lod;
            s["grass_lod"] = card.Grass;
            s["small_cull_threshold"] = PickSmallCull(q);
            s["max_tex_upgrades_per_frame"] = PickUpgrades(q);
            s["decoration_resolution_shift"] = q >= 3 ? "0" : "1";
            s["lens_flares_screen_res_div_exponent"] = q >= 3 ? "0" : "1";

            // Distance scales follow texture class and memory: tighter at 8 GB.
            s["tex_lod_scale_global"] = tight ? "0.75" : "1";
            s["tex_lod_scale_mat_high"] = tight ? "0.25" : "0.5";
            s["tex_lod_scale_mat_med"] = tight ? "0.5" : "0.75";
            s["tex_lod_scale_mat_low"] = tight ? "0.75" : "1";
            s["tex_lod_scale_buildings"] = tight ? "0.75" : "1";
            s["tex_lod_scale_objects"] = tight ? "0.75" : "1";
            s["tex_lod_scale_hd"] = tight ? "0.5" : "1";
            s["tex_lod_scale_orphan_hd"] = tight ? "0.5" : "1";
            s["tex_lod_scale_lod"] = tight ? "1.5" : "2";
            s["tex_lod_scale_slod1"] = tight ? "3" : "4";
            s["tex_lod_scale_slod2"] = tight ? "8" : "12";
            s["tex_lod_scale_slod3"] = tight ? "16" : "24";
            s["tex_lod_scale_slod4"] = tight ? "32" : "48";

            s["tree_quality"] = levels[Math.Min(3, q)];
            s["tree_tessellation_enabled"] = q >= 2 ? "on" : "off";
            s["imposter_quality"] = levels[Math.Max(0, q - 1)];
            s["timecycle_quality"] = levels[Math.Min(3, q)];
            s["vehicle_lod_bias"] = q >= 3 ? "0.5" : "0";
            s["vehicle_hd_count"] = PickVehicles(q);

            s["water_quality"] = levels[Math.Min(3, q)];
            s["water_lighting_quality"] = levels[Math.Max(0, q - 1)];
            s["water_reflection_res_x"] = PickWater(q, "256|512|1024|2048");
            s["water_reflection_res_y"] = PickWater(q, "128|256|512|1024");
            s["water_reflection_ssr"] = q >= 2 ? "on" : "off";
            s["water_simulation_quality"] = levels[Math.Max(0, q - 1)];
            s["water_surface_wave_sim_quality"] = levels[Math.Max(0, q - 1)];
            s["water_tessellation_quality"] = levels[Math.Max(0, q - 1)];

            s["async_compute_enabled"] = "on";
            s["transfer_queues_enabled"] = "on";
            s["damage_models_enabled"] = "on";
            s["ssro_sample_count"] = q >= 3 ? "8" : q >= 2 ? "4" : "2";
            s["sharpen_intensity"] = q >= 2 ? "0.5" : "0.25";
            s["map_msaa"] = q >= 2 ? "on" : "off";
            s["vrs_enabled"] = q >= 2 ? "off" : "on";
            return s;
        }

        static string PickSmallCull(int q) { return q >= 3 ? "2" : q >= 2 ? "1" : "0.5"; }
        static string PickUpgrades(int q) { return q >= 3 ? "20" : q >= 2 ? "10" : q >= 1 ? "5" : "2"; }
        static string PickVehicles(int q) { return q >= 3 ? "8" : q >= 2 ? "4" : "2"; }
        static string PickWater(int q, string values) { return values.Split('|')[q]; }

        // The tier ladder as an authored row, so a hand-picked tier writes every key an
        // authored card writes instead of a subset of them.
        static Card Ladder(Tier t)
        {
            var card = new Card();
            card.Model = t.ToString();
            card.Tier = t;
            card.Gen = 4;
            card.Cu = 16;
            card.Mobile = false;
            card.VramGb = double.Parse(Pick(t, "4", "8", "12", "16", "24"), CultureInfo.InvariantCulture);
            card.Rt = (int)Pick(t, "0", "0", "1", "2", "3")[0] - '0';
            card.Resolution = Pick(t, "1280x720", "1920x1080", "1920x1080", "2560x1440", "2560x1440");
            card.Upscaler = Pick(t, "performance", "performance", "balanced", "balanced", "quality");
            card.TextureDetail = Pick(t, "2 levels down", "1 level down", "full", "full", "full");
            card.TextureQuality = Pick(t, "low", "medium", "high", "high", "ultra");
            card.Quality = Pick(t, "low", "low", "medium", "high", "ultra");
            card.Grass = Pick(t, "0.25", "0.5", "0.75", "1", "1.5");
            card.Lod = Pick(t, "0.25", "0.5", "0.75", "1", "1.5");
            card.StreamMb = int.Parse(Pick(t, "2000", "3000", "4000", "5000", "6000"), CultureInfo.InvariantCulture);
            card.KeptMipsMb = card.VramGb <= 4 ? 128 : card.VramGb <= 8 ? 256 : card.VramGb <= 12 ? 384 : 512;
            return card;
        }

        // The generic tier ladder, for a card that is not in the table and for the hand-picked
        // Potato..Ultra entries: the same engine settings an authored row writes (`CardSettings`),
        // with the ladder's own steps where it has long had them.
        public static Dictionary<string, string> Settings(Tier t, Gpu gpu, int screenHeight)
        {
            Card row = Ladder(t);
            string resolution = row.Resolution;
            if (resolution == "2560x1440" && screenHeight < 1440) resolution = "1920x1080";
            var s = CardSettings(row, resolution, gpu);

            string quality = Pick(t, "low", "low", "medium", "high", "ultra");
            foreach (string key in new[] {
                "directional_shadow_quality", "local_shadow_quality", "global_illumination_quality", "lighting_quality",
                "particle_quality", "reflection_quality", "mirror_quality", "subsurface_scatter_quality", "tessellation",
                "volumetrics_quality", "volumetrics_lighting_quality", "water_quality", "water_lighting_quality",
                "water_simulation_quality", "water_surface_wave_sim_quality", "water_tessellation_quality",
                "alpha_transmission", "decal_quality", "deepsurface_quality", "fur_display_quality",
                "hair_simulation_quality", "pom_quality", "shadow_alpha_shadow_quality", "shadow_grass_shadows",
                 "tree_quality", "imposter_quality", "timecycle_quality" })
                s[key] = quality;
            // Global illumination: never below medium, as on every authored card row (at low the
            // sun's shadows flicker).
            s["global_illumination_quality"] = Illuminate(quality);
            s["shadow_soft_shadows"] = "low";

            foreach (string key in TextureKeys) s[key] = row.TextureQuality;

            // Ray tracing: the ladder's step, one lower on RX 6000.
            int rt = row.Rt;
            if (gpu != null && Model(gpu.Name).StartsWith("6", StringComparison.Ordinal)) rt = Math.Max(0, rt - 1);
            string[] levels = { "low", "medium", "high", "ultra" };
            s["bvh_quality"] = levels[rt];
            // Any explicit step for the traced shadow maps makes blocky squares around lights
            // (#903) and stepped edges (#843); `default` clears them.
            s["rt_local_shadows"] = "default";
            s["rt_directional_shadows"] = "default";
            s["rt_dynamic_shadows"] = rt >= 2 ? "on" : "default";
            s["rt_lod_light_shadows"] = rt >= 2 ? "on" : rt == 1 ? "default" : "off";
            s["map_msaa"] = Pick(t, "off", "off", "off", "on", "on");
            s["tree_tessellation_enabled"] = Pick(t, "off", "off", "off", "on", "on");
            s["vrs_enabled"] = Pick(t, "on", "on", "on", "off", "off");
            s["grass_lod"] = Pick(t, "0.25", "0.5", "0.75", "1", "1.5");
            s["directional_screen_space_shadow_quality"] = Pick(t, "0", "0", "1", "2", "3");
            s["shader_compile"] = "smooth";
            // Frame generation is the player's above the two lowest tiers; the ladder sets it
            // off there, where the cards it is meant for cannot hold a frame to double.
            s.Remove("frame_generation");
            s.Remove("frame_generator");
            s.Remove("xess_frame_generation");
            if (t == Tier.Potato || t == Tier.Low)
            {
                s["frame_generation"] = "off";
                s["xess_frame_generation"] = "off";
            }
            // The hand-picked ladder has never moved the frame rate: the player's own stays.
            s.Remove("frame_rate");
            s.Remove("desired_fps");
            return s;
        }

        // The launch variables the card, the processor and the memory agree on. Only switches this
        // runtime reads are set, and only where the machine's figures say more than the runtime's
        // own defaults do. Anything already in `env` is the player's and is left alone.
        public static Dictionary<string, string> Launch(Gpu gpu, Cpu cpu, Ram ram)
        {
            var e = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);

            // The kept mip cache is host memory: the card's figure, held to what is installed.
            int mips = KeptMipsFor(gpu, ram);
            if (mips > 0) e["LARP_KEPT_MIPS_MB"] = mips.ToString(CultureInfo.InvariantCulture);

            // A heap installed before the first frame: no upload heap is made while the first draw
            // is recorded. It takes no range (the heap starts free), so it costs no memory.
            e["LARP_HEAP_AHEAD"] = "1";

            // Texture drains read beside the submission lock. The runtime keeps three helpers at
            // most; the quarter of the logical processors its own rule asks for is more than three
            // on a part with more than twelve threads.
            int threads = cpu != null && cpu.Threads > 0 ? cpu.Threads : Environment.ProcessorCount;
            if (threads >= 24)
                e["LARP_TEXTURE_DRAIN_HELPERS"] = Math.Min(6, threads / 4).ToString(CultureInfo.InvariantCulture);
            return e;
        }

        // One line for the session log: what the setup was read as.
        public static string Describe(Gpu gpu, Cpu cpu, Ram ram)
        {
            Card card = CardFor(gpu);
            return "setup: " + (gpu == null ? "graphics adapter unknown"
                    : gpu.ToString() + (card == null ? "" : " -> row " + card.Model + ", " + card.Tier))
                + " / " + (cpu == null ? Environment.ProcessorCount + " threads" : cpu.Label)
                + " / " + (ram == null ? "memory unknown" : ram.ToString());
        }

        // Sets `key = value` lines, keeping every other line as it is.
        public static void WriteKeys(string file, Dictionary<string, string> values)
        {
            var lines = new List<string>();
            if (File.Exists(file)) lines.AddRange(File.ReadAllLines(file, Encoding.UTF8));
            var left = new Dictionary<string, string>(values);
            for (int i = 0; i < lines.Count; i++)
            {
                Match m = Regex.Match(lines[i], @"^\s*([A-Za-z0-9_]+)\s*=");
                string value;
                if (!m.Success || !values.TryGetValue(m.Groups[1].Value, out value)) continue;
                lines[i] = m.Groups[1].Value + " = " + value;
                left.Remove(m.Groups[1].Value);
            }
            foreach (KeyValuePair<string, string> p in left) lines.Add(p.Key + " = " + p.Value);
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            File.WriteAllLines(file, lines.ToArray(), new UTF8Encoding(false));
        }

        // Writes a profile into the package at `root` (larp\), after copying aside what it changes.
        public static void Apply(string root, string choice, Tier tier, Gpu gpu, int screenHeight)
        {
            Apply(root, choice, tier, gpu, null, null, screenHeight);
        }

        public static void Apply(string root, string choice, Tier tier, Gpu gpu, Cpu cpu, Ram ram, int screenHeight)
        {
            string settings = Path.Combine(root, @"data\7952987A\settings.ini");
            string options = Path.Combine(root, "options.ini");
            string stamp = ".before-profile-" + DateTime.Now.ToString("yyyyMMdd-HHmmss-fff");
            if (File.Exists(settings)) File.Copy(settings, settings + stamp);
            if (File.Exists(options)) File.Copy(options, options + stamp);
            Dictionary<string, string> profileSettings = SettingsFor(choice, tier, gpu, cpu, ram, screenHeight);
            // New display settings are defaults, not instructions to replace
            // choices saved by the player when a profile is applied again.
            if (File.Exists(settings))
                foreach (string line in File.ReadLines(settings))
                {
                    Match m = Regex.Match(line, @"^\s*(hdr|aspect)\s*=", RegexOptions.IgnoreCase);
                    if (m.Success) profileSettings.Remove(m.Groups[1].Value.ToLowerInvariant());
                }
            WriteKeys(settings, profileSettings);

            Card card = CardFor(gpu);
            var launch = new Dictionary<string, string>();
            launch["frame_rate"] = "30";
            if (card != null)
            {
                double vram = gpu != null && gpu.VramGb > 0 ? Math.Min(gpu.VramGb, card.VramGb) : card.VramGb;
                int cardBudget = (int)Math.Round((vram - 1.5) * 1024);
                if (cardBudget < 4096) cardBudget = 4096;
                int streamBudget = StreamBudgetFor(card, vram, ram);
                launch["stream_budget"] = streamBudget.ToString(CultureInfo.InvariantCulture);
                launch["card_budget"] = cardBudget.ToString(CultureInfo.InvariantCulture);
            }
            WriteKeys(options, launch);
        }

        // The title's pager refuses new streamed resources at this cap. The
        // RX 7600 / 16 GB run reached 3000 MiB and logged 655 refusals while
        // moving through the world. Give 8 GB cards with more than 8 GB system
        // RAM a modest additional working set; keep tighter machines bounded.
        static int StreamBudgetFor(Card card, double vram, Ram ram)
        {
            int budget = card.StreamMb;
            if (vram > 4 && vram <= 8 && ram != null && ram.Gb > 8)
                budget = Math.Max(budget, 3500);
            if (ram != null && ram.Gb > 0 && ram.Gb <= 8)
                budget = Math.Min(budget, 2500);
            else if (ram != null && ram.Gb > 8 && ram.Gb <= 16)
                budget = Math.Min(budget, 3500);
            return budget;
        }
    }
}
