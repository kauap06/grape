using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Windows.Forms;
using Grape.Update;

namespace Grape.Launcher
{
    internal sealed class UpdateProgressBar : Control
    {
        private long _value;
        private long _maximum = 1;

        public UpdateProgressBar()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            Height = 8;
        }

        public void SetProgress(long value, long maximum)
        {
            _value = Math.Max(0, value);
            _maximum = Math.Max(1, maximum);
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            Rectangle track = new Rectangle(0, 0, Math.Max(1, Width - 1), Math.Max(1, Height - 1));
            using (GraphicsPath path = Theme.RoundedPath(track, Math.Max(2, Height / 2)))
            using (SolidBrush background = new SolidBrush(Theme.BorderSoft))
                e.Graphics.FillPath(background, path);
            double ratio = Math.Min(1.0, (double)_value / _maximum);
            int fillWidth = (int)Math.Round((Width - 1) * ratio);
            if (fillWidth <= 0) return;
            Rectangle fill = new Rectangle(0, 0, Math.Max(2, fillWidth), Math.Max(1, Height - 1));
            using (GraphicsPath path = Theme.RoundedPath(fill, Math.Max(2, Height / 2)))
            using (LinearGradientBrush brush = new LinearGradientBrush(fill, Theme.Accent, Theme.Success, LinearGradientMode.Horizontal))
                e.Graphics.FillPath(brush, path);
        }
    }

    internal sealed class UpdateToast : Form
    {
        private readonly MainForm _owner;
        private readonly Label _title;
        private readonly Label _detail;
        private readonly UpdateProgressBar _progress;
        private readonly Label _percent;
        private readonly Label _size;
        private readonly LinkLabel _notes;
        private readonly RoundedButton _primary;
        private readonly RoundedButton _secondary;
        private bool _wantVisible;
        private bool _ownerClosing;

        public event EventHandler PrimaryClicked;
        public event EventHandler SecondaryClicked;
        public event EventHandler NotesClicked;

        public UpdateToast(MainForm owner)
        {
            _owner = owner;
            Owner = owner;
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.Manual;
            ShowInTaskbar = false;
            BackColor = Theme.Panel;
            ForeColor = Theme.Text;
            Font = Theme.Ui(9f);
            ClientSize = new Size(412, 206);
            DoubleBuffered = true;
            SetStyle(ControlStyles.ResizeRedraw | ControlStyles.OptimizedDoubleBuffer | ControlStyles.AllPaintingInWmPaint, true);

            _title = Theme.Label("", 12f, Theme.Text, true);
            _title.SetBounds(20, 17, 372, 24);
            Controls.Add(_title);

            _detail = Theme.Label("", 9f, Theme.Muted, false);
            _detail.SetBounds(20, 45, 372, 42);
            Controls.Add(_detail);

            _progress = new UpdateProgressBar();
            _progress.SetBounds(20, 94, 372, 8);
            Controls.Add(_progress);

            _percent = Theme.Label("", 8.5f, Theme.Muted, true);
            _percent.SetBounds(20, 106, 80, 18);
            Controls.Add(_percent);

            _size = Theme.Label("", 8.5f, Theme.Muted, false);
            _size.TextAlign = ContentAlignment.TopRight;
            _size.SetBounds(250, 106, 142, 18);
            Controls.Add(_size);

            _notes = new LinkLabel();
            _notes.Text = "Ver novidades";
            _notes.AutoSize = true;
            _notes.Font = Theme.Ui(8.5f);
            _notes.LinkColor = Theme.Accent;
            _notes.ActiveLinkColor = Theme.AccentHover;
            _notes.VisitedLinkColor = Theme.Accent;
            _notes.BackColor = Color.Transparent;
            _notes.SetBounds(20, 111, 150, 20);
            _notes.LinkClicked += delegate { EventHandler handler = NotesClicked; if (handler != null) handler(this, EventArgs.Empty); };
            Controls.Add(_notes);

            _primary = (RoundedButton)Theme.Primary("Reiniciar e atualizar");
            _primary.CornerRadius = 9;
            _primary.SetBounds(20, 148, 226, 38);
            _primary.Click += delegate { EventHandler handler = PrimaryClicked; if (handler != null) handler(this, EventArgs.Empty); };
            Controls.Add(_primary);

            _secondary = (RoundedButton)Theme.Secondary("Depois", Theme.Border);
            _secondary.CornerRadius = 9;
            _secondary.SetBounds(256, 148, 136, 38);
            _secondary.Click += delegate { EventHandler handler = SecondaryClicked; if (handler != null) handler(this, EventArgs.Empty); };
            Controls.Add(_secondary);

            owner.LocationChanged += OwnerMoved;
            owner.SizeChanged += OwnerMoved;
            owner.Resize += OwnerStateChanged;
            owner.FormClosing += OwnerFormClosing;
            Resize += delegate { UpdateRegion(); PositionOverOwner(); };
            UpdateRegion();
        }

        protected override bool ShowWithoutActivation { get { return true; } }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= 0x00000080; // WS_EX_TOOLWINDOW
                return cp;
            }
        }

        private void UpdateRegion()
        {
            try
            {
                using (GraphicsPath path = Theme.RoundedPath(new Rectangle(0, 0, Width, Height), 14))
                {
                    Region old = Region;
                    Region = new Region(path);
                    if (old != null) old.Dispose();
                }
            }
            catch { }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            using (GraphicsPath path = Theme.RoundedPath(new Rectangle(0, 0, Width - 1, Height - 1), 14))
            using (Pen border = new Pen(Theme.Border, 1.2f))
                e.Graphics.DrawPath(border, path);
            using (SolidBrush accent = new SolidBrush(Color.FromArgb(210, Theme.Accent)))
                e.Graphics.FillRectangle(accent, 0, 20, 3, Height - 40);
        }

        public void ShowChecking()
        {
            // A verificação é discreta e não interrompe o uso; o indicador
            // textual da barra de título é suficiente.
        }

        public void ShowDownloading(UpdateManifest manifest, long downloaded, long total)
        {
            _title.Text = "Baixando atualização";
            _detail.Text = "Grape " + (manifest == null ? "" : manifest.Version) + " está sendo baixado em segundo plano. Você pode continuar usando o aplicativo.";
            _progress.Visible = true;
            _percent.Visible = true;
            _size.Visible = true;
            _notes.Visible = false;
            _primary.Text = "Ocultar";
            _secondary.Visible = false;
            _primary.Enabled = true;
            _progress.SetProgress(downloaded, total);
            _percent.Text = total <= 0 ? "0%" : Math.Min(100, (int)Math.Round(downloaded * 100.0 / total)).ToString(CultureInfo.InvariantCulture) + "%";
            _size.Text = FormatBytes(downloaded) + " de " + FormatBytes(total);
            Height = 206;
            ShowToast();
        }

        public void ShowReady(UpdateManifest manifest)
        {
            _title.Text = "Atualização pronta";
            _detail.Text = "O Grape " + (manifest == null ? "" : manifest.Version) + " foi baixado e verificado. Reinicie para instalar. Seus dados e configurações serão preservados.";
            _progress.Visible = false;
            _percent.Visible = false;
            _size.Visible = false;
            _notes.Visible = manifest != null && !String.IsNullOrWhiteSpace(manifest.NotesUrl);
            _primary.Text = "Reiniciar e atualizar";
            _secondary.Text = "Depois";
            _secondary.Visible = true;
            _primary.Enabled = true;
            _secondary.Enabled = true;
            Height = 206;
            ShowToast();
        }

        public void ShowLaunching(UpdateManifest manifest)
        {
            _title.Text = "Reiniciando para atualizar";
            _detail.Text = "O Grape vai fechar, instalar a versão " + (manifest == null ? "" : manifest.Version) + " e abrir novamente automaticamente.";
            _progress.Visible = false;
            _percent.Visible = false;
            _size.Visible = false;
            _notes.Visible = false;
            _primary.Text = "Instalando...";
            _primary.Enabled = false;
            _secondary.Visible = false;
            Height = 206;
            ShowToast();
        }

        public void ShowFailed(string message, bool canRetry)
        {
            _title.Text = "Não foi possível atualizar";
            _detail.Text = Shorten(message, 190);
            _progress.Visible = false;
            _percent.Visible = false;
            _size.Visible = false;
            _notes.Visible = false;
            _primary.Text = "Fechar";
            _secondary.Text = "Abrir registros";
            _secondary.Visible = true;
            _primary.Enabled = true;
            _secondary.Enabled = true;
            Height = 206;
            ShowToast();
        }

        private void ShowToast()
        {
            _wantVisible = true;
            if (_owner.WindowState == FormWindowState.Minimized) return;
            PositionOverOwner();
            if (!Visible) Show(_owner);
            BringToFront();
        }

        public void HideToast()
        {
            _wantVisible = false;
            Hide();
        }

        private void PositionOverOwner()
        {
            if (_owner == null || _owner.IsDisposed) return;
            Rectangle work = Screen.FromControl(_owner).WorkingArea;
            int x = _owner.Right - Width - 18;
            int y = _owner.Bottom - Height - 18;
            x = Math.Max(work.Left + 8, Math.Min(x, work.Right - Width - 8));
            y = Math.Max(work.Top + 8, Math.Min(y, work.Bottom - Height - 8));
            Location = new Point(x, y);
        }

        private void OwnerMoved(object sender, EventArgs e)
        {
            if (!_wantVisible) return;
            PositionOverOwner();
        }

        private void OwnerStateChanged(object sender, EventArgs e)
        {
            if (_owner.WindowState == FormWindowState.Minimized)
            {
                if (Visible) Hide();
            }
            else if (_wantVisible && !Visible)
            {
                PositionOverOwner();
                Show(_owner);
            }
        }

        private void OwnerFormClosing(object sender, FormClosingEventArgs e)
        {
            _ownerClosing = true;
            _wantVisible = false;
            Hide();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && !_ownerClosing && _owner != null && !_owner.IsDisposed)
            {
                try { _owner.LocationChanged -= OwnerMoved; } catch { }
                try { _owner.SizeChanged -= OwnerMoved; } catch { }
                try { _owner.Resize -= OwnerStateChanged; } catch { }
                try { _owner.FormClosing -= OwnerFormClosing; } catch { }
            }
            base.Dispose(disposing);
        }

        public void SetNotesLabel(string text)
        {
            _notes.Text = text;
        }

        private static string Shorten(string text, int max)
        {
            if (String.IsNullOrEmpty(text)) return "";
            string value = text.Replace("\r\n", " ").Replace('\r', ' ').Replace('\n', ' ').Trim();
            return value.Length <= max ? value : value.Substring(0, max - 3) + "...";
        }

        public static string FormatBytes(long bytes)
        {
            if (bytes < 1024) return bytes.ToString(CultureInfo.InvariantCulture) + " B";
            if (bytes < 1024L * 1024L) return (bytes / 1024.0).ToString("0.0", CultureInfo.InvariantCulture) + " KB";
            if (bytes < 1024L * 1024L * 1024L) return (bytes / (1024.0 * 1024.0)).ToString("0.0", CultureInfo.InvariantCulture) + " MB";
            return (bytes / (1024.0 * 1024.0 * 1024.0)).ToString("0.00", CultureInfo.InvariantCulture) + " GB";
        }
    }
}