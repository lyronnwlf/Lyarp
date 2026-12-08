// The processor mapping for the launcher: which Zen 2, 3, 4 or 5 part is present, what
// Windows says about it, and the launch preset its class is given. Each gaming Ryzen on
// those architectures has its own authored row: cores, threads, third-level cache, whether
// it carries stacked cache or a second, slower kind of core, and whether it is a laptop part.
// The launch values are sizing decisions from each part's cores and cache, not benchmarks of
// this game on those processors. The processor presets only set launch variables; they never
// write settings.ini, so they cannot lower a title setting (global illumination stays at the
// video-memory profile's step, never below medium: below it the sun's shadows flicker).
// C# 5 only.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using Microsoft.Win32;

namespace Larp
{
    // The processor present.
    public sealed class Cpu
    {
        public string Name = "";    // the processor's own string, as Windows reports it
        public string Model = "";   // the table's row: "Ryzen 7 9800X3D"
        public int Zen;              // 2, 3, 4 or 5; 0 when neither the row nor the name says
        public int Cores;            // 0 when Windows does not say
        public int Threads;
        public int L3Mb;             // third-level cache in total, 0 when not told
        public bool X3d;             // stacked third-level cache (X3D)
        public bool Hybrid;          // one fast kind of core and a slower one beside it (Zen 4c, Zen 5c)
        public bool Known;           // in the table below
        public string Class = "";   // Entry, Mainstream, Performance, High or Halo

        public string Label
        {
            get
            {
                string name = Model.Length > 0 ? Model : Name;
                List<string> parts = new List<string>();
                if (Cores > 0)
                    parts.Add(Cores.ToString(CultureInfo.InvariantCulture) + "C/" + Threads.ToString(CultureInfo.InvariantCulture) + "T");
                if (Zen > 0) parts.Add(Hybrid ? "Zen " + Zen.ToString(CultureInfo.InvariantCulture) + " + c" : "Zen " + Zen.ToString(CultureInfo.InvariantCulture));
                if (L3Mb > 0) parts.Add(L3Mb.ToString(CultureInfo.InvariantCulture) + " MB L3");
                return parts.Count > 0 ? name + " (" + string.Join(", ", parts.ToArray()) + ")" : name;
            }
        }

        public override string ToString() { return Label; }
    }

    // One class of processor and the launch preset it is given.
    public sealed class CpuPreset
    {
        public string Name = "";   // Entry, Mainstream, Performance, High, Halo
        public int Workers;         // pipeline compile workers (LARP_PRELOAD_THREADS)
        public int Storage;         // DirectStorage decompression workers, derived as the runtime does
        public int Hold;            // seconds the title may be held at its menu while pipelines are made
        public bool Ahead;          // buffers copied ahead of the draw that reads them
        public string Cores = "fast"; // fast, title or free (LARP_CORES)
    }

    public static class Cpus
    {
        // model | Zen | cores | threads | MB of third-level cache | flags
        // Flags: x stacked cache, m laptop part, h a second and slower kind of core beside the first.
        static readonly string[] Table =
        {
            // ---- Zen 2: Ryzen 3000 (Matisse) ----
            "Ryzen 3 3100|2|4|8|16|",
            "Ryzen 3 3300X|2|4|8|16|",
            "Ryzen 5 3500|2|6|6|16|",
            "Ryzen 5 3500X|2|6|6|32|",
            "Ryzen 5 3600|2|6|12|32|",
            "Ryzen 5 3600X|2|6|12|32|",
            "Ryzen 5 3600XT|2|6|12|32|",
            "Ryzen 7 3700X|2|8|16|32|",
            "Ryzen 7 3800X|2|8|16|32|",
            "Ryzen 7 3800XT|2|8|16|32|",
            "Ryzen 9 3900|2|12|24|64|",
            "Ryzen 9 3900X|2|12|24|64|",
            "Ryzen 9 3900XT|2|12|24|64|",
            "Ryzen 9 3950X|2|16|32|64|",
            // ---- Zen 2: Ryzen 4000G (Renoir on the desktop) and 4000U/H (Renoir on laptops), 7320U/7520U (Mendocino) ----
            "Ryzen 3 4100|2|4|8|4|",
            "Ryzen 3 4300G|2|4|8|4|",
            "Ryzen 5 4500|2|6|12|8|",
            "Ryzen 5 4600G|2|6|12|8|",
            "Ryzen 5 4650G|2|6|12|8|",
            "Ryzen 7 4700G|2|8|16|8|",
            "Ryzen 7 4750G|2|8|16|8|",
            "Ryzen 3 4300U|2|4|4|4|m",
            "Ryzen 5 4500U|2|6|6|8|m",
            "Ryzen 5 4600U|2|6|12|8|m",
            "Ryzen 7 4700U|2|8|8|8|m",
            "Ryzen 7 4800U|2|8|16|8|m",
            "Ryzen 5 4600H|2|6|12|8|m",
            "Ryzen 7 4800H|2|8|16|8|m",
            "Ryzen 7 4800HS|2|8|16|8|m",
            "Ryzen 9 4900H|2|8|16|8|m",
            "Ryzen 9 4900HS|2|8|16|8|m",
            "Ryzen 3 7320U|2|4|8|4|m",
            "Ryzen 5 7520U|2|4|8|4|m",
            // ---- Zen 2: Threadripper 3000 (Castle Peak) and Threadripper PRO 3000WX ----
            "Ryzen Threadripper 3960X|2|24|48|128|",
            "Ryzen Threadripper 3970X|2|32|64|128|",
            "Ryzen Threadripper 3990X|2|64|128|256|",
            "Ryzen Threadripper PRO 3945WX|2|12|24|64|",
            "Ryzen Threadripper PRO 3975WX|2|32|64|128|",
            "Ryzen Threadripper PRO 3995WX|2|64|128|256|",
            // ---- Zen 3: Ryzen 5000 (Vermeer) ----
            "Ryzen 5 5500|3|6|12|16|",
            "Ryzen 5 5600|3|6|12|32|",
            "Ryzen 5 5600X|3|6|12|32|",
            "Ryzen 5 5600X3D|3|6|12|96|x",
            "Ryzen 7 5700X|3|8|16|32|",
            "Ryzen 7 5700X3D|3|8|16|96|x",
            "Ryzen 7 5800|3|8|16|32|",
            "Ryzen 7 5800X|3|8|16|32|",
            "Ryzen 7 5800X3D|3|8|16|96|x",
            "Ryzen 9 5900|3|12|24|64|",
            "Ryzen 9 5900X|3|12|24|64|",
            "Ryzen 9 5950X|3|16|32|64|",
            // ---- Zen 3: Ryzen 5000G (Cezanne on the desktop) and 5000U/H (Cezanne and Lucienne) ----
            "Ryzen 3 5300G|3|4|8|8|",
            "Ryzen 5 5600G|3|6|12|16|",
            "Ryzen 7 5700G|3|8|16|16|",
            "Ryzen 3 5300U|3|4|8|4|m",
            "Ryzen 5 5500U|3|6|12|8|m",
            "Ryzen 5 5625U|3|6|12|16|m",
            "Ryzen 7 5700U|3|8|16|8|m",
            "Ryzen 7 5800U|3|8|16|16|m",
            "Ryzen 7 5825U|3|8|16|16|m",
            "Ryzen 5 5600H|3|6|12|16|m",
            "Ryzen 7 5800H|3|8|16|16|m",
            "Ryzen 7 5800HS|3|8|16|16|m",
            "Ryzen 9 5900HS|3|8|16|16|m",
            "Ryzen 9 5900HX|3|8|16|16|m",
            "Ryzen 9 5980HS|3|8|16|16|m",
            "Ryzen 9 5980HX|3|8|16|16|m",
            // ---- Zen 3 (and Rembrandt's refresh of it): Ryzen 6000 and 7035 laptop parts ----
            "Ryzen 5 6600U|3|6|12|16|m",
            "Ryzen 7 6800U|3|8|16|16|m",
            "Ryzen 5 6600H|3|6|12|16|m",
            "Ryzen 5 6600HS|3|6|12|16|m",
            "Ryzen 7 6800H|3|8|16|16|m",
            "Ryzen 7 6800HS|3|8|16|16|m",
            "Ryzen 9 6900HS|3|8|16|16|m",
            "Ryzen 9 6900HX|3|8|16|16|m",
            "Ryzen 9 6980HX|3|8|16|16|m",
            "Ryzen 5 7535U|3|6|12|16|m",
            "Ryzen 5 7535HS|3|6|12|16|m",
            "Ryzen 7 7735U|3|8|16|16|m",
            "Ryzen 7 7735HS|3|8|16|16|m",
            "Ryzen 9 7735HX|3|8|16|16|m",
            // ---- Zen 3: Threadripper PRO 5000WX (Chagall) ----
            "Ryzen Threadripper PRO 5945WX|3|12|24|64|",
            "Ryzen Threadripper PRO 5955WX|3|16|32|64|",
            "Ryzen Threadripper PRO 5965WX|3|24|48|128|",
            "Ryzen Threadripper PRO 5975WX|3|32|64|128|",
            "Ryzen Threadripper PRO 5995WX|3|64|128|256|",
            // ---- Zen 4: Ryzen 7000 (Raphael) ----
            "Ryzen 5 7500F|4|6|12|32|",
            "Ryzen 5 7600|4|6|12|32|",
            "Ryzen 5 7600X|4|6|12|32|",
            "Ryzen 7 7700|4|8|16|32|",
            "Ryzen 7 7700X|4|8|16|32|",
            "Ryzen 7 7800X3D|4|8|16|96|x",
            "Ryzen 9 7900|4|12|24|64|",
            "Ryzen 9 7900X|4|12|24|64|",
            "Ryzen 9 7900X3D|4|12|24|128|x",
            "Ryzen 9 7950X|4|16|32|64|",
            "Ryzen 9 7950X3D|4|16|32|128|x",
            // ---- Zen 4: Ryzen 8000G (Phoenix and Phoenix 2 on the desktop) ----
            "Ryzen 3 8300G|4|4|8|8|h",
            "Ryzen 5 8500G|4|6|12|16|h",
            "Ryzen 5 8600G|4|6|12|16|",
            "Ryzen 7 8700G|4|8|16|16|",
            // ---- Zen 4: Ryzen 7040U/HS (Phoenix), 7045HX (Dragon Range) and 8040/8840 (Hawk Point) ----
            "Ryzen 3 7440U|4|4|8|8|m",
            "Ryzen 5 7540U|4|6|12|16|m",
            "Ryzen 5 7640U|4|6|12|16|m",
            "Ryzen 5 7640HS|4|6|12|16|m",
            "Ryzen 7 7840U|4|8|16|16|m",
            "Ryzen 7 7840HS|4|8|16|16|m",
            "Ryzen 9 7940HS|4|8|16|16|m",
            "Ryzen 7 7745HX|4|8|16|32|m",
            "Ryzen 9 7845HX|4|12|24|64|m",
            "Ryzen 9 7945HX|4|16|32|64|m",
            "Ryzen 9 7945HX3D|4|16|32|128|mx",
            "Ryzen 5 8540U|4|6|12|16|mh",
            "Ryzen 5 8640U|4|6|12|16|m",
            "Ryzen 5 8640HS|4|6|12|16|m",
            "Ryzen 5 8645HS|4|6|12|16|m",
            "Ryzen 7 8840U|4|8|16|16|m",
            "Ryzen 7 8845HS|4|8|16|16|m",
            "Ryzen 9 8945HS|4|8|16|16|m",
            // ---- Zen 4: Threadripper 7000 (Storm Peak) and Threadripper PRO 7000WX ----
            "Ryzen Threadripper 7960X|4|24|48|128|",
            "Ryzen Threadripper 7970X|4|32|64|128|",
            "Ryzen Threadripper 7980X|4|64|128|256|",
            "Ryzen Threadripper PRO 7965WX|4|24|48|128|",
            "Ryzen Threadripper PRO 7975WX|4|32|64|128|",
            "Ryzen Threadripper PRO 7985WX|4|64|128|256|",
            "Ryzen Threadripper PRO 7995WX|4|96|192|384|",
            // ---- Zen 5: Ryzen 9000 (Granite Ridge) ----
            "Ryzen 5 9600|5|6|12|32|",
            "Ryzen 5 9600X|5|6|12|32|",
            "Ryzen 7 9700X|5|8|16|32|",
            "Ryzen 7 9800X3D|5|8|16|96|x",
            "Ryzen 9 9900X|5|12|24|64|",
            "Ryzen 9 9900X3D|5|12|24|128|x",
            "Ryzen 9 9950X|5|16|32|64|",
            "Ryzen 9 9950X3D|5|16|32|128|x",
            // ---- Zen 5: Ryzen AI 300 (Strix Point) and Ryzen AI Max (Strix Halo) ----
            "Ryzen AI 5 340|5|6|12|16|mh",
            "Ryzen AI 7 350|5|8|16|16|mh",
            "Ryzen AI 9 365|5|10|20|24|mh",
            "Ryzen AI 9 HX 370|5|12|24|24|mh",
            "Ryzen AI 9 HX 375|5|12|24|24|mh",
            "Ryzen AI Max 385|5|8|16|32|m",
            "Ryzen AI Max 390|5|12|24|32|mh",
            "Ryzen AI Max+ 392|5|12|24|32|mh",
            "Ryzen AI Max+ 395|5|16|32|32|mh",
            // ---- Zen 5: Threadripper 9000 and Threadripper PRO 9000WX ----
            "Ryzen Threadripper 9960X|5|24|48|128|",
            "Ryzen Threadripper 9970X|5|32|64|128|",
            "Ryzen Threadripper 9980X|5|64|128|256|",
            "Ryzen Threadripper PRO 9965WX|5|24|48|128|",
            "Ryzen Threadripper PRO 9975WX|5|32|64|128|",
            "Ryzen Threadripper PRO 9985WX|5|64|128|256|",
            "Ryzen Threadripper PRO 9995WX|5|96|192|384|",
        };

        sealed class Row
        {
            public string Model = "";
            public int Zen, Cores, Threads, L3Mb;
            public bool X3d, Hybrid;
        }

        static List<Row> rows;
        static Dictionary<string, Row> byKey;

        static List<Row> Rows()
        {
            if (rows != null) return rows;
            List<Row> list = new List<Row>();
            foreach (string line in Table)
            {
                string[] parts = line.Split('|');
                if (parts.Length < 5) continue;
                var row = new Row();
                row.Model = parts[0];
                row.Zen = int.Parse(parts[1], CultureInfo.InvariantCulture);
                row.Cores = int.Parse(parts[2], CultureInfo.InvariantCulture);
                row.Threads = int.Parse(parts[3], CultureInfo.InvariantCulture);
                row.L3Mb = int.Parse(parts[4], CultureInfo.InvariantCulture);
                string flags = parts.Length > 5 ? parts[5] : "";
                row.X3d = flags.IndexOf('x') >= 0;
                row.Hybrid = flags.IndexOf('h') >= 0;
                list.Add(row);
            }
            rows = list;
            return rows;
        }

        static Dictionary<string, Row> ByKey()
        {
            if (byKey != null) return byKey;
            var map = new Dictionary<string, Row>(StringComparer.OrdinalIgnoreCase);
            foreach (Row row in Rows()) map[row.Model] = row;
            byKey = map;
            return map;
        }

