using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

namespace Larp
{
    sealed class Station : Form
    {
        internal static readonly Color Accent = Color.FromArgb(255, 194, 139);
        internal static readonly Color Back = Color.FromArgb(12, 15, 26);
        internal static readonly Color Surface = Color.FromArgb(25, 29, 46);
        static readonly Color Border = Color.FromArgb(64, 73, 102);
        static readonly Color Muted = Color.FromArgb(173, 194, 214);
        static readonly Color Field = Color.FromArgb(17, 21, 36);
        static readonly Color Hover = Color.FromArgb(43, 48, 72);

        [DllImport("user32.dll")]
        static extern bool SystemParametersInfo(uint action, uint param, out int value, uint flags);

        static bool MotionAllowed()
        {
            int enabled;
            return !SystemInformation.HighContrast && SystemParametersInfo(0x1042, 0, out enabled, 0) && enabled != 0;
        }

        static Color Mix(Color a, Color b, float t)
        {
            return Color.FromArgb((int)(a.R + (b.R - a.R) * t), (int)(a.G + (b.G - a.G) * t), (int)(a.B + (b.B - a.B) * t));
        }

        static GraphicsPath Shape(RectangleF area, float radius)
        {
            float d = Math.Min(radius * 2, Math.Min(area.Width, area.Height));
            GraphicsPath path = new GraphicsPath();
            path.AddArc(area.Left, area.Top, d, d, 180, 90);
            path.AddArc(area.Right - d, area.Top, d, d, 270, 90);
            path.AddArc(area.Right - d, area.Bottom - d, d, d, 0, 90);
            path.AddArc(area.Left, area.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        internal sealed class InkButton : Button
        {
            internal bool Active;
            internal bool CloseIcon;
            internal bool MinIcon;
            internal bool Chevron;
            internal bool Primary;
            bool over, expanded;
            float hover, arrow;
            Timer motion;
            internal InkButton() { DoubleBuffered = true; FlatStyle = FlatStyle.Flat; Cursor = Cursors.Hand; }
            protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); over = true; Animate(); }
            protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); over = false; Animate(); }
            internal void SetExpanded(bool value) { expanded = value; Animate(); }
            void Animate()
            {
                if (!MotionAllowed())
                {
                    if (motion != null) motion.Stop();
                    hover = over ? 1 : 0;
                    arrow = expanded ? 1 : 0;
                    Invalidate();
                    return;
                }
                if (motion == null)
                {
                    motion = new Timer { Interval = 16 };
                    motion.Tick += delegate
                    {
                        hover = Step(hover, over ? 1 : 0);
                        arrow = Step(arrow, expanded ? 1 : 0);
                        Invalidate();
                        if (hover == (over ? 1 : 0) && arrow == (expanded ? 1 : 0)) motion.Stop();
                    };
                }
                motion.Start();
            }
            static float Step(float current, float target)
            {
                float delta = target - current;
                return Math.Abs(delta) < .04f ? target : current + delta * .37f;
            }
            protected override void Dispose(bool disposing) { if (disposing && motion != null) motion.Dispose(); base.Dispose(disposing); }
            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                using (SolidBrush bg = new SolidBrush(Parent == null ? Back : Parent.BackColor)) g.FillRectangle(bg, ClientRectangle);
                g.SmoothingMode = SmoothingMode.AntiAlias;
                if (Width < 3 || Height < 3) return;
                bool caption = CloseIcon || MinIcon;
                Color fill = Mix(caption ? Surface : Active ? Hover : Field, CloseIcon ? Color.FromArgb(113, 43, 56) : Hover, hover);
                if (Primary && Enabled) fill = Mix(Accent, Color.FromArgb(255, 226, 189), hover);
                if (!caption || hover > 0 || Focused)
                    using (GraphicsPath shape = Shape(new RectangleF(1, 1, Width - 2, Height - 2), 8))
                    using (SolidBrush brush = new SolidBrush(fill))
                    using (Pen edge = new Pen(Focused || Active || Primary ? Accent : Border))
                    {
                        g.FillPath(brush, shape);
                        if (!caption || Focused) g.DrawPath(edge, shape);
                    }
                Color ink = !Enabled ? Muted : Primary ? Back : Active ? Accent : Look.Text;
                int x = Width / 2, y = Height / 2;
                if (caption)
                {
                    using (Pen pen = new Pen(ink, 1.5f))
                    {
                        if (CloseIcon)
                        {
                            g.DrawLine(pen, x - 4, y - 4, x + 4, y + 4);
                            g.DrawLine(pen, x - 4, y + 4, x + 4, y - 4);
                        }
                        else g.DrawLine(pen, x - 4, y + 2, x + 4, y + 2);
                    }
                    return;
                }
                Rectangle text = Chevron ? new Rectangle(11, 0, Math.Max(1, Width - 36), Height) : ClientRectangle;
                TextRenderer.DrawText(g, Text, Font, text, ink, TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis |
                    TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter |
                    (Chevron ? TextFormatFlags.Left : TextFormatFlags.HorizontalCenter));
                if (Chevron)
                    using (Pen pen = new Pen(Accent, 1.5f))
                    {
                        float tip = 2 - 4 * arrow;
                        g.DrawLines(pen, new[] { new PointF(Width - 19, y - tip), new PointF(Width - 15, y + tip), new PointF(Width - 11, y - tip) });
                    }
            }
        }

        internal sealed class Choice : Control
        {
            internal readonly List<object> Items = new List<object>();
            readonly InkButton button = new InkButton { Dock = DockStyle.Fill, Chevron = true };
            readonly ContextMenuStrip menu = new ContextMenuStrip { ShowCheckMargin = false, ShowImageMargin = false };
            int index = -1;
            internal event EventHandler SelectedIndexChanged;
            internal int SelectedIndex
            {
                get { return index; }
                set
                {
                    if (value == index) return;
                    index = value >= 0 && value < Items.Count ? value : -1;
                    button.Text = Display(SelectedItem);
                    if (SelectedIndexChanged != null) SelectedIndexChanged(this, EventArgs.Empty);
                }
            }
            internal object SelectedItem { get { return index < 0 ? null : Items[index]; } }
            public new string AccessibleName { get { return base.AccessibleName; } set { base.AccessibleName = button.AccessibleName = value; } }
            internal Choice()
            {
                BackColor = Surface;
                button.UseMnemonic = false;
                button.Click += delegate { Open(); };
                button.KeyDown += delegate(object sender, KeyEventArgs e)
                {
                    if (e.KeyCode != Keys.Up && e.KeyCode != Keys.Down && e.KeyCode != Keys.F4) return;
                    if (e.Alt || e.KeyCode == Keys.F4) Open();
                    else if (Items.Count > 0)
                        SelectedIndex = Math.Max(0, Math.Min(Items.Count - 1, index + (e.KeyCode == Keys.Up ? -1 : 1)));
                    e.Handled = e.SuppressKeyPress = true;
                };
                menu.Renderer = new ToolStripProfessionalRenderer(new MenuColors()) { RoundedEdges = false };
                menu.BackColor = Field;
                menu.ForeColor = Look.Text;
                menu.Opened += delegate { button.SetExpanded(true); };
                menu.Closed += delegate { button.SetExpanded(false); };
                Controls.Add(button);
            }
            static string Display(object value)
            {
                string s = Convert.ToString(value);
                if (s == "default") return "Default";
                if (s == "profile") return "Use profile";
                return s;
            }
            void Open()
            {
                button.AccessibleName = AccessibleName;
                while (menu.Items.Count != 0)
                {
                    ToolStripItem old = menu.Items[0];
                    menu.Items.RemoveAt(0);
                    old.Dispose();
                }
                menu.MinimumSize = new Size(Width, 0);
                for (int i = 0; i < Items.Count; i++)
                {
                    int choice = i;
                    ToolStripMenuItem item = new ToolStripMenuItem((i == index ? "✓   " : "      ") + Display(Items[i]));
                    item.ForeColor = i == index ? Accent : Look.Text;
                    item.Click += delegate { SelectedIndex = choice; };
                    menu.Items.Add(item);
                }
                if (Items.Count != 0)
                {
                    menu.Show(this, new Point(0, Height));
                    if (index >= 0) menu.Items[index].Select();
                }
            }
            protected override void Dispose(bool disposing) { if (disposing) menu.Dispose(); base.Dispose(disposing); }
        }

        sealed class MenuColors : ProfessionalColorTable
        {
            public override Color ToolStripDropDownBackground { get { return Field; } }
            public override Color MenuBorder { get { return Border; } }
            public override Color MenuItemBorder { get { return Border; } }
            public override Color MenuItemSelected { get { return Hover; } }
        }

        sealed class Pages : Panel
        {
            readonly Panel body = new Panel { Dock = DockStyle.Fill };
            readonly FlowLayoutPanel nav = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 49, Padding = new Padding(10, 5, 0, 0) };
            readonly List<InkButton> links = new List<InkButton>();
            readonly List<Panel> pages = new List<Panel>();
            internal Pages()
            {
                Dock = DockStyle.Fill;
                BackColor = Back;
                Controls.Add(body);
                Controls.Add(nav);
            }
            internal Panel Add(string name)
            {
                Panel page = new Panel { Dock = DockStyle.Fill, BackColor = Back, Visible = false, Name = name };
                InkButton tab = new InkButton { Text = name, Size = new Size(132, 34), Font = DisplayFont(10f) };
                links.Add(tab);
                pages.Add(page);
                body.Controls.Add(page);
                nav.Controls.Add(tab);
                tab.Click += delegate { SelectPage(pages.IndexOf(page)); };
                if (pages.Count == 1) SelectPage(0);
                return page;
            }
            internal void SelectPage(int selected)
            {
                for (int i = 0; i < pages.Count; i++)
                {
                    pages[i].Visible = i == selected;
                    links[i].Active = i == selected;
                    links[i].Invalidate();
                }
            }
        }

        internal static Font DisplayFont(float size)
        {
            Font font = new Font("Bahnschrift", size, FontStyle.Regular);
            if (font.Name == "Bahnschrift") return font;
            font.Dispose();
            return new Font("Segoe UI Semibold", size);
        }

        internal static void Round(Control control, int radius)
        {
            EventHandler update = delegate
            {
                int d = Math.Min(radius * 2, Math.Min(control.Width, control.Height));
                if (d < 2) return;
                float right = control.Width - d, bottom = control.Height - d;
                using (GraphicsPath path = new GraphicsPath())
                {
                    path.AddArc(0, 0, d, d, 180, 90);
                    path.AddArc(right, 0, d, d, 270, 90);
                    path.AddArc(right, bottom, d, d, 0, 90);
                    path.AddArc(0, bottom, d, d, 90, 90);
                    path.CloseFigure();
                    control.Region = new Region(path);
                }
            };
            control.SizeChanged += update;
            update(control, EventArgs.Empty);
        }

        [DllImport("user32.dll")]
        static extern bool ReleaseCapture();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

        internal static void InstallChrome(Form form, string section, bool minimize, bool resizable = false)
        {
            const int height = 44;
            Size previousSize = form.ClientSize;
            Panel content = new Panel { Dock = DockStyle.Fill };
            content.Size = previousSize;
            Control[] children = new Control[form.Controls.Count];
            form.Controls.CopyTo(children, 0);
            form.SuspendLayout();
            content.SuspendLayout();
            content.Controls.AddRange(children);
            form.FormBorderStyle = FormBorderStyle.None;
            form.ClientSize = new Size(previousSize.Width, previousSize.Height + height);
            Panel chrome = new Panel { Name = "StationTitleBar", Height = height, Dock = DockStyle.Top, BackColor = Surface };
            Label caption = new Label { Text = section.Length == 0 ? "LARP STATION" : "LARP STATION   /   " + section.ToUpperInvariant(), Font = DisplayFont(10.5f),
                Location = new Point(17, 0), Size = new Size(section.Length == 0 ? 135 : 345, height), TextAlign = ContentAlignment.MiddleLeft, ForeColor = Accent };
            MouseEventHandler drag = delegate(object sender, MouseEventArgs e)
            {
                if (e.Button != MouseButtons.Left) return;
                ReleaseCapture();
                SendMessage(form.Handle, 0x00A1, new IntPtr(2), IntPtr.Zero); // WM_NCLBUTTONDOWN, HTCAPTION
            };
            chrome.MouseDown += drag;
            caption.MouseDown += drag;
            chrome.Controls.Add(caption);
            Button close = CaptionButton("×", "Close window");
            close.Click += delegate { form.Close(); };
            close.FlatAppearance.MouseOverBackColor = Color.FromArgb(153, 57, 65);
            close.FlatAppearance.MouseDownBackColor = Color.FromArgb(130, 46, 54);
            chrome.Controls.Add(close);
            Button min = null;
            if (minimize)
            {
                min = CaptionButton("−", "Minimize window");
                min.Click += delegate { form.WindowState = FormWindowState.Minimized; };
                chrome.Controls.Add(min);
            }
            Action arrange = delegate
            {
                close.Location = new Point(chrome.ClientSize.Width - 46, 6);
                if (min != null) min.Location = new Point(chrome.ClientSize.Width - 87, 6);
            };
            chrome.SizeChanged += delegate { arrange(); };
            form.Controls.Add(content);
            form.Controls.Add(chrome);
            if (resizable) AddResizeGrip(content, form);
            Round(form, 14);
            content.ResumeLayout(true);
            form.ResumeLayout(true);
            arrange();
        }

        static Button CaptionButton(string text, string name)
        {
            return new InkButton { Size = new Size(37, 32), AccessibleName = name, CloseIcon = text == "×", MinIcon = text == "−" };
        }

        static void AddResizeGrip(Panel content, Form form)
        {
            Label grip = new Label { Text = "◢", ForeColor = Muted, Cursor = Cursors.SizeNWSE, Size = new Size(19, 19),
                Anchor = AnchorStyles.Right | AnchorStyles.Bottom, TextAlign = ContentAlignment.MiddleCenter,
                Location = new Point(content.ClientSize.Width - 22, content.ClientSize.Height - 21) };
            Point origin = Point.Empty;
            Size start = Size.Empty;
            grip.MouseDown += delegate(object sender, MouseEventArgs e)
            {
                if (e.Button != MouseButtons.Left) return;
                origin = Cursor.Position;
                start = form.Size;
                grip.Capture = true;
            };
            grip.MouseMove += delegate
            {
                if (!grip.Capture) return;
                Point now = Cursor.Position;
                form.Size = new Size(Math.Max(form.MinimumSize.Width, start.Width + now.X - origin.X),
                    Math.Max(form.MinimumSize.Height, start.Height + now.Y - origin.Y));
            };
            grip.MouseUp += delegate { grip.Capture = false; };
            content.Controls.Add(grip);
            grip.BringToFront();
        }

        internal static void Heading(Control parent, string text, int x, int y)
        {
            Label label = Look.Caption(text, 9f, Muted);
            label.Font = DisplayFont(9.5f);
            label.SetBounds(x, y, 320, 22);
            parent.Controls.Add(label);
        }

        internal static void StyleButton(Button button, bool primary)
        {
            InkButton ink = button as InkButton;
            if (ink != null) { ink.Primary = primary; return; }
            button.BackColor = primary ? Accent : Color.FromArgb(28, 45, 65);
            button.ForeColor = primary ? Back : Look.Text;
            button.FlatAppearance.BorderSize = 1;
            button.FlatAppearance.BorderColor = primary ? Accent : Border;
            button.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(255, 212, 168) : Color.FromArgb(41, 64, 88);
            button.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(234, 156, 98) : Border;
            Round(button, 9);
        }

        internal sealed class Banner : Panel
        {
            readonly Timer intro = new Timer { Interval = 16 };
            readonly Stopwatch clock = new Stopwatch();
            float phase = 1;
            internal Banner()
            {
                DoubleBuffered = true;
                ResizeRedraw = true;
                intro.Tick += delegate
                {
                    phase = Math.Min(1f, clock.ElapsedMilliseconds / 800f);
                    Invalidate();
                    if (phase == 1) intro.Stop();
                };
            }
            internal void PlayIntro()
            {
                if (!MotionAllowed()) return;
                phase = 0;
                clock.Restart();
                intro.Start();
            }
            protected override void Dispose(bool disposing) { if (disposing) intro.Dispose(); base.Dispose(disposing); }

            protected override void OnPaintBackground(PaintEventArgs e)
            {
                Rectangle area = ClientRectangle;
                if (area.Width < 2 || area.Height < 2) return;
                using (LinearGradientBrush gradient = new LinearGradientBrush(area,
                    Color.FromArgb(16, 20, 39), Color.FromArgb(87, 50, 79), 9f))
                    e.Graphics.FillRectangle(gradient, area);
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                float x = area.Width * .79f, y = area.Height * .42f;
                float horizon = area.Height * .76f;
                using (GraphicsPath halo = new GraphicsPath())
                {
                    halo.AddEllipse(x - 148, y - 100, 296, 200);
                    using (PathGradientBrush glow = new PathGradientBrush(halo))
                    {
                        glow.CenterColor = Color.FromArgb(155, 255, 148, 111);
                        glow.SurroundColors = new[] { Color.Transparent };
                        g.FillPath(glow, halo);
                    }
                }
                using (Pen grid = new Pen(Color.FromArgb(24, 205, 229, 244)))
                using (Pen orbit = new Pen(Color.FromArgb(117, 176, 215, 238)))
                using (Pen highlight = new Pen(Accent, 2))
                using (SolidBrush copper = new SolidBrush(Accent))
                {
                    float r = area.Height * .25f;
                    RectangleF sun = new RectangleF(x - r, y - r, r * 2, r * 2);
                    using (LinearGradientBrush solar = new LinearGradientBrush(sun, Accent, Color.FromArgb(190, 93, 105), 90f))
                        g.FillEllipse(solar, sun);
                    g.DrawEllipse(orbit, x - r * 1.42f, y - r * 1.42f, r * 2.84f, r * 2.84f);
                    for (int i = 1; i <= 5; i++)
                        g.DrawLine(orbit, x - r * .55f, y + i * r / 7, x + r * .55f, y + i * r / 7);
                    float w = area.Width;
                    DrawSkyline(g, area, horizon);
                    using (SolidBrush ridge = new SolidBrush(Color.FromArgb(24, 25, 47)))
                        g.FillPolygon(ridge, new[] { new PointF(w * .39f, horizon + 25), new PointF(w * .57f, horizon - 9),
                            new PointF(w * .68f, horizon + 1), new PointF(w * .84f, horizon - 21), new PointF(w, horizon - 2),
                            new PointF(w, area.Height), new PointF(w * .36f, area.Height) });
                    for (int i = -5; i <= 6; i++) g.DrawLine(grid, x + i * 10, horizon, x + i * 70, area.Height);
                    for (int i = 1; i <= 4; i++) g.DrawLine(grid, w * .50f, horizon + i * i * 2, w, horizon + i * i * 2);
                    double ease = 1 - Math.Pow(1 - phase, 3);
                    double angle = -2.45 + ease * 1.7;
                    g.FillEllipse(copper, x + (float)Math.Cos(angle) * r * 1.42f - 3, y + (float)Math.Sin(angle) * r * 1.42f - 3, 7, 7);
                    g.FillRectangle(copper, 0, area.Height - 3, area.Width * .1f, 3);
                }
            }

            static void DrawSkyline(Graphics g, Rectangle area, float horizon)
            {
                int start = area.Width * 49 / 100;
                using (SolidBrush tower = new SolidBrush(Color.FromArgb(176, 42, 32, 60)))
                using (SolidBrush light = new SolidBrush(Color.FromArgb(118, 255, 169, 135)))
                using (Pen antenna = new Pen(Color.FromArgb(148, 236, 160, 151)))
                {
                    for (int i = 0, left = start; left < area.Width; i++)
                    {
                        int width = 16 + i * 23 % 35;
                        int height = area.Height * (11 + i * 17 % 24) / 100;
                        float top = horizon - height;
                        g.FillRectangle(tower, left, top, width, height + 2);
                        g.FillRectangle(tower, left + width / 4, top - 5, width / 2, 5);
                        if (i % 4 == 2) g.DrawLine(antenna, left + width / 2, top - 17, left + width / 2, top - 5);
                        for (int y = 11; y < height - 4; y += 9)
                            for (int x = 5; x < width - 4; x += 7)
                                if ((i * 11 + x * 3 + y) % 7 < 3) g.FillRectangle(light, left + x, top + y, 2, 3);
                        left += width + 4 + i % 5;
                    }
                }
            }
        }
        static string Settings { get { return Path.Combine(Paths.Larp, @"data\7952987A\settings.ini"); } }
        static readonly string PendingPrefix = "station_visual_";
        readonly List<Row> rows = new List<Row>();
        readonly List<Row> visuals = new List<Row>();
        readonly Dictionary<string, string> saved = new Dictionary<string, string>();
        readonly TextBox cache = new TextBox();
        readonly Choice category = new Choice();
        readonly TextBox search = new TextBox();
        readonly Label count = new Label();
        public string Task { get; private set; }

        sealed class Row
        {
            public string Key, Label, Group, Original;
            public bool Engine;
            public Panel Panel;
            public Choice Box;
            public string Value { get { return (string)Box.SelectedItem; } }
        }

        static List<string[]> Catalog()
        {
            List<string[]> rows = new List<string[]>();
            using (StreamReader r = new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("station-settings.tsv")))
            {
                for (string line; (line = r.ReadLine()) != null;)
                {
                    string[] parts = line.Split('\t');
                    if (parts.Length == 4) rows.Add(parts);
                }
            }
            return rows;
        }

        // The adapter the launch options are gated on, set by the launcher
        // before ConfigureLaunch so a run that never opened this dialog
        // still gets the right vendor variables.
        internal static Gpu Adapter;

        public Station(Gpu gpu, Cpu cpu, Ram ram, int initialPage)
        {
            Adapter = gpu;
            Text = "LARP Station / Graphics & tools";
            Font = new Font("Segoe UI", 10f);
            BackColor = Back;
            ForeColor = Look.Text;
            StartPosition = FormStartPosition.CenterParent;
            ClientSize = new Size(760, 615);
            MinimumSize = new Size(615, 455);
            if (File.Exists(Settings))
                foreach (string item in File.ReadLines(Settings))
                {
                    string line = item.Split(';', '#')[0];
                    int eq = line.IndexOf('=');
                    if (eq > 0) saved[line.Substring(0, eq).Trim()] = line.Substring(eq + 1).Trim();
                }
            string choice = Store.Get("profile", "auto");
            if (choice != "custom" && Store.Get("profile_applied", "") != Profiles.ProfileMark(choice, gpu, Paths.Larp))
            {
                Tier tier = Profiles.SelectedTier(choice, gpu);
                foreach (KeyValuePair<string, string> setting in Profiles.SettingsFor(choice, tier, gpu, cpu, ram, Screen.PrimaryScreen.Bounds.Height))
                    saved[setting.Key] = setting.Value;
            }
            Panel header = new Panel { Dock = DockStyle.Top, Height = 84, Padding = new Padding(17, 8, 17, 6) };
            Label name = new Label { Dock = DockStyle.Top, Height = 36, Text = "Launch settings", ForeColor = Accent, Font = DisplayFont(21f) };
            Label hardware = new Label { Dock = DockStyle.Fill, AutoEllipsis = true,
                Text = (gpu == null ? "Graphics adapter unknown" : gpu.ToString()) + "  /  "
                    + (cpu == null ? Environment.ProcessorCount + " CPU threads" : cpu.Label) + "  /  "
                    + (ram == null ? "memory unknown" : ram.ToString()) + "  /  Auto tier: " + Profiles.Recommend(gpu) };
            header.Controls.Add(hardware);
            header.Controls.Add(name);
            Pages tabs = new Pages();
            FlowLayoutPanel essentials = Page(tabs, "Play");
            Add(essentials, "console", "Console profile", "series-s|series-x", "series-x", false, "");
            Add(essentials, "station_native", "30 rendered FPS mode (no frame generation)", "on|off", "on", false, "");
            Add(essentials, "station_fps", "FPS cap (when 30 FPS mode is off)", "profile|30|40|60|120", "profile", false, "");
            Add(essentials, "station_display", "Window mode", "default|windowed|borderless|fullscreen", "default", false, "");
            Add(essentials, "station_panel", "Performance HUD at startup", "default|0|mini|medium", "default", false, "");
            Add(essentials, "station_prompts", "Button prompts", "default|auto|keys|xbox|playstation", "default", false, "");
            FlowLayoutPanel engine = Page(tabs, "Engine");
            Add(engine, "station_camera", "Driving camera auto-center (1 = stock, 0 = off)", "default|auto|1|0", "default", false, "");
            Add(engine, "station_heap", "Descriptor heap", "default|auto|portable|uncapped", "default", false, "");
            Add(engine, "station_stream", "Title streaming pool (MiB)", "default|2000|3000|4000|5000|6000", "default", false, "");
            Add(engine, "station_card", "GPU allocation target (MiB)", "default|4096|6144|8192|10240|12288", "default", false, "");
            Add(engine, "station_workers", "Render recording workers", "default|5|6|7|8", "default", false, "");
            Add(engine, "station_preload_threads", "Pipeline compile workers", "default|2|4|6|8|10|12|max", "default", false, "");
            Add(engine, "station_pipeline_hold", "Hold at the menu for pipelines (seconds)", "default|0|60|120|300", "default", false, "");
            Add(engine, "station_pipeline_hold_priority", "Pipeline worker priority during the hold", "default|normal|below", "default", false, "");
            Add(engine, "station_preload", "Preload run: build the pipeline cache, then quit", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_workers", "DirectStorage workers", "default|4|6|8", "default", false, "");
            Add(engine, "station_kept_mips", "Unused mip ceiling (MiB)", "default|0|128|256|384|512", "default", false, "");
            Add(engine, "station_rebar", "Resizable BAR", "auto|on|off", "auto", false, "");
            Add(engine, "station_rebar_mb", "Mapped shadow limit (MiB)", "auto|256|512|1024|2048|4096|6144", "auto", false, "");
            Add(engine, "station_descriptor_stripes", "Descriptor slot locks", "default|0|1|2", "default", false, "");
            Add(engine, "station_even_pacing", "Even frame pacing", "default|1|0", "default", false, "");
            Add(engine, "station_antilag", "AMD Anti-Lag 2", "default|1|0", "default", false, "");
            Add(engine, "station_memory_saver", "Release idle host copies early", "default|1|0", "default", false, "");
            Add(engine, "station_watchdog", "Title watchdog quit on long stall", "default|0", "default", false, "");
            Add(engine, "station_card_times", "GPU component timings", "default|1|0", "default", false, "");
            Add(engine, "station_component_ms", "Component elapsed timings", "default|1|0", "default", false, "");
            Add(engine, "station_buffer_ahead", "Buffer preparation ahead", "default|report|1|0", "default", false, "");
            Add(engine, "station_copy_batch", "Copy submission batching", "default|1|0", "default", false, "");
            Add(engine, "station_compile_async", "Skip first non-lasting draw during pipeline compilation", "default|1|0", "default", false, "");
            Add(engine, "station_driver_cache_trim", "Trim process working set after pipeline warmup", "default|1|0", "default", false, "");
            Add(engine, "station_pager_sample", "Sample streaming allocation refusals", "default|1|0", "default", false, "");
            Add(engine, "station_pager_early_estimate", "Estimate streaming maps before pager lock", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_follower_count", "Fast merged-read capacity checks", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_single_pass", "Single-pass storage scheduling", "default|1|0", "default", false, "");
            Note(engine, "EXPERIMENTAL  /  Restart required. Runtime behavior is unvalidated.");
            Add(engine, "station_reuse_preset", "Experimental paths preset *", "off|on", "off", false, "");
            Add(engine, "station_wc_read", "Write-combined snapshot reads *", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_reuse_plain", "Reuse plain storage buffers *", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_reuse_intermediate", "Reuse decode intermediate buffers *", "default|1|0", "default", false, "");
            Add(engine, "station_dstorage_reuse_source", "Reuse compressed source buffers *", "default|1|0", "default", false, "");
            Add(engine, "station_dsp_skip_silence", "Skip silent convolution blocks *", "default|1|0", "default", false, "");
            Add(engine, "station_barrier_dedup", "Deduplicate global barriers *", "default|1|0", "default", false, "");
            Add(engine, "station_pipeline_prewarm", "Pipeline prewarm selection *", "default|used|all|auto|off", "default", false, "");
            Add(engine, "station_aspect", "Presentation aspect *", "default|letterbox|stretch", "default", false, "");
            Add(engine, "station_frame_line", "Frame diagnostics log", "default|1|0", "default", false, "");
            Note(engine, "CRASH DIAGNOSTICS  /  Restart the game after changing these options");
            Add(engine, "station_dred", "DRED breadcrumbs and GPU page faults", "off|on", "off", false, "");
            Add(engine, "station_d3d_debug", "D3D12 debug layer", "off|on", "off", false, "");
            Add(engine, "station_d3d_gbv", "GPU-based validation (also enables debug layer)", "off|on", "off", false, "");
            Note(engine, "DRED reports device removal in session logs. The debug layer requires Windows Graphics Tools; GPU validation can substantially reduce performance.");

            FlowLayoutPanel nvidia = Page(tabs, "NVIDIA");
            Note(nvidia, "Restart the game after changing these. Options marked NVIDIA only appear on an NVIDIA adapter.");
            Add(nvidia, "station_upscaler", "Upscaler", "default|dlss|dittosr", "dlss", true, "Upscaling");
            Add(nvidia, "station_upscaler_scale", "Render scale while upscaling", "default|native|ultra quality|quality|balanced|performance|ultra performance", "balanced", true, "Upscaling");
            Add(nvidia, "station_frame_generator", "Frame generator", "default|dlss", "dlss", true, "Upscaling");
            Add(nvidia, "station_frame_generation", "Frame generation", "default|off|2x|3x|4x|5x|6x", "default", true, "Upscaling");
            Add(nvidia, "station_dlss_preset", "DLSS preset (NVIDIA only)", "default|A|B|C|D|E|F|J|K|L|M", "default", true, "Upscaling");
            Add(nvidia, "station_dlss_jitter", "DLSS jitter sign (NVIDIA only)", "default|negate", "default", true, "Upscaling");
            Add(nvidia, "station_dlss_log", "NGX library log lines (NVIDIA only)", "default|1|0", "default", true, "Upscaling");
            Add(nvidia, "station_fg_backend", "DLSS frame generation backend (NVIDIA only)", "default|ngx|streamline", "default", true, "Upscaling");
            Add(nvidia, "station_reflex", "NVIDIA Reflex", "default|on|boost|off", "on", true, "Latency");
            Add(nvidia, "station_reflex_sleep", "Reflex pre-tick CPU sleep (NVIDIA only)", "default|1|0", "default", true, "Latency");
            Add(nvidia, "station_cvv", "NVAPI CPU-visible VRAM (NVIDIA only)", "default|off|on", "default", true, "Memory");
            Add(nvidia, "station_wave_audit", "Shader wave-path audit log", "default|1|0", "default", true, "Diagnostics");
            Note(nvidia, "Reflex boost holds the card at its highest clock. Streamline needs sl.interposer.dll beside larp.exe. The wave audit logs up to 256 translation lookups with LARP_SHADER_WAVE_AUDIT=1.");

            Panel visualTab = tabs.Add("Visuals");
            FlowLayoutPanel visualList = List();
            visualList.Name = "VisualSettings";
            Panel filter = new Panel { Dock = DockStyle.Top, Height = 48 };
            category.AccessibleName = "Visual setting category";
            category.Items.AddRange(new object[] { "All", "Display & post", "Shadows & RT", "Lighting & atmosphere", "Water & surfaces", "World & streaming" });
            category.SelectedIndex = 0;
            category.SetBounds(10, 9, 193, 29);
            search.SetBounds(212, 9, 232, 29);
            search.AccessibleName = "Search visual settings";
            count.SetBounds(456, 11, 205, 27);
            search.BorderStyle = BorderStyle.FixedSingle;
            search.BackColor = Surface;
            search.ForeColor = Look.Text;
            count.ForeColor = Muted;
            filter.Controls.AddRange(new Control[] { category, search, count });
            visualTab.Controls.Add(ScrollHost(visualList));
            visualTab.Controls.Add(filter);
            foreach (string[] data in Catalog())
            {
                string key = data[0];
                if (key == "frame_rate") continue;
                string caption = data[1] + "  [" + data[2] + "]";
                bool basic = Array.IndexOf(new[] { "resolution", "upscaler", "upscaler_mode", "upscaler_sharpening", "frame_generation", "frame_generator", "texture_detail" }, key) >= 0;
                Add(basic ? essentials : visualList, key, caption, "default|" + data[3], "default", true, Group(key));
            }
            search.TextChanged += delegate { Filter(); };
            category.SelectedIndexChanged += delegate { Filter(); };
            Add(visualList, "station_shadow_cascades", "Tiled cascade shader  [native / bundled replacement / off]",
                "default|1|0", "default", false, "Shadows & RT");
            Filter();

            FlowLayoutPanel tools = Page(tabs, "Cache & runtimes");
            Add(tools, "prewarm", "Warm before entering the game", "on|off", "on", false, "");
            Add(tools, "used_only", "Warm only previously used pipelines", "on|off", "off", false, "");
            Add(tools, "postwarm", "Warm after quitting", "on|off", "on", false, "");
            Note(tools, "CACHE LOCATION  /  Leave blank to use the engine default");
            Panel pathRow = new Panel { Height = 40, Padding = new Padding(12, 10, 12, 0), BackColor = Field };
            pathRow.Width = Math.Max(390, tools.ClientSize.Width - 41);
            tools.SizeChanged += delegate { pathRow.Width = Math.Max(390, tools.ClientSize.Width - 41); };
            Round(pathRow, 9);
            cache.Dock = DockStyle.Top;
            cache.BackColor = Field;
            cache.ForeColor = Look.Text;
            cache.BorderStyle = BorderStyle.None;
            cache.AccessibleName = "Pipeline cache folder";
            cache.Text = Store.Get("station_cache", "");
            pathRow.Controls.Add(cache);
            tools.Controls.Add(pathRow);
            Tool(tools, "Choose cache folder", delegate {
                using (FolderBrowserDialog dlg = new FolderBrowserDialog())
                {
                    if (Directory.Exists(cache.Text)) dlg.SelectedPath = cache.Text;
                    if (dlg.ShowDialog(this) == DialogResult.OK) cache.Text = dlg.SelectedPath;
                }
            });
            Note(tools, "SHADER MAINTENANCE");
            Tool(tools, "Warm recorded pipelines", delegate { SaveAndClose("warm"); });
            Tool(tools, "Pre-translate shaders.rpf", delegate { SaveAndClose("translate"); });
            Tool(tools, "Open cache folder", delegate {
                try
                {
                    string target = cache.Text.Trim();
                    if (target.Length == 0) target = Path.Combine(Paths.Larp, "cache");
                    target = Path.GetFullPath(target);
                    Directory.CreateDirectory(target);
                    Process.Start(target);
                }
                catch (Exception e) { MessageBox.Show(this, e.Message, Text); }
            });
            string bin = Path.Combine(Paths.Larp, "bin");
            Note(tools, File.Exists(Path.Combine(bin, "larp.exe"))
                ? "Runtime files: inspect the unpacked build folder."
                : "Runtimes are unpacked from this launcher on first Play or cache task.");
            Tool(tools, "Open installed runtime files", delegate {
                if (Directory.Exists(bin)) Process.Start(bin);
                else MessageBox.Show(this, "Start Play or a cache task to unpack the bundled runtime.", Text);
            });

            Panel foot = new Panel { Height = 55, Dock = DockStyle.Bottom, BackColor = Surface };
            Button apply = new InkButton { Text = "Save settings", Size = new Size(139, 36) };
            StyleButton(apply, true);
            apply.Left = 15;
            apply.Top = 9;
            apply.Click += delegate { SaveAndClose(null); };
            Button cancel = new InkButton { Text = "Cancel", Size = new Size(95, 36) };
            StyleButton(cancel, false);
            cancel.Location = new Point(162, 9);
            cancel.DialogResult = DialogResult.Cancel;
            Label hint = new Label { Text = "Applies at next launch.  F1: Xbox Guide.  *: experimental.", AutoSize = true,
                Location = new Point(272, 17), ForeColor = Look.Dim };
            foot.Controls.AddRange(new Control[] { apply, cancel, hint });
            Controls.Add(tabs);
            Controls.Add(foot);
            Controls.Add(header);
            CancelButton = cancel;
            tabs.SelectPage(initialPage >= 0 && initialPage <= 3 ? initialPage : 0);
            InstallChrome(this, "Graphics & tools", false, true);
        }

        static FlowLayoutPanel List()
        {
            return new FlowLayoutPanel { BackColor = Back, ForeColor = Look.Text, Dock = DockStyle.Fill,
                AutoScroll = true, FlowDirection = FlowDirection.TopDown, WrapContents = false, Padding = new Padding(8) };
        }

        static FlowLayoutPanel Page(Pages tabs, string name)
        {
            Panel page = tabs.Add(name);
            FlowLayoutPanel list = List();
            page.Controls.Add(ScrollHost(list));
            return list;
        }

        static Panel ScrollHost(FlowLayoutPanel list)
        {
            Panel host = new Panel { Dock = DockStyle.Fill, BackColor = Back, Name = list.Name };
            host.Controls.Add(list);
            Control rail = new ScrollRail(list);
            host.Controls.Add(rail);
            rail.BringToFront();
            Action placeRail = delegate
            {
                rail.SetBounds(host.ClientSize.Width - rail.Width, 0, rail.Width, host.ClientSize.Height);
            };
            host.SizeChanged += delegate { placeRail(); };
            placeRail();
            return host;
        }

        sealed class ScrollRail : Control
        {
            readonly FlowLayoutPanel list;
            int offset;
            internal ScrollRail(FlowLayoutPanel list)
            {
                this.list = list;
                Width = SystemInformation.VerticalScrollBarWidth;
                DoubleBuffered = true;
                TabStop = false;
                AccessibleName = "Settings scroll bar";
                list.Layout += delegate { Invalidate(); };
                list.Scroll += delegate { Invalidate(); };
                list.MouseWheel += delegate { Invalidate(); };
            }
            int Range { get { return list.VerticalScroll.Visible ? Math.Max(0, list.VerticalScroll.Maximum - list.VerticalScroll.LargeChange + 1) : 0; } }
            Rectangle Thumb()
            {
                int range = Range;
                if (range == 0 || Height < 28) return Rectangle.Empty;
                int track = Height - 12;
                int size = Math.Min(track, Math.Max(24, (int)((long)track * list.ClientSize.Height / (list.ClientSize.Height + range))));
                int y = 6 + (int)((long)(track - size) * Math.Min(range, -list.AutoScrollPosition.Y) / range);
                return new Rectangle((Width - 5) / 2, y, 5, size);
            }
            protected override void OnPaint(PaintEventArgs e)
            {
                e.Graphics.Clear(Back);
                Rectangle thumb = Thumb();
                if (thumb.IsEmpty) return;
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                using (GraphicsPath path = Shape(thumb, 2.5f))
                using (SolidBrush color = new SolidBrush(Capture ? Accent : Border)) e.Graphics.FillPath(color, path);
            }
            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                Rectangle thumb = Thumb();
                if (e.Button != MouseButtons.Left || thumb.IsEmpty) return;
                offset = e.Y >= thumb.Top && e.Y < thumb.Bottom ? e.Y - thumb.Y : thumb.Height / 2;
                Capture = true;
                MoveTo(e.Y);
            }
            protected override void OnMouseMove(MouseEventArgs e) { base.OnMouseMove(e); if (Capture) MoveTo(e.Y); }
            protected override void OnMouseUp(MouseEventArgs e) { base.OnMouseUp(e); Capture = false; Invalidate(); }
            protected override void OnMouseWheel(MouseEventArgs e)
            {
                base.OnMouseWheel(e);
                ScrollTo(-list.AutoScrollPosition.Y - e.Delta * 54 / 120);
            }
            void MoveTo(int y)
            {
                int travel = Math.Max(1, Height - 12 - Thumb().Height);
                ScrollTo((int)((long)Math.Max(0, Math.Min(travel, y - 6 - offset)) * Range / travel));
            }
            void ScrollTo(int y)
            {
                list.AutoScrollPosition = new Point(0, Math.Max(0, Math.Min(Range, y)));
                Invalidate();
            }
        }

        static void Note(FlowLayoutPanel list, string text)
        {
            list.Controls.Add(new Label { Text = text, AutoSize = true, Margin = new Padding(5, 10, 5, 4), ForeColor = Look.Dim });
        }

        static void Tool(FlowLayoutPanel list, string label, Action action)
        {
            Button button = new InkButton { Text = label, Size = new Size(295, 36) };
            StyleButton(button, false);
            button.Click += delegate { action(); };
            list.Controls.Add(button);
        }

        void Add(FlowLayoutPanel list, string key, string label, string values, string fallback, bool isEngine, string group)
        {
            Panel p = new Panel { Height = 43, BackColor = Surface, Margin = new Padding(4, 2, 2, 3), Padding = new Padding(0, 5, 7, 5) };
            Choice box = new Choice { Width = 185, Dock = DockStyle.Right, AccessibleName = label };
            box.Items.AddRange(values.Split('|'));
            string actual;
            if (!isEngine) actual = Store.Get(key, fallback);
            else
            {
                string value;
                actual = Store.Get(PendingPrefix + key, saved.TryGetValue(key, out value) ? value : fallback);
            }
            box.SelectedIndex = box.Items.IndexOf(actual);
            if (box.SelectedIndex < 0) box.SelectedIndex = 0;
            Label title = new Label { Text = label, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft,
                Padding = new Padding(10, 0, 0, 0), AutoEllipsis = true };
            p.Controls.Add(title);
            p.Controls.Add(box);
            p.Width = Math.Max(390, list.ClientSize.Width - 41);
            list.SizeChanged += delegate { p.Width = Math.Max(390, list.ClientSize.Width - 41); };
            Round(p, 8);
            list.Controls.Add(p);
            Row r = new Row { Key = key, Label = label, Group = group, Box = box, Panel = p, Original = (string)box.SelectedItem, Engine = isEngine };
            rows.Add(r);
            if (list.Name == "VisualSettings") visuals.Add(r);
        }

        static string Group(string key)
        {
            if (key.Contains("shadow") || key.StartsWith("rt_") || key.Contains("bvh")) return "Shadows & RT";
            if (key.Contains("water") || key.Contains("surface_quality") || key.Contains("tessellation") || key.StartsWith("pom")) return "Water & surfaces";
            if (key.Contains("lighting") || key.Contains("reflection") || key.Contains("volumetric") ||
                key.Contains("scatter") || key.Contains("transmission") || key.Contains("ssro") || key.Contains("timecycle") || key.Contains("mirror")) return "Lighting & atmosphere";
            if (key.Contains("taa") || key.Contains("blur") || key.Contains("gamma") || key.Contains("hud") || key.Contains("sync") ||
                key.Contains("exposure") || key.Contains("screen") || key.Contains("flares") || key.Contains("vrs") ||
                key.Contains("mip_bias") || key.Contains("msaa") || key.Contains("transfer") || key.Contains("scaling")) return "Display & post";
            return "World & streaming";
        }

        void Filter()
        {
            int n = 0;
            string query = search.Text.Trim();
            foreach (Row row in visuals)
            {
                bool show = (category.SelectedIndex == 0 || row.Group == (string)category.SelectedItem)
                    && (row.Label.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0 || row.Key.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0);
                row.Panel.Visible = show;
                if (show) n++;
            }
            count.Text = n + " settings";
        }

        void SaveAndClose(string task)
        {
            try
            {
                if (task != null && !File.Exists(Paths.Game())) throw new InvalidOperationException("Select the game executable in Console setup first.");
                string folder = cache.Text.Trim();
                if (folder.Length != 0 && (!Path.IsPathRooted(folder) || folder.Contains("\""))) throw new ArgumentException("Choose an absolute cache directory.");
                foreach (Row r in rows)
                    if (r.Value != r.Original) Store.Set((r.Engine ? PendingPrefix : "") + r.Key, r.Value);
                Store.Set("station_cache", folder);
                Store.Save();
                Task = task;
                DialogResult = DialogResult.OK;
            }
            catch (Exception e) { MessageBox.Show(this, e.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning); }
        }

        internal static void ApplyPending()
        {
            Dictionary<string, string> values = new Dictionary<string, string>();
            foreach (string[] entry in Catalog())
            {
                string value = Store.Get(PendingPrefix + entry[0], "");
                if (value == "default" || Array.IndexOf(entry[3].Split('|'), value) >= 0) values[entry[0]] = value;
            }
            if (values.Count == 0) return;
            if (File.Exists(Settings)) File.Copy(Settings, Settings + ".before-station-" + DateTime.Now.ToString("yyyyMMdd-HHmmss-fff"));
            Profiles.WriteKeys(Settings, values);
            foreach (string key in values.Keys) Store.Remove(PendingPrefix + key);
            Store.Save();
        }

        static void Set(Dictionary<string, string> env, string key, string name)
        {
            string value = Store.Get("station_" + key, "default");
            if (value.Length > 0 && value != "default") env[name] = value;
        }

        // A row whose shown choice is not "default" must still launch that
        // way on a first run, before the store holds a value.
        static void SetDefault(Dictionary<string, string> env, string key, string name, string fallback)
        {
            string value = Store.Get("station_" + key, fallback);
            if (value.Length > 0 && value != "default") env[name] = value;
        }

        internal static void Configure(Dictionary<string, string> env)
        {
            Set(env, "cache", "LARP_PIPELINE_CACHE_DIR");
        }

        internal static void ConfigureLaunch(Dictionary<string, string> env)
        {
            Set(env, "display", "LARP_DISPLAY_MODE");
            Set(env, "panel", "LARP_PERF_OVERLAY");
            Set(env, "prompts", "LARP_PROMPTS");
            Set(env, "camera", "LARP_VEHICLE_AUTO_CENTER");
            Set(env, "heap", "LARP_VIEW_HEAP");
            Set(env, "workers", "LARP_SUBRENDER_WORKERS");
            Set(env, "preload_threads", "LARP_PRELOAD_THREADS");
            Set(env, "pipeline_hold", "LARP_PIPELINE_HOLD_S");
            Set(env, "pipeline_hold_priority", "LARP_PIPELINE_HOLD_PRIORITY");
            Set(env, "preload", "LARP_PRELOAD");
            Set(env, "dstorage_workers", "LARP_DSTORAGE_WORKERS");
            Set(env, "kept_mips", "LARP_KEPT_MIPS_MB");
            string rebar = Store.Get("station_rebar", "auto");
            if (rebar == "on" || rebar == "off") env["LARP_REBAR"] = rebar;
            string rebarMb = Store.Get("station_rebar_mb", "auto");
            int rebarLimit;
            if (int.TryParse(rebarMb, out rebarLimit) && rebarLimit >= 64 && rebarLimit <= 6144)
                env["LARP_REBAR_MB"] = rebarLimit.ToString(System.Globalization.CultureInfo.InvariantCulture);
            Set(env, "descriptor_stripes", "LARP_DESCRIPTOR_STRIPES");
            Set(env, "even_pacing", "LARP_EVEN_PACING");
            Set(env, "antilag", "LARP_ANTILAG2");
            Set(env, "memory_saver", "LARP_MEMORY_SAVER");
            Set(env, "watchdog", "LARP_TITLE_WATCHDOG");
            Set(env, "card_times", "LARP_CARD_TIMES");
            Set(env, "component_ms", "LARP_COMPONENT_MS");
            Set(env, "buffer_ahead", "LARP_BUFFER_AHEAD");
            Set(env, "copy_batch", "LARP_OPT_COPY_BATCH");
            Set(env, "compile_async", "LARP_COMPILE_ASYNC");
            Set(env, "driver_cache_trim", "LARP_DRIVER_CACHE_TRIM");
            Set(env, "pager_sample", "LARP_PAGER_SAMPLE");
            Set(env, "pager_early_estimate", "LARP_PAGER_EARLY_ESTIMATE");
            Set(env, "dstorage_follower_count", "LARP_DSTORAGE_FOLLOWER_COUNT");
            Set(env, "dstorage_single_pass", "LARP_DSTORAGE_SINGLE_PASS");
            if (Store.Get("station_reuse_preset", "off") == "on")
            {
                env["LARP_DSTORAGE_REUSE_PLAIN"] = "1";
                env["LARP_DSTORAGE_REUSE_INTERMEDIATE"] = "1";
                env["LARP_DSTORAGE_REUSE_SOURCE"] = "1";
                env["LARP_WC_READ"] = "1";
                env["LARP_DSP_SKIP_SILENCE"] = "1";
                env["LARP_BARRIER_DEDUP"] = "1";
                env["LARP_PIPELINE_PREWARM"] = "used";
                env["LARP_ASPECT"] = "letterbox";
            }
            Set(env, "wc_read", "LARP_WC_READ");
            Set(env, "dstorage_reuse_plain", "LARP_DSTORAGE_REUSE_PLAIN");
            Set(env, "dstorage_reuse_intermediate", "LARP_DSTORAGE_REUSE_INTERMEDIATE");
            Set(env, "dstorage_reuse_source", "LARP_DSTORAGE_REUSE_SOURCE");
            Set(env, "dsp_skip_silence", "LARP_DSP_SKIP_SILENCE");
            Set(env, "barrier_dedup", "LARP_BARRIER_DEDUP");
            Set(env, "pipeline_prewarm", "LARP_PIPELINE_PREWARM");
            Set(env, "aspect", "LARP_ASPECT");
            Set(env, "frame_line", "LARP_FRAME_LINE");
            Set(env, "shadow_cascades", "LARP_NVIDIA_SHADOW_REPLACE");
            if (Store.Get("station_dred", "off") == "on") env["LARP_D3D12_DRED"] = "1";
            bool gpuValidation = Store.Get("station_d3d_gbv", "off") == "on";
            if (gpuValidation || Store.Get("station_d3d_debug", "off") == "on")
                env["LARP_D3D12_DEBUG"] = "1";
            if (gpuValidation) env["LARP_D3D12_GBV"] = "1";
            // Vendor launch variables. Upscaling and frame generation are
            // offered on any adapter; the rest are only meaningful where the
            // driver and the bundled library exist.
            Set(env, "upscaler", "LARP_UPSCALER");
            Set(env, "upscaler_scale", "LARP_UPSCALER_SCALE");
            Set(env, "frame_generator", "LARP_FRAME_GENERATOR");
            if (Profiles.IsNvidia(Adapter))
            {
                SetDefault(env, "upscaler", "LARP_UPSCALER", "dlss");
                SetDefault(env, "upscaler_scale", "LARP_UPSCALER_SCALE", "balanced");
                SetDefault(env, "frame_generator", "LARP_FRAME_GENERATOR", "dlss");
                SetDefault(env, "reflex", "LARP_REFLEX", "on");
                Set(env, "reflex_sleep", "LARP_REFLEX_SLEEP");
                Set(env, "cvv", "LARP_CVV");
                Set(env, "dlss_preset", "LARP_DLSS_PRESET");
                Set(env, "dlss_jitter", "LARP_DLSS_JITTER");
                Set(env, "dlss_log", "LARP_DLSS_LOG");
                Set(env, "fg_backend", "LARP_FG_BACKEND");
            }
            Set(env, "wave_audit", "LARP_SHADER_WAVE_AUDIT");

            string fps = Store.Get("station_fps", "profile");
            if (fps == "30" || fps == "40" || fps == "60" || fps == "120") env["LARP_FRAME_RATE"] = fps;
            if (Store.Get("station_native", "on") == "on")
            {
                env["LARP_FRAME_RATE"] = "30";
                env["LARP_FRAME_GENERATION"] = "off";
            }
        }

        internal static void AddBudgets(StringBuilder args, string fileBudget)
        {
            int mb;
            if (int.TryParse(Store.Get("station_stream", ""), out mb) && mb >= 2000 && mb <= 6000)
                args.Append(" --stream-budget ").Append(mb);
            else if (int.TryParse(fileBudget, out mb) && mb > 0)
                args.Append(" --stream-budget ").Append(mb);
            if (int.TryParse(Store.Get("station_card", ""), out mb) && mb >= 4096 && mb <= 12288)
                args.Append(" --card-budget ").Append(mb);
            else if (int.TryParse(Paths.Option("card_budget", ""), out mb) && mb >= 4096 && mb <= 24576)
                args.Append(" --card-budget ").Append(mb);
        }
    }
}
