// Larp.exe: larp and everything it loads, in one file.
//
// Put Larp.exe in the game folder (beside game_scarlett_master.exe) and run it. It unpacks the program
// into larp\bin beside itself (the first time, and again when this file is a newer build), then starts it
// with the same environment and arguments as the package's bin\launch.ps1.
// Saves, settings, shader cache and log stay in larp\data, larp\cache and larp\logs.
//
// Unpacking writes only the files it carries: anything else put into larp\bin (d4r, OptiScaler) stays.
//
// Built with the .NET Framework compiler that ships with Windows (C# 5).
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Text;
using System.Windows.Forms;

[assembly: AssemblyTitle("Lyarp")]
[assembly: AssemblyProduct("Lyarp")]
[assembly: AssemblyVersion("2.1.1.0")]
[assembly: AssemblyFileVersion("2.1.1.0")]

internal static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        string here = Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);

        // Larp.exe --extract <folder>: unpack only, start nothing (used to check a build).
        if (args.Length == 2 && args[0] == "--extract")
        {
            try
            {
                Payload.Install(Path.GetFullPath(args[1]), null);
                return 0;
            }
            catch (Exception ex)
            {
                MessageBox.Show("Unpacking failed: " + ex.Message, "larp");
                return 1;
            }
        }

        Application.EnableVisualStyles();
        Larp.Store.Load();
        Application.Run(new Larp.MainForm());
        return 0;
    }
}

internal static class Payload
{
    private static string Resource(string name)
    {
        using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream(name))
        using (var r = new StreamReader(s))
        {
            return r.ReadToEnd().Trim();
        }
    }

    // Unpacks into <root>. A file already there with the right size is left alone while the marker says
    // it is from this build.
    public static void Install(string root, Action<int> progress)
    {
        string bin = Path.Combine(root, "bin");
        string marker = Path.Combine(bin, ".payload");
        string id = Resource("payload.id");
        bool sameBuild = File.Exists(marker) && File.ReadAllText(marker).Trim() == id;

        Directory.CreateDirectory(bin);
        if (!sameBuild)
        {
            if (File.Exists(marker)) File.Delete(marker);
            // Replacements of an older build must not stay beside the new ones.
            string old = Path.Combine(bin, "shader-replace");
            if (Directory.Exists(old)) Directory.Delete(old, true);
        }

        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip"))
        using (var zip = new ZipArchive(stream, ZipArchiveMode.Read))
        {
            long total = 0, done = 0;
            foreach (var e in zip.Entries) total += e.Length;
            foreach (var e in zip.Entries)
            {
                string name = e.FullName.Replace('/', '\\');
                if (name.EndsWith("\\")) continue;
                string target = Path.Combine(root, name);
                var there = new FileInfo(target);
                if (!(sameBuild && there.Exists && there.Length == e.Length))
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(target));
                    string part = target + ".part";
                    using (var from = e.Open())
                    using (var to = File.Create(part))
                    {
                        from.CopyTo(to, 1 << 20);
                    }
                    if (File.Exists(target)) File.Delete(target);
                    File.Move(part, target);
                }
                done += e.Length;
                if (progress != null && total > 0) progress((int)(done * 100 / total));
            }
        }
        File.WriteAllText(marker, id);

        // options.ini is the user's after the first time.
        string options = Path.Combine(root, "options.ini");
        string defaults = Path.Combine(bin, "options.default.ini");
        if (!File.Exists(options) && File.Exists(defaults)) File.Copy(defaults, options);
    }
}