        // The rows, for the tests and for showing what the launcher knows.
        public static string[] KnownModels()
        {
            List<string> models = new List<string>();
            foreach (Row row in Rows()) models.Add(row.Model);
            return models.ToArray();
        }

        // A processor's name with the parts every machine spells differently taken out:
        // "AMD Ryzen 7 9800X3D 8-Core Processor" is "Ryzen 7 9800X3D".
        public static string Key(string name)
        {
            string s = name ?? "";
            s = Regex.Replace(s, @"\((R|TM|r|tm)\)", " ");
            s = Regex.Replace(s, @"^\s*AMD\s+", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s+with\s+Radeon.*$", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s+w/\s+Radeon.*$", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s+\d+-Cores?\s+Processor$", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s+\d+-Cores$", "", RegexOptions.IgnoreCase);
            s = Regex.Replace(s, @"\s+Processor$", "", RegexOptions.IgnoreCase);
            return Regex.Replace(s.Trim(), @"\s+", " ");
        }

        // The row a name is, or null when it is not one of ours. A name may carry a
        // different prefix between Windows versions; the model number decides.
        public static bool Find(string name, out string model, out int zen)
        {
            model = "";
            zen = 0;
            string key = Key(name);
            Row row;
            if (ByKey().TryGetValue(key, out row)) { model = row.Model; zen = row.Zen; return true; }
            Match m = Regex.Match(key, @"\b\d{4}[A-Z]{0,4}\b");
            if (!m.Success) return false;
            foreach (Row candidate in Rows())
                if (Regex.IsMatch(candidate.Model, @"\b" + Regex.Escape(m.Value) + @"\b", RegexOptions.IgnoreCase))
                {
                    model = candidate.Model; zen = candidate.Zen; return true;
                }
            return false;
        }

