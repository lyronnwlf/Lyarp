// The Series-inspired dashboard for the single-file launcher.
// It is the window of Larp.exe (larp-single\build-single.ps1 compiles it with LarpSingle.cs, which holds
// Main and the payload that Larp.exe carries). Play unpacks the program into larp\, pre-warms the game's
// pipelines (when Setup says so) and starts it through larp\bin\larp.exe.
// Setup holds the game, the pipeline workflow, and the detailed-log switch.
// C# 5 only (the .NET Framework compiler every Windows 10/11 has).
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace Larp
{
    // launcher.ini in %LOCALAPPDATA%\larp-launcher: key=value lines.
    static class Store
    {
#if LARP_STATION
        public static readonly string Dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "larp-station");
#else
        public static readonly string Dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "larp-launcher");
#endif
        public static readonly string LogDir = Path.Combine(Dir, "logs");
        static readonly string FileName = Path.Combine(Dir, "launcher.ini");
        static readonly Dictionary<string, string> values = new Dictionary<string, string>();

        public static void Load()
        {
            try
            {
                if (!File.Exists(FileName)) return;
                foreach (string line in File.ReadAllLines(FileName, Encoding.UTF8))
                {
                    int eq = line.IndexOf('=');
                    if (eq > 0) values[line.Substring(0, eq).Trim()] = line.Substring(eq + 1).Trim();
                }
            }
            catch (IOException) { }
        }

        public static string Get(string key, string otherwise)
        {
            string v;
            return values.TryGetValue(key, out v) ? v : otherwise;
        }

        public static void Set(string key, string value) { values[key] = value; }
        public static void Remove(string key) { values.Remove(key); }

        public static void Save()
        {
            Directory.CreateDirectory(Dir);
            List<string> lines = new List<string>();
            foreach (KeyValuePair<string, string> p in values) lines.Add(p.Key + "=" + p.Value);
            File.WriteAllLines(FileName, lines.ToArray(), Encoding.UTF8);
        }
    }

    // Where things are: the game folder (Larp.exe's folder, beside game_scarlett_master.exe), the larp package
    // it unpacks into, its environment.
    static class Paths
    {
        public static string Here { get { return Path.GetDirectoryName(Application.ExecutablePath); } }

        // larp\ beside Larp.exe: bin\ (larp.exe and its libraries), cache\, data\, logs\.
        public static string Larp { get { return Path.Combine(Here,
#if LARP_STATION
            "larp-station"
#else
            "larp"
#endif
        ); } }

        public static string LarpExe() { return Path.Combine(Path.Combine(Larp, "bin"), "larp.exe"); }

        // The game's exe: the one chosen in Setup, else game_scarlett_master.exe beside Larp.exe.
        public static string Game()
        {
            string s = Store.Get("game_exe", "");
            if (s.Length > 0 && File.Exists(s)) return s;
            return Path.Combine(Here, "game_scarlett_master.exe");
        }

        public static Dictionary<string, string> Env()
        {
            string bin = Path.Combine(Larp, "bin");
            Dictionary<string, string> env = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            env["LARP_CACHE_DIR"] = Path.Combine(Larp, "cache");
            env["LARP_DATA_DIR"] = Path.Combine(Larp, "data");
            env["LARP_FSR_PATH"] = Path.Combine(bin, "fsr");
            env["LARP_XESS_PATH"] = Path.Combine(bin, "xess");
            env["LARP_DITTOSR_PATH"] = Path.Combine(bin, "dittosr");
#if LARP_STATION
            Station.Configure(env);
#endif
            // Only explicit options supply tuning variables. Otherwise the
            // runtime chooses its own defaults.
            string trace = Option("trace_prompts", "");
            if (trace == "0" || trace == "1") env["LARP_TRACE_PROMPTS"] = trace;
            string memLog = Option("mem_log", "");
            if (memLog == "0" || memLog == "1") env["LARP_MEM_LOG"] = memLog;
            int audioMs, holdMs;
            if (int.TryParse(Option("audio_buffer_ms", ""), out audioMs))
                env["LARP_AUDIO_BUFFER_MS"] = Math.Max(0, Math.Min(500, audioMs)).ToString();
            if (int.TryParse(Option("xma_hold_ms", ""), out holdMs))
                env["LARP_XMA_HOLD_MS"] = Math.Max(0, Math.Min(1000, holdMs)).ToString();
            int recorders;
            if (int.TryParse(Option("subrender_workers", ""), out recorders))
                env["LARP_SUBRENDER_WORKERS"] = Math.Max(5, Math.Min(8, recorders)).ToString();
            AddBooleanOption(env, "buffer_ahead", "LARP_BUFFER_AHEAD");
            AddBooleanOption(env, "dstorage_same", "LARP_DSTORAGE_SAME");
            AddBooleanOption(env, "heap_ahead", "LARP_HEAP_AHEAD");
            AddBooleanOption(env, "rt_fast_trace", "LARP_RT_FAST_TRACE");
            // An isolated comparison of the game-translated cascade shader
            // against the bundled replacement; leave the normal choice alone.
            string cascadeReplacement = Option("shadow_cascade_replacement", "");
            if (cascadeReplacement == "0" || cascadeReplacement == "1")
                env["LARP_NVIDIA_SHADOW_REPLACE"] = cascadeReplacement;
            // A/B test the descriptor limit independently of the streaming budget.
            string viewHeap = Option("view_heap", "").Trim().ToLowerInvariant();
            if (viewHeap == "uncapped" || viewHeap == "portable")
                env["LARP_VIEW_HEAP"] = viewHeap;
            string prewarm = Option("pipeline_prewarm", "").Trim().ToLowerInvariant();
            if (prewarm == "auto" || prewarm == "all" || prewarm == "used" || prewarm == "off")
                env["LARP_PIPELINE_PREWARM"] = prewarm;
            // Start menu and the game's own render-phase loading screen have
            // separate time budgets. Unset leaves the engine defaults alone.
            AddPipelineWait(env, "pipeline_hold_secs", "LARP_PIPELINE_HOLD_SECS");
            // How long the title may be held at its menu while its pipelines are
            // made (0: until the queue is empty), and which of them are said for
            // taking long, with their key and stages.
            AddPipelineWait(env, "pipeline_hold_s", "LARP_PIPELINE_HOLD_S");
            uint slowMs;
            if (uint.TryParse(Option("pipeline_slow_ms", ""), out slowMs) && slowMs <= 600000)
                env["LARP_PIPELINE_SLOW_MS"] = slowMs.ToString(System.Globalization.CultureInfo.InvariantCulture);
            AddPipelineWait(env, "pipeline_phase_wait_secs", "LARP_PIPELINE_PHASE_WAIT_SECS");
            // Streamed-texture heap block size in MB (8-256); unset = the layer's own pick.
            int blockMb;
            if (int.TryParse(Option("tex_block_mb", ""), out blockMb) && blockMb >= 8 && blockMb <= 256)
                env["LARP_TEX_BLOCK_MB"] = blockMb.ToString();
            string bcpack = Option("bcpack_fix", "0");
            if (bcpack == "1" || bcpack == "report") env["LARP_BCPACK_FIX"] = bcpack;
            // 8 GB VRAM / 16 GB RAM profile: a pipeline still compiling costs a
            // draw at most 15 ms a frame, on every frame, instead of one drop and
            // then a full wait (a multi-second freeze). pipeline_wait_ms = 0 in
            // options.ini turns it off.
            string wait = Option("pipeline_wait_ms", "");
            uint waitMs;
            if (uint.TryParse(wait, out waitMs))
                env["LARP_PIPELINE_WAIT_MS"] = wait;
            AddBooleanOption(env, "pipeline_wait_multi_drop", "LARP_PIPELINE_WAIT_MULTI_DROP");
            return env;
        }

        static void AddBooleanOption(Dictionary<string, string> env, string option, string variable)
        {
            string value = Option(option, "");
            if (value == "0" || value == "1") env[variable] = value;
        }

        static void AddPipelineWait(Dictionary<string, string> env, string option, string variable)
        {
            uint seconds;
            if (uint.TryParse(Option(option, ""), out seconds) && seconds <= 86400)
                env[variable] = seconds.ToString(System.Globalization.CultureInfo.InvariantCulture);
        }

        // A value of larp\options.ini (its `;` and `#` start comments), else `otherwise`.
        public static string Option(string key, string otherwise)
        {
            string file = Path.Combine(Larp, "options.ini");
            try
            {
                if (!File.Exists(file)) return otherwise;
                foreach (string raw in File.ReadAllLines(file, Encoding.UTF8))
                {
                    int cut = raw.IndexOfAny(new char[] { ';', '#' });
                    string line = cut >= 0 ? raw.Substring(0, cut) : raw;
                    int eq = line.IndexOf('=');
                    if (eq > 0 && line.Substring(0, eq).Trim().Equals(key, StringComparison.OrdinalIgnoreCase))
                        return line.Substring(eq + 1).Trim();
                }
            }
            catch (IOException) { }
            return otherwise;
        }
    }

    // Starts a program. With `log`, its output goes there; `done` gets the exit code on the UI thread.
    static class Run
    {
        public static Process Start(Control ui, string file, string args, string dir, Dictionary<string, string> env,
            bool visible, StreamWriter log, Action<int> done)
        {
            ProcessStartInfo i = new ProcessStartInfo(file, args);
            i.UseShellExecute = false;
            i.WorkingDirectory = dir;
            i.CreateNoWindow = !visible;
            if (log != null)
            {
                i.RedirectStandardOutput = true; i.RedirectStandardError = true;
                i.StandardOutputEncoding = Encoding.UTF8; i.StandardErrorEncoding = Encoding.UTF8;
            }
            // Only the LARP_ switches given here: none taken over from the session this was started in.
            List<string> inherited = new List<string>();
            foreach (System.Collections.DictionaryEntry e in i.EnvironmentVariables)
                if (e.Key.ToString().StartsWith("LARP_", StringComparison.OrdinalIgnoreCase)) inherited.Add(e.Key.ToString());
            foreach (string k in inherited) i.EnvironmentVariables.Remove(k);
            if (env != null) foreach (KeyValuePair<string, string> p in env) i.EnvironmentVariables[p.Key] = p.Value;

            Process proc = new Process();
            proc.StartInfo = i;
            proc.EnableRaisingEvents = true;
            if (log != null)
            {
                DataReceivedEventHandler on = delegate(object s, DataReceivedEventArgs e)
                {
                    if (e.Data != null) lock (log) { log.WriteLine(e.Data); }
                };
                proc.OutputDataReceived += on;
                proc.ErrorDataReceived += on;
            }
            proc.Exited += delegate
            {
                // WaitForExit with no time flushes the redirected output before the code is read.
                proc.WaitForExit();
                int code = -1;
                try { code = proc.ExitCode; } catch (InvalidOperationException) { }
                if (done != null && !ui.IsDisposed)
                    ui.BeginInvoke(new MethodInvoker(delegate { done(code); }));
            };
            proc.Start();
            if (log != null) { proc.BeginOutputReadLine(); proc.BeginErrorReadLine(); }
            return proc;
        }
    }

    static class Look
    {
        public static readonly Color Back = Color.FromArgb(15, 18, 17);
        public static readonly Color Tile = Color.FromArgb(32, 38, 35);
        public static readonly Color Accent = Color.FromArgb(145, 231, 101);
        public static readonly Color Text = Color.White;
        public static readonly Color Dim = Color.FromArgb(170, 170, 170);
        public static readonly Color Hover = Color.FromArgb(57, 72, 62);

        public static System.Windows.Forms.Button Btn(string text, Size size)
        {
            System.Windows.Forms.Button b = new System.Windows.Forms.Button();
            b.Text = text;
            b.Size = size;
            b.FlatStyle = FlatStyle.Flat;
            b.FlatAppearance.BorderSize = 0;
            b.FlatAppearance.MouseOverBackColor = Hover;
            b.BackColor = Tile;
            b.ForeColor = Text;
            b.Font = new Font("Segoe UI", 12f);
            b.TextAlign = ContentAlignment.MiddleLeft;
            b.Padding = new Padding(12, 0, 0, 0);
            b.Cursor = Cursors.Hand;
            return b;
        }

        public static System.Windows.Forms.Label Caption(string text, float size, Color color)
        {
            System.Windows.Forms.Label l = new System.Windows.Forms.Label();
            l.Text = text;
            l.AutoSize = false;
            l.Font = new Font("Segoe UI", size);
            l.ForeColor = color;
            return l;
        }
    }

    // The first window: Play, Setup, Quit.
    sealed class MainForm : Form
    {
        readonly Label status = Look.Caption("", 9f, Look.Dim);
        readonly ProgressBar bar = new ProgressBar();
#if LARP_STATION
        readonly Button play = new Station.InkButton { Text = "Play game", Size = new Size(324, 176) };
#else
        readonly Button play = Look.Btn("Play game", new Size(324, 176));
#endif
        readonly Button setup = Look.Btn("Console setup", new Size(330, 52));
        readonly Button logs = Look.Btn("Open logs", new Size(208, 52));
        readonly Button quit = Look.Btn("Quit", new Size(110, 52));
        readonly Label profile = Look.Caption("", 11f, Look.Accent);
        // A runtime that answers slowly must not hold the game start: the report is read within
        // this, and the elevated write is waited on this long before the game starts anyway.
        const int HeapReadMs = 4000;
        const int HeapSetMs = 20000;

        Process running;
        BackgroundWorker unpacking;
        bool preparing;
#if LARP_STATION
        readonly Station.Choice profiles = new Station.Choice { AccessibleName = "Performance profile" };
#else
        readonly ComboBox profiles = new ComboBox();
#endif
        readonly Gpu gpu = Profiles.Detect();
        readonly Cpu cpu = Cpus.Detect();
        readonly Ram ram = Rams.Detect();
#if LARP_STATION
        readonly Button studio = new Station.InkButton { Text = "Settings" };
        readonly Label renderMode = Look.Caption("", 14f, Look.Text);
        readonly Label gameState = Look.Caption("", 10f, Look.Text);
        readonly Label gameFile = Look.Caption("", 9f, Look.Dim);
        string stationTask;
#endif

        public MainForm()
        {
            // The driver's own figure is read now; the key the earlier build stored is dropped.
            if (Store.Get("nv_heap", "").Length > 0) { Store.Remove("nv_heap"); Store.Save(); }
            Text = "Lyarp";
            BackColor = Look.Back;
            ForeColor = Look.Text;
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(726, 431);

            Label title = Look.Caption("Lyarp", 39f, Look.Text);
            title.SetBounds(27, 43, 400, 77);
            Label dashboard = Look.Caption("C O N S O L E   D A S H B O A R D", 10f, Look.Accent);
            dashboard.SetBounds(32, 22, 400, 22);
            profile.TextAlign = ContentAlignment.MiddleRight;
            profile.SetBounds(482, 25, 208, 24);
            Label version = Look.Caption("SINGLE-FILE EDITION  /  2.1.1", 9f, Look.Dim);
            version.SetBounds(32, 120, 420, 20);

            play.SetBounds(32, 156, 324, 176);
            play.BackColor = Look.Accent;
            play.ForeColor = Look.Back;
            play.FlatAppearance.MouseOverBackColor = Color.FromArgb(178, 247, 145);
            play.Font = new Font("Segoe UI Semibold", 24f);
            setup.SetBounds(368, 156, 326, 52);

            Label card = Look.Caption(gpu == null ? "Graphics card not detected" : gpu.ToString(), 9f, Look.Dim);
            card.SetBounds(368, 214, 326, 20);
            card.AutoEllipsis = true;
#if !LARP_STATION
            profiles.DropDownStyle = ComboBoxStyle.DropDownList;
            profiles.FlatStyle = FlatStyle.Flat;
            profiles.BackColor = Look.Tile;
            profiles.ForeColor = Look.Text;
#endif
            profiles.Font = new Font("Segoe UI", 11f);
            profiles.SetBounds(368, 238, 326, 30);
            // The order of the values below.
            Card detected = Profiles.CardFor(gpu);
            string autoName = detected != null ? detected.Label : Profiles.Recommend(gpu).ToString();
            profiles.Items.AddRange(new object[] {
                "Performance: Auto (" + autoName + ")", "Performance: Potato", "Performance: Low",
                "Performance: Mid", "Performance: High", "Performance: Ultra", "Custom: keep my settings" });
            string[] choices = { "auto", "potato", "low", "mid", "high", "ultra", "custom" };
            profiles.SelectedIndex = Math.Max(0, Array.IndexOf(choices, ProfileChoice()));
            profiles.SelectedIndexChanged += delegate
            {
                Store.Set("profile", choices[profiles.SelectedIndex]);
                Store.Remove("profile_applied");
                Store.Save();
                Say(profiles.SelectedIndex == 6
                    ? "Your settings are left as they are."
                    : "Settings show the selected profile. It is written at Play; manual edits take priority.");
            };
            Controls.AddRange(new Control[] { card, profiles });
            logs.SetBounds(368, 280, 204, 52);
            quit.SetBounds(584, 280, 110, 52);
            bar.SetBounds(32, 347, 662, 10);
            bar.Visible = false;
            status.SetBounds(32, 365, 662, 49);

            play.Click += delegate { Play(); };
            setup.Click += delegate { using (SetupForm f = new SetupForm()) f.ShowDialog(this); RefreshProfile(); };
            logs.Click += delegate { Directory.CreateDirectory(Store.LogDir); Process.Start("explorer.exe", "\"" + Store.LogDir + "\""); };
            quit.Click += delegate { Close(); };
            AcceptButton = play;

            Controls.AddRange(new Control[] { dashboard, title, version, profile, play, setup, logs, quit, bar, status });
#if LARP_STATION
            Text = title.Text = "LARP Station";
            Station.Adapter = gpu;
            ClientSize = new Size(1080, 545);
            BackColor = Station.Back;
            Font = new Font("Segoe UI", 10f);
            Station.Banner hero = new Station.Banner();
            hero.SetBounds(0, 0, 1080, 364);
            Controls.Add(hero);
            hero.SendToBack();
            foreach (Control c in new Control[] { title, dashboard, version }) { hero.Controls.Add(c); c.BackColor = Color.Transparent; }
            dashboard.Text = "S T A T I O N   /   N I G H T   S H I F T";
            dashboard.ForeColor = Station.Accent;
            dashboard.SetBounds(44, 102, 460, 24);
            title.SetBounds(39, 132, 590, 96);
            title.Font = Station.DisplayFont(56f);
            dashboard.Font = Station.DisplayFont(10f);
            version.Text = "AMD streaming build  ·  F1 Xbox Guide";
            version.SetBounds(46, 237, 475, 26);
            version.ForeColor = Color.FromArgb(191, 211, 227);

            Panel session = new Panel { BackColor = Station.Surface };
            session.SetBounds(16, 350, 337, 110);
            Controls.Add(session);
            Station.Heading(session, "DISPLAY & RENDERING", 16, 12);
            session.Controls.Add(renderMode);
            renderMode.SetBounds(16, 42, 312, 28);
            renderMode.Font = Station.DisplayFont(14f);
            renderMode.BackColor = Color.Transparent;
            session.Controls.Add(profile);
            profile.SetBounds(16, 73, 312, 23);
            profile.TextAlign = ContentAlignment.MiddleLeft;
            profile.ForeColor = Station.Accent;
            play.SetBounds(832, 477, 231, 50);
            play.Text = "Play game   →";
            play.Font = Station.DisplayFont(17f);
            Station.StyleButton(play, true);

            Panel hardware = new Panel { BackColor = Station.Surface };
            hardware.SetBounds(355, 350, 344, 110);
            Controls.Add(hardware);
            Station.Heading(hardware, "PERFORMANCE PROFILE", 16, 12);
            hardware.Controls.Add(card);
            card.SetBounds(16, 36, 310, 21);
            card.ForeColor = Look.Text;
            hardware.Controls.Add(profiles);
            profiles.SetBounds(16, 65, 312, 31);
            profiles.BackColor = Station.Surface;
            Panel install = new Panel { BackColor = Station.Surface };
            install.SetBounds(701, 350, 363, 110);
            Controls.Add(install);
            Station.Heading(install, "LOCAL INSTALLATION", 16, 12);
            gameFile.SetBounds(16, 43, 332, 23);
            gameFile.AutoEllipsis = true;
            install.Controls.Add(gameFile);
            install.Controls.Add(setup);
            setup.Text = "Game setup  ›";
            setup.SetBounds(16, 70, 144, 30);
            setup.Font = new Font("Segoe UI", 9f);
            Station.StyleButton(setup, false);

            gameState.SetBounds(28, 474, 275, 23);
            Controls.Add(gameState);
            status.SetBounds(28, 499, 660, 38);
            bar.SetBounds(345, 480, 368, 10);
            quit.Visible = false;
            studio.Click += delegate { OpenStation(0); };
            Station.InstallChrome(this, "", true);
            Control chrome = Controls.Find("StationTitleBar", true)[0];
            Station.InkButton library = new Station.InkButton { Text = "PLAY", Active = true, Font = Station.DisplayFont(10f) };
            library.SetBounds(175, 6, 96, 32);
            library.Click += delegate { play.Focus(); };
            chrome.Controls.Add(library);
            studio.SetBounds(280, 6, 112, 32);
            studio.Font = Station.DisplayFont(10f);
            chrome.Controls.Add(studio);
            Station.InkButton cacheLink = new Station.InkButton { Text = "SHADER TOOLS", Font = Station.DisplayFont(10f) };
            cacheLink.SetBounds(401, 6, 137, 32);
            cacheLink.Click += delegate { if (studio.Enabled) OpenStation(3); };
            studio.EnabledChanged += delegate { cacheLink.Enabled = studio.Enabled; };
            chrome.Controls.Add(cacheLink);
            chrome.Controls.Add(logs);
            logs.SetBounds(789, 6, 118, 32);
            logs.Text = "Session logs";
            logs.Font = new Font("Segoe UI", 9f);
            Station.StyleButton(logs, false);
            hero.SendToBack();
            Shown += delegate { hero.PlayIntro(); };
#endif
            RefreshProfile();
            Say(File.Exists(Paths.Game()) ? "Ready to play." : "Choose the game executable in Console setup, or select Play game.");
            // Detect the card and write its profile as the launcher opens, when the
            // package is already unpacked. Play applies it again after any install,
            // because the payload overwrites settings.ini.
            try
            {
                if (ProfileChoice() != "custom" && Directory.Exists(Paths.Larp)) ApplyProfile();
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        void RefreshProfile()
        {
            profile.Text = Store.Get("console", "series-x") == "series-s" ? "PROFILE  /  SERIES S" : "PROFILE  /  SERIES X";
            Card detected = Profiles.CardFor(gpu);
            if (detected != null) profile.Text += "  /  " + detected.Label.ToUpperInvariant();
            else if (gpu != null) profile.Text += "  /  " + Profiles.Recommend(gpu).ToString().ToUpperInvariant();
            if (cpu != null && cpu.Model.Length > 0) profile.Text += "  /  " + cpu.Model.ToUpperInvariant();
#if LARP_STATION
            bool native = Store.Get("station_native", "on") == "on";
            renderMode.Text = native ? "30 FPS cap · Frame generation off" : "Custom frame settings";
            bool configured = File.Exists(Paths.Game());
            gameFile.Text = configured ? Paths.Game() : "Select a game in Game setup";
            StationState(configured ? "Ready to play" : "Setup required", configured);
#endif
        }

#if LARP_STATION
        void OpenStation(int page)
        {
            try
            {
                using (Station dialog = new Station(gpu, cpu, ram, page))
                {
                    if (dialog.ShowDialog(this) != DialogResult.OK) return;
                    RefreshProfile();
                    if (dialog.Task != null && File.Exists(Paths.Game())) { stationTask = dialog.Task; Unpack(Paths.Game()); }
                }
            }
            catch (Exception e) { Say("Settings could not be opened or saved: " + e.Message); }
        }

        void StationState(string text, bool ready)
        {
            gameState.Text = (ready ? "●  " : "○  ") + text;
            gameState.ForeColor = ready ? Station.Accent : Look.Dim;
        }

        void StationPhase(string text, bool extracting)
        {
            StationState(text, false);
            play.Text = text;
            bar.Style = extracting ? ProgressBarStyle.Continuous : ProgressBarStyle.Marquee;
            bar.Visible = true;
        }
#endif

        void Say(string text) { status.Text = text; }

        // The profile chosen on the dashboard: "auto", a tier's name, or "custom".
        static string ProfileChoice() { return Store.Get("profile", "auto"); }

        // The three presets' launch variables - the card's, the processor's and the memory's -
        // filled in where nothing else has spoken: options.ini and the Launch settings are the
        // player's and win. Where the presets overlap, the memory has the last word.
        void Automatic(Dictionary<string, string> env)
        {
            if (ProfileChoice() == "custom") return;
            var preset = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            Add(preset, Profiles.Launch(gpu, cpu, ram));
            Add(preset, Cpus.Launch(cpu, gpu));
            Add(preset, Rams.Launch(ram));
            // A count named in the tools page is the compile worker count under its other name.
            bool named = PipelineWorkers() > 0;
            foreach (KeyValuePair<string, string> p in preset)
            {
                if (named && string.Equals(p.Key, "LARP_PRELOAD_THREADS", StringComparison.OrdinalIgnoreCase)) continue;
                if (!env.ContainsKey(p.Key)) env[p.Key] = p.Value;
            }
        }

        static void Add(Dictionary<string, string> into, Dictionary<string, string> from)
        {
            foreach (KeyValuePair<string, string> p in from) into[p.Key] = p.Value;
        }

        // Writes the profile once, and again only when the choice or the card changes,
        // so what is changed in the in-game menu afterwards is kept.
        void ApplyProfile()
        {
            string choice = ProfileChoice();
            if (choice == "custom") { Store.Set("profile_applied", "custom"); Store.Save(); return; }
            Tier tier = Profiles.SelectedTier(choice, gpu);
            string mark = Profiles.ProfileMark(choice, gpu, Paths.Larp);
            if (Store.Get("profile_applied", "") == mark) return;
            Profiles.Apply(Paths.Larp, choice, tier, gpu, cpu, ram, Screen.PrimaryScreen.Bounds.Height);
            Store.Set("profile_applied", mark);
            Store.Save();
        }

        // `larp.exe nv-profile` prints the shader heap the driver has for larp.exe as it is now
        // and needs no Administrator rights: read-only, no prompt. Reading it every Play means a
        // driver profile removed outside the launcher is set again. -1 when it cannot be read
        // (no NVIDIA driver, an older runtime, or no answer inside HeapReadMs).
        int ReadShaderHeap(string larp)
        {
            ProcessStartInfo i = new ProcessStartInfo(larp, "nv-profile");
            i.UseShellExecute = false;
            i.CreateNoWindow = true;
            i.WorkingDirectory = Paths.Larp;
            i.RedirectStandardOutput = true;
            i.RedirectStandardError = true;
            i.StandardOutputEncoding = Encoding.UTF8;
            i.StandardErrorEncoding = Encoding.UTF8;
            StringBuilder report = new StringBuilder();
            try
            {
                using (Process p = Process.Start(i))
                {
                    if (p == null) return -1;
                    // Read as the lines arrive: a report that fills the pipe cannot block it.
                    DataReceivedEventHandler on = delegate(object s, DataReceivedEventArgs e)
                    {
                        if (e.Data != null) lock (report) { report.AppendLine(e.Data); }
                    };
                    p.OutputDataReceived += on;
                    p.ErrorDataReceived += on;
                    p.BeginOutputReadLine();
                    p.BeginErrorReadLine();
                    if (!p.WaitForExit(HeapReadMs))
                    {
                        // Silent or wedged: the game matters more than the figure.
                        try { p.Kill(); }
                        catch (InvalidOperationException) { }
                        return -1;
                    }
                    // It has exited: this flushes what the asynchronous reads have left.
                    p.WaitForExit();
                    lock (report) return Profiles.HeapFromReport(report.ToString());
                }
            }
            catch (Exception) { return -1; }
        }

        // NVIDIA's driver keeps the compiled code of every pipeline in a shader heap of 512 MiB.
        // The boat scene loads past it and the device is removed (0x887A0005). The card's row
        // carries the size to ask for (`Profiles.ShaderHeapFor`); the driver applies it to
        // larp.exe when it starts. Runs off the UI thread: the write needs an administrator
        // prompt, and the window must stay responsive while it is up.
        string PrepareShaderHeap(string larp)
        {
            int want = Profiles.ShaderHeapFor(gpu);
            if (want <= 0 || !File.Exists(larp)) return null;
            int now = ReadShaderHeap(larp);
            // Unreadable, or already large enough: nothing to ask for.
            if (now < 0 || now >= want) return null;
            const string refused = "The NVIDIA shader heap was not raised (the administrator prompt was refused). The boat scene can still crash with 0x887A0005.";
            string size = want.ToString(System.Globalization.CultureInfo.InvariantCulture);
            ProcessStartInfo i = new ProcessStartInfo(larp, "nv-profile --mb " + size);
            i.UseShellExecute = true;
            i.Verb = "runas";
            i.WorkingDirectory = Paths.Larp;
            i.WindowStyle = ProcessWindowStyle.Hidden;
            try
            {
                using (Process p = Process.Start(i))
                {
                    if (p == null) return refused;
                    // An unanswered prompt is the player's; letting go of the wait (not of the
                    // process) starts the game anyway, and the write may still land later.
                    if (!p.WaitForExit(HeapSetMs))
                        return "The NVIDIA shader heap was not confirmed in " + (HeapSetMs / 1000) + " s; the game is starting anyway and the boat scene can still crash with 0x887A0005.";
                    if (p.ExitCode != 0)
                        return "The NVIDIA shader heap could not be set to " + size + " MiB (exit code " + p.ExitCode + "). The boat scene can still crash with 0x887A0005.";
                }
            }
            catch (Win32Exception) { return refused; }
            return "NVIDIA shader heap raised from " + (now == 0 ? "512" : now.ToString(System.Globalization.CultureInfo.InvariantCulture)) + " MiB to " + size + " MiB.";
        }

        void Busy(bool on)
        {
#if LARP_STATION
            studio.Enabled = !on;
            if (!on)
            {
                play.Text = "Play game   →";
                RefreshProfile();
            }
#endif
            profiles.Enabled = !on;
            play.Enabled = setup.Enabled = !on;
            bar.Visible = on;
            if (!on) bar.Value = 0;
        }

        void Play()
        {
            if (running != null || unpacking != null || preparing) return;
            string exe = Paths.Game();
            if (!File.Exists(exe))
            {
                using (OpenFileDialog d = new OpenFileDialog())
                {
                    d.Title = "The game's exe (game_scarlett_master.exe)";
                    d.Filter = "Game (*.exe)|*.exe|All files (*.*)|*.*";
                    if (d.ShowDialog(this) != DialogResult.OK) return;
                    exe = d.FileName;
                }
                Store.Set("game_exe", exe);
                Store.Save();
            }
            Unpack(exe);
        }

        // Unpacks the program into larp\ (a same-build unpack only checks the files, quickly).
        void Unpack(string exe)
        {
            Busy(true);
#if LARP_STATION
            StationPhase("Preparing files", true);
#endif
            Say("Preparing the program (the first time takes a minute)...");
            BackgroundWorker w = new BackgroundWorker();
            w.WorkerReportsProgress = true;
            w.DoWork += delegate { Payload.Install(Paths.Larp, new Action<int>(w.ReportProgress)); };
            w.ProgressChanged += delegate(object s, ProgressChangedEventArgs e) { bar.Value = Math.Min(100, e.ProgressPercentage); };
            w.RunWorkerCompleted += delegate(object s, RunWorkerCompletedEventArgs e)
            {
                unpacking = null;
                if (e.Error != null)
                {
#if LARP_STATION
                    stationTask = null;
#endif
                    Busy(false);
                    Say("Unpacking failed: " + e.Error.Message + ". If the game is running, close it first.");
                    return;
                }
                Proceed(exe);
            };
            unpacking = w;
            w.RunWorkerAsync();
        }

        void Proceed(string exe)
        {
            string larp = Paths.LarpExe();
#if LARP_STATION
            string task = stationTask;
            stationTask = null;
            if (task == "translate") { Translate(larp, exe); return; }
            if (task == "warm") { Precompile(larp, exe, delegate { Busy(false); }); return; }
#endif
            if (!File.Exists(larp)) { Busy(false); Say("larp.exe is missing after unpacking (" + larp + ")."); return; }
            if (Store.Get("prewarm", "on") == "on") Precompile(larp, exe, delegate { Launch(larp, exe); });
            else Launch(larp, exe);
        }

#if LARP_STATION
        void Translate(string larp, string exe)
        {
            try
            {
                StationPhase("Translating shaders", false);
                Dictionary<string, string> env = Paths.Env();
                string dir = Path.GetDirectoryName(exe);
                string archive = Path.Combine(dir, "shaders.rpf");
                if (!File.Exists(archive)) throw new FileNotFoundException("shaders.rpf was not found next to the game.");
                Directory.CreateDirectory(env["LARP_CACHE_DIR"]);
                Say("Translating shaders. The console shows progress.");
                running = Run.Start(this, larp, "translate \"" + archive + "\"", Paths.Larp, env, true, null, delegate(int code)
                {
                    running = null;
                    Busy(false);
                    Say("Shader translation exited with code " + code + ".");
                });
            }
            catch (Exception e) { Busy(false); Say("Translation could not start: " + e.Message); }
        }
#endif
        // Pre-warm: `larp precompile --if-needed` with the game's shader and module files, in its own console window.
        // `onDone` runs on the UI thread when it ends, however it ends.
        void Precompile(string larp, string exe, Action onDone)
        {
            Busy(true);
#if LARP_STATION
            StationPhase("Warming pipelines", false);
#endif
            StringBuilder args = new StringBuilder("precompile --if-needed");
            if (Store.Get("used_only", "off") == "on") args.Append(" --used-only");
            int jobs = PipelineWorkers();
            // The processor's own worker count when the Launch settings hold none.
            if (jobs <= 0 && ProfileChoice() != "custom") jobs = Cpus.PresetFor(cpu, gpu).Workers;
            if (jobs > 0) args.Append(" --jobs ").Append(jobs);
            string dir = Path.GetDirectoryName(exe);
            foreach (string name in new string[] { "shaders.rpf", Path.GetFileName(exe), "XboxBvhBuilder.dll", "amd_fidelityfx_upscaler_xbox.dll" })
            {
                string f = Path.Combine(dir, name);
                if (File.Exists(f)) args.Append(" \"").Append(f).Append("\"");
            }
            Say("Pre-warming the pipelines (the console window shows the progress). Closing it stops; the game then makes what is missing.");
            try
            {
                Dictionary<string, string> env = Paths.Env();
                Automatic(env);
                Directory.CreateDirectory(env["LARP_CACHE_DIR"]);
                running = Run.Start(this, larp, args.ToString(), Paths.Larp, env, true, null, delegate(int code)
                {
                    running = null;
                    Say(code == 0 ? "Pre-warm done." : "Pre-warm ended with code " + code + "; the game makes what is missing itself.");
                    onDone();
                });
            }
            catch (Exception e)
            {
                running = null;
                Say("Pre-warm could not be started (" + e.Message + ").");
                onDone();
            }
        }

        static int PipelineWorkers()
        {
            int n;
            return int.TryParse(Store.Get("workers", "0"), out n) ? Math.Max(0, Math.Min(64, n)) : 0;
        }

        // The heap first, then the game: reading it prompts for nothing, raising it does, and
        // the prompt is waited on in the background so the window keeps painting and answering.
        void Launch(string larp, string exe)
        {
            preparing = true;
            Busy(true);
#if LARP_STATION
            StationPhase("Checking the NVIDIA shader heap", false);
#endif
            Say("Checking NVIDIA's shader heap...");
            BackgroundWorker w = new BackgroundWorker();
            w.DoWork += delegate(object s, DoWorkEventArgs e) { e.Result = PrepareShaderHeap(larp); };
            w.RunWorkerCompleted += delegate(object s, RunWorkerCompletedEventArgs e)
            {
                preparing = false;
                string said = e.Error != null
                    ? "The NVIDIA shader heap could not be checked (" + e.Error.Message + ")."
                    : e.Result as string;
                if (said != null) Say(said);
                // The game starts either way: an unraised heap is a crash risk, not a reason to stop.
                StartGame(larp, exe);
            };
            w.RunWorkerAsync();
        }

        // The game: `larp run <exe> [--console series-s] [--stream-budget MB] --execute -- [-skipToIIS]`, output to a log.
        void StartGame(string larp, string exe)
        {
            StreamWriter log = null;
            try
            {
                string frameRate = Paths.Option("frame_rate", "60").ToLowerInvariant();
                if (frameRate != "30" && frameRate != "40" && frameRate != "60")
                    throw new InvalidDataException("options.ini: frame_rate is 30, 40 or 60, not " + frameRate);
                string budget = Paths.Option("stream_budget", "default").ToLowerInvariant();

                ApplyProfile();
#if LARP_STATION
                Station.ApplyPending();
#endif
                // The profile may have changed the frame rate read above.
                frameRate = Paths.Option("frame_rate", "60").ToLowerInvariant();

                Dictionary<string, string> env = Paths.Env();
                Directory.CreateDirectory(env["LARP_CACHE_DIR"]);
                Directory.CreateDirectory(env["LARP_DATA_DIR"]);
                Directory.CreateDirectory(Store.LogDir);
                env["LARP_FRAME_RATE"] = frameRate;
                Automatic(env);
#if LARP_STATION
                Station.ConfigureLaunch(env);
#endif
#if LARP_NATIVE_30
                // Benchmark real rendered frames regardless of saved settings.
                env["LARP_FRAME_RATE"] = "30";
                env["LARP_FRAME_GENERATION"] = "off";
#endif
                // Setup's "Detailed log": the layer's own debug lines (pipeline waits, queue and stream episodes).
                if (Store.Get("detail", "off") == "on") env["LARP_LOG"] = "info,larp_gpu=debug,larp_hle=debug";
                int workers = PipelineWorkers();
                if (workers > 0) env["LARP_PIPELINE_WORKERS"] = workers.ToString();

                StringBuilder args = new StringBuilder("run \"").Append(exe).Append("\" --execute");
                args.Append(Store.Get("console", "series-x") == "series-s" ? " --console series-s" : " --console series-x");
#if LARP_STATION
                Station.AddBudgets(args, budget);
#else
                if (budget != "default") args.Append(" --stream-budget ").Append(budget);
#endif
                args.Append(" --");
                if (Store.Get("intro", "off") != "on") args.Append(" -skipToIIS");

                string logPath = Path.Combine(Store.LogDir, "larp-" + DateTime.Now.ToString("yyyyMMdd-HHmmss") + ".log");
                log = new StreamWriter(logPath, false, new UTF8Encoding(false));
                log.AutoFlush = true;
                log.WriteLine("> larp.exe " + args);
                if (ProfileChoice() != "custom")
                {
                    log.WriteLine("> " + Profiles.Describe(gpu, cpu, ram));
                    log.WriteLine("> " + Cpus.Describe(cpu, gpu));
                }
                StreamWriter w = log;
                running = Run.Start(this, larp, args.ToString(), Paths.Larp, env, false, w, delegate(int code)
                {
                    running = null;
                    lock (w) { w.Dispose(); }
                    string closed = "The game closed (code " + code + "). Log: " + logPath;
                    // The pipelines this session needed are in the list only now: make them before the next start.
                    if (Store.Get("postwarm", "on") == "on") Precompile(larp, exe, delegate { Busy(false); Say(closed); });
                    else { Busy(false); Say(closed); }
                });
                Busy(true);
#if LARP_STATION
                StationPhase("Game session active", false);
#endif
                Say("Lyarp is starting (the first start compiles shaders, about 15-20 minutes). Log: " + logPath);
            }
            catch (Exception e)
            {
                if (log != null) log.Dispose();
                running = null;
                Busy(false);
                Say("Lyarp could not be started: " + e.Message);
            }
        }
    }

    // Setup: the game, the pipeline workflow, and the detailed log.
    sealed class SetupForm : Form
    {
        readonly TextBox gameBox = new TextBox();
        readonly RadioButton seriesX = new RadioButton();
        readonly RadioButton seriesS = new RadioButton();
        readonly CheckBox intro = new CheckBox();
        readonly CheckBox detail = new CheckBox();
        readonly CheckBox prewarm = new CheckBox();
        readonly CheckBox usedOnly = new CheckBox();
        readonly CheckBox postwarm = new CheckBox();
        readonly NumericUpDown workers = new NumericUpDown();
        readonly Label status = Look.Caption("", 9f, Look.Dim);
        readonly System.Windows.Forms.Button browse = Look.Btn("Browse...", new Size(96, 30));
        readonly System.Windows.Forms.Button ok = Look.Btn("OK", new Size(96, 34));
        readonly System.Windows.Forms.Button cancel = Look.Btn("Cancel", new Size(96, 34));

        public SetupForm()
        {
            Text = "Lyarp - Setup";
            BackColor = Look.Back;
            ForeColor = Look.Text;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false; MinimizeBox = false;
            StartPosition = FormStartPosition.CenterParent;
            ClientSize = new Size(520, 470);

            // Game
            Label gameTitle = Look.Caption("Game", 12f, Look.Text);
            gameTitle.SetBounds(24, 18, 300, 24);
            gameBox.SetBounds(24, 46, 380, 24);
            gameBox.Text = File.Exists(Paths.Game()) ? Paths.Game() : Path.Combine(Paths.Here, "game_scarlett_master.exe");
            browse.SetBounds(412, 44, 84, 28);
            browse.Click += delegate { PickGame(); };
            seriesX.Text = "Series X";
            seriesX.SetBounds(24, 82, 110, 24);
            seriesX.Checked = Store.Get("console", "series-x") != "series-s";
            seriesS.Text = "Series S (lighter)";
            seriesS.SetBounds(140, 82, 200, 24);
            seriesS.Checked = !seriesX.Checked;
            intro.Text = "Play the intro video";
            intro.SetBounds(24, 112, 220, 24);
            intro.Checked = Store.Get("intro", "off") == "on";
            detail.Text = "Detailed log (for diagnosis)";
            detail.SetBounds(250, 112, 240, 24);
            detail.Checked = Store.Get("detail", "off") == "on";

            // Pipeline workflow
            Label pipeTitle = Look.Caption("Pipeline workflow", 12f, Look.Text);
            pipeTitle.SetBounds(24, 150, 300, 24);
            prewarm.Text = "Pre-warm the pipelines before the game opens";
            prewarm.SetBounds(24, 180, 470, 24);
            prewarm.Checked = Store.Get("prewarm", "on") == "on";
            usedOnly.Text = "Only the pipelines the game used before (faster, a few more stalls later)";
            usedOnly.SetBounds(44, 208, 470, 24);
            usedOnly.Checked = Store.Get("used_only", "off") == "on";
            postwarm.Text = "Pre-warm again after the game closes (the next start then has every pipeline it used)";
            postwarm.SetBounds(24, 236, 480, 24);
            postwarm.Checked = Store.Get("postwarm", "on") == "on";
            Label workersLabel = Look.Caption("Pipeline workers (0 = auto)", 9.5f, Look.Text);
            workersLabel.SetBounds(44, 268, 200, 24);
            workers.SetBounds(250, 266, 60, 24);
            workers.Minimum = 0; workers.Maximum = 64;
            int w;
            workers.Value = int.TryParse(Store.Get("workers", "0"), out w) ? Math.Max(0, Math.Min(64, w)) : 0;
            Label pipeNote = Look.Caption("Pre-warm runs before each Play; it only does work on what changed since the last one.", 8.5f, Look.Dim);
            pipeNote.SetBounds(44, 296, 460, 20);

            status.SetBounds(24, 332, 470, 60);
            ok.SetBounds(316, 404, 96, 34);
            cancel.SetBounds(418, 404, 96, 34);
            ok.Click += delegate { Save(); };
            cancel.Click += delegate { DialogResult = DialogResult.Cancel; Close(); };
            AcceptButton = ok;
            CancelButton = cancel;

            Controls.AddRange(new Control[] { gameTitle, gameBox, browse, seriesX, seriesS, intro, detail,
                pipeTitle, prewarm, usedOnly, postwarm, workersLabel, workers, pipeNote, status, ok, cancel });
#if LARP_STATION
            BackColor = Station.Back;
            gameTitle.Font = Station.DisplayFont(13f);
            pipeTitle.Font = Station.DisplayFont(13f);
            Station.StyleButton(browse, false);
            Station.StyleButton(ok, true);
            Station.StyleButton(cancel, false);
            Station.InstallChrome(this, "Game setup", false);
#endif
        }

        void PickGame()
        {
            using (OpenFileDialog d = new OpenFileDialog())
            {
                d.Title = "The game's exe (game_scarlett_master.exe)";
                d.Filter = "Game (*.exe)|*.exe|All files (*.*)|*.*";
                if (File.Exists(gameBox.Text)) d.FileName = gameBox.Text;
                if (d.ShowDialog(this) == DialogResult.OK) gameBox.Text = d.FileName;
            }
        }

        void Save()
        {
            Store.Set("game_exe", gameBox.Text.Trim());
            Store.Set("console", seriesS.Checked ? "series-s" : "series-x");
            Store.Set("intro", intro.Checked ? "on" : "off");
            Store.Set("detail", detail.Checked ? "on" : "off");
            Store.Set("prewarm", prewarm.Checked ? "on" : "off");
            Store.Set("used_only", usedOnly.Checked ? "on" : "off");
            Store.Set("postwarm", postwarm.Checked ? "on" : "off");
            Store.Set("workers", ((int)workers.Value).ToString());
            Store.Save();
            DialogResult = DialogResult.OK;
            Close();
        }
    }
}