        // The architecture a name names when it is not in the table: 3xxx and 4xxx are
        // Zen 2, 5xxx and 6xxx Zen 3, 7xxx and 8xxx Zen 4, 9xxx Zen 5. 0 when nothing says.
        static int ZenOf(string name)
        {
            Match m = Regex.Match(name ?? "", @"\b([3-9])\d{3}[A-Z]{0,4}\b");
            if (!m.Success) return 0;
            switch (m.Groups[1].Value[0])
            {
                case '3':
                case '4': return 2;
                case '5':
                case '6': return 3;
                case '7':
                case '8': return 4;
                case '9': return 5;
            }
            return 0;
        }

        // ---- What Windows says about the processors ----

        const uint RelationProcessorCore = 0;
        const uint RelationCache = 2;

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool GetLogicalProcessorInformationEx(uint relationship, IntPtr buffer, ref uint size);

        [DllImport("kernel32.dll")]
        static extern uint GetActiveProcessorCount(ushort group);

        static byte[] Described(uint relationship)
        {
            uint size = 0;
            try
            {
                GetLogicalProcessorInformationEx(relationship, IntPtr.Zero, ref size);
                if (size == 0) return null;
                IntPtr buffer = Marshal.AllocHGlobal((int)size);
                try
                {
                    if (!GetLogicalProcessorInformationEx(relationship, buffer, ref size)) return null;
                    byte[] bytes = new byte[size];
                    Marshal.Copy(buffer, bytes, 0, (int)size);
                    return bytes;
                }
                finally { Marshal.FreeHGlobal(buffer); }
            }
            catch (EntryPointNotFoundException) { return null; }
            catch (OutOfMemoryException) { return null; }
        }

        // The cores and the third-level cache, as the host describes them.
        static void Topology(Cpu cpu)
        {
            // A 64-core part has more threads than one processor group holds, and a launcher
            // started in the first group counts only those; the runtime counts them all.
            try
            {
                uint all = GetActiveProcessorCount(0xFFFF);
                if (all > cpu.Threads) cpu.Threads = (int)all;
            }
            catch (EntryPointNotFoundException) { }
            byte[] cores = Described(RelationProcessorCore);
            if (cores != null)
            {
                int at = 0, count = 0;
                while (at + 8 <= cores.Length)
                {
                    uint size = BitConverter.ToUInt32(cores, at + 4);
                    if (size < 8 || at + size > cores.Length) break;
                    count++;
                    at += (int)size;
                }
                cpu.Cores = count;
            }
            byte[] caches = Described(RelationCache);
            if (caches != null)
            {
                // Each entry: relationship and size, its level at 8, its bytes at 12.
                int at = 0, total = 0;
                while (at + 24 <= caches.Length)
                {
                    uint size = BitConverter.ToUInt32(caches, at + 4);
                    if (size < 24 || at + size > caches.Length) break;
                    if (caches[at + 8] == 3)
                    {
                        int bytes = BitConverter.ToInt32(caches, at + 12);
                        if (bytes > 0) total += bytes;
                    }
                    at += (int)size;
                }
                cpu.L3Mb = total / (1024 * 1024);
            }
        }

        static string Name()
        {
            try
            {
                using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0"))
                    if (k != null)
                    {
                        string s = k.GetValue("ProcessorNameString") as string;
                        if (!string.IsNullOrEmpty(s)) return s.Trim();
                    }
            }
            catch (System.Security.SecurityException) { }
            catch (UnauthorizedAccessException) { }
            catch (IOException) { }
            string identifier = Environment.GetEnvironmentVariable("PROCESSOR_IDENTIFIER");
            return identifier ?? "";
        }

        static string ClassOf(int cores)
        {
            if (cores <= 0) return "Mainstream";
            if (cores <= 4) return "Entry";
            if (cores <= 6) return "Mainstream";
            if (cores <= 8) return "Performance";
            if (cores <= 16) return "High";
            return "Halo";
        }

        public static Cpu Detect()
        {
            var cpu = new Cpu();
            cpu.Name = Name();
            cpu.Threads = Environment.ProcessorCount;
            Topology(cpu);
            string model;
            int zen;
            string name = cpu.Name;
            bool known = Find(name, out model, out zen);
            if (known)
            {
                Row row = ByKey()[model];
                cpu.Model = model;
                cpu.Zen = zen;
                cpu.Known = true;
                cpu.X3d = row.X3d;
                cpu.Hybrid = row.Hybrid;
                // A Windows that will not describe the cores still says how many threads;
                // the part's own counts fill what is missing.
                if (cpu.Cores <= 0) cpu.Cores = row.Cores;
                if (cpu.L3Mb <= 0) cpu.L3Mb = row.L3Mb;
                if (cpu.Threads <= 0) cpu.Threads = row.Threads;
            }
            else
            {
                cpu.Model = Key(name);
                cpu.Zen = ZenOf(name);
                cpu.X3d = Regex.IsMatch(name ?? "", "X3D", RegexOptions.IgnoreCase);
                if (cpu.Cores <= 0) cpu.Cores = Math.Max(1, cpu.Threads / 2);
            }
            cpu.Class = ClassOf(cpu.Cores);
            return cpu;
        }

        static Cpu cached;
        public static Cpu Detected()
        {
            if (cached == null) cached = Detect();
            return cached;
        }

        // ---- The presets ----

        static readonly CpuPreset[] Presets = BuildPresets();

        static CpuPreset[] BuildPresets()
        {
            // name, compile workers, menu hold seconds, buffers ahead
            var list = new List<CpuPreset>();
            list.Add(Make("Entry", 4, 300, false));
            list.Add(Make("Mainstream", 6, 240, true));
            list.Add(Make("Performance", 8, 180, true));
            list.Add(Make("High", 8, 120, true));
            list.Add(Make("Halo", 8, 120, true));
            return list.ToArray();
        }

        static CpuPreset Make(string name, int workers, int hold, bool ahead)
        {
            var preset = new CpuPreset();
            preset.Name = name; preset.Workers = workers; preset.Hold = hold;
            preset.Ahead = ahead; preset.Cores = "fast";
            return preset;
        }

        static CpuPreset Base(string name)
        {
            foreach (CpuPreset preset in Presets)
                if (preset.Name == name) return preset;
            return Presets[1];
        }

        // The memory the runtime itself fits worker counts to (4 up to 16 GB, 6 up to 24, 12 up to 32,
        // 16 up to 64, 24 above): a compile worker is about 0.5 GB while it runs.
        static int MemoryCap(double gb)
        {
            if (gb <= 0 || gb <= 16) return 4;
            if (gb <= 24) return 6;
            if (gb <= 32) return 12;
            if (gb <= 64) return 16;
            return 24;
        }

        // The card whose driver compiles shaders: amdxc64 crashes under parallel load (larp #208),
        // so the AMD count stops at eight. An unknown card is treated as one.
        static bool Amd(Gpu gpu)
        {
            if (gpu == null) return true;
            return Regex.IsMatch(gpu.Name ?? "", "Radeon|AMD", RegexOptions.IgnoreCase);
        }

        // The class preset, held to what this PC fits: its threads, its memory and the card's compiler.
        public static CpuPreset PresetFor(Cpu cpu, Gpu gpu)
        {
            CpuPreset basis = Base(cpu == null ? "Mainstream" : cpu.Class);
            var preset = new CpuPreset();
            preset.Name = basis.Name; preset.Hold = basis.Hold; preset.Ahead = basis.Ahead;
            preset.Cores = basis.Cores;
            int threads = cpu != null && cpu.Threads > 0 ? cpu.Threads : Environment.ProcessorCount;
            int memory = MemoryCap(Profiles.RamGb());
            // No more than three quarters of the threads: the title records its frames on the rest.
            int workers = Math.Min(basis.Workers, Math.Max(2, threads * 3 / 4));
            // Streaming keeps the runtime's own count: two thirds of the logical processors, 2 to 16
            // (one for each of them competed with the threads that record the title's frames).
            int storage = Math.Min(Math.Max(threads * 2 / 3, 2), 16);
            if (cpu != null && cpu.Hybrid)
            {
                // The fast cores are few and the slower ones run the same code below 100% of their speed:
                // the title is left to the host's scheduler, which prefers the fast cores by itself, and
                // the compiles take a worker per four threads of the slower pool.
                preset.Cores = "free";
                workers = Math.Max(4, Math.Min(8, threads / 4));
            }
            if (Amd(gpu)) workers = Math.Min(workers, 8);
            preset.Workers = Math.Max(1, Math.Min(workers, memory));
            preset.Storage = storage;
            return preset;
        }

        static string Number(int value) { return value.ToString(CultureInfo.InvariantCulture); }

        // The launch variables this processor's preset sets. Whatever is already in `env`
        // (options.ini, the launch settings) is the player's and wins.
        public static Dictionary<string, string> Launch(Cpu cpu, Gpu gpu)
        {
            CpuPreset preset = PresetFor(cpu, gpu);
            var e = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            e["LARP_CORES"] = preset.Cores;
            e["LARP_PRELOAD_THREADS"] = Number(preset.Workers);
            e["LARP_DSTORAGE_WORKERS"] = Number(preset.Storage);
            e["LARP_PIPELINE_HOLD_S"] = Number(preset.Hold);
            e["LARP_BUFFER_AHEAD"] = preset.Ahead ? "1" : "0";
            // The runtime's own default, pinned so a preset is one readable list.
            e["LARP_TITLE_PRIORITIES"] = "1";
            return e;
        }

        // The preset in one line, for the session log.
        public static string Describe(Cpu cpu, Gpu gpu)
        {
            CpuPreset preset = PresetFor(cpu, gpu);
            return "auto processor preset: " + preset.Name + " for " + (cpu == null ? "the processor" : cpu.Label)
                + " - " + Number(preset.Workers) + " compile workers, " + Number(preset.Storage) + " storage workers, "
                + (preset.Cores == "fast" ? "title threads on the better cores" : preset.Cores == "free" ? "title threads free" : "console processor for a host core")
                + ", " + (preset.Ahead ? "buffers copied ahead" : "no buffer read-ahead")
                + ", " + Number(preset.Hold) + " s menu hold";
        }
    }
}
