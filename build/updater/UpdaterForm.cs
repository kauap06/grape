using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Grape.Update;

namespace Grape.Updater
{
    internal sealed class UpdaterForm : Form
    {
        private readonly UpdaterOptions _options;
        private readonly UpdaterEngine _engine;
        private readonly Label _title;
        private readonly Label _status;
        private readonly Label _detail;
        private readonly ProgressBar _progress;
        private readonly Button _close;
        private readonly Button _logs;
        private readonly System.Windows.Forms.Timer _autoClose;
        private bool _finished;
        private bool _closing;

        public UpdaterResult Result;

        public UpdaterForm(UpdaterOptions options)
        {
            _options = options;
            _engine = new UpdaterEngine(options, Report, ReportProgress);
            Text = "Grape - Atualização";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            ControlBox = false;
            ShowInTaskbar = true;
            TopMost = true;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(560, 248);
            BackColor = Color.FromArgb(17, 11, 32);
            ForeColor = Color.FromArgb(246, 241, 255);
            Font = new Font("Segoe UI", 9.5f, FontStyle.Regular, GraphicsUnit.Point);
            Padding = new Padding(26, 22, 26, 20);

            _title = new Label();
            _title.Text = "Atualizando o Grape";
            _title.Font = new Font("Segoe UI Semibold", 15f, FontStyle.Bold, GraphicsUnit.Point);
            _title.ForeColor = Color.FromArgb(246, 241, 255);
            _title.AutoSize = false;
            _title.SetBounds(26, 22, 508, 30);
            Controls.Add(_title);

            _status = new Label();
            _status.Text = "Preparando a atualização...";
            _status.Font = new Font("Segoe UI", 10f, FontStyle.Regular, GraphicsUnit.Point);
            _status.ForeColor = Color.FromArgb(190, 180, 220);
            _status.AutoSize = false;
            _status.SetBounds(26, 66, 508, 46);
            Controls.Add(_status);

            _progress = new ProgressBar();
            _progress.SetBounds(26, 118, 508, 16);
            _progress.Style = ProgressBarStyle.Marquee;
            _progress.MarqueeAnimationSpeed = 28;
            Controls.Add(_progress);

            _detail = new Label();
            _detail.Text = "Não feche o computador. O Grape abrirá novamente ao final.";
            _detail.Font = new Font("Segoe UI", 8.5f, FontStyle.Regular, GraphicsUnit.Point);
            _detail.ForeColor = Color.FromArgb(145, 135, 175);
            _detail.AutoSize = false;
            _detail.SetBounds(26, 143, 508, 38);
            Controls.Add(_detail);

            _close = new Button();
            _close.Text = "Abrir o Grape";
            _close.Font = new Font("Segoe UI Semibold", 9f, FontStyle.Bold, GraphicsUnit.Point);
            _close.SetBounds(330, 190, 204, 36);
            _close.Visible = false;
            _close.Click += delegate { Close(); };
            Controls.Add(_close);

            _logs = new Button();
            _logs.Text = "Abrir registros";
            _logs.Font = new Font("Segoe UI", 9f, FontStyle.Regular, GraphicsUnit.Point);
            _logs.SetBounds(26, 190, 190, 36);
            _logs.Visible = false;
            _logs.Click += delegate { OpenLogs(); };
            Controls.Add(_logs);

            _autoClose = new System.Windows.Forms.Timer();
            _autoClose.Interval = 1200;
            _autoClose.Tick += delegate { _autoClose.Stop(); Close(); };
            Shown += OnShown;
            FormClosing += OnFormClosing;
        }

        private void OnShown(object sender, EventArgs e)
        {
            Task.Factory.StartNew(delegate
            {
                UpdaterResult result = _engine.Run();
                try { BeginInvoke(new Action<UpdaterResult>(Complete), new object[] { result }); }
                catch { }
            });
        }

        private void Report(string message)
        {
            if (_closing || IsDisposed) return;
            try { BeginInvoke(new Action<string>(SetStatus), new object[] { message }); } catch { }
        }

        private void ReportProgress(int percent, string detail)
        {
            if (_closing || IsDisposed) return;
            try { BeginInvoke(new Action<int, string>(SetProgress), new object[] { percent, detail }); } catch { }
        }

        private void SetStatus(string message)
        {
            if (_closing || IsDisposed) return;
            _status.Text = message ?? String.Empty;
        }

        private void SetProgress(int percent, string detail)
        {
            if (_closing || IsDisposed) return;
            if (percent < 0)
            {
                _progress.Style = ProgressBarStyle.Marquee;
            }
            else
            {
                _progress.Style = ProgressBarStyle.Blocks;
                _progress.Value = Math.Max(0, Math.Min(100, percent));
            }
            if (!String.IsNullOrWhiteSpace(detail)) _detail.Text = Shorten(detail, 150);
        }

        private void Complete(UpdaterResult result)
        {
            Result = result;
            _finished = true;
            _autoClose.Stop();
            _progress.Style = ProgressBarStyle.Blocks;
            _progress.Value = 100;
            if (result != null && result.Outcome == UpdaterOutcome.Success)
            {
                _title.Text = "Grape atualizado";
                _status.Text = result.Message;
                _detail.Text = "O aplicativo será aberto automaticamente.";
                _close.Visible = false;
                _logs.Visible = false;
                _autoClose.Interval = 1200;
                _autoClose.Start();
                return;
            }

            _title.Text = "Atualização não concluída";
            _status.Text = result == null ? "A atualização não foi concluída." : result.Message;
            _progress.Style = ProgressBarStyle.Blocks;
            _progress.Value = 0;
            _detail.Text = "Registros: " + UpdateProtocol.UpdateLogsDir;
            _close.Visible = true;
            _logs.Visible = true;
            _close.Text = result != null && result.Outcome == UpdaterOutcome.RecoveryFailed ? "Fechar" : "Abrir o Grape";
            _logs.Text = "Abrir registros";
            if (result != null && result.Outcome == UpdaterOutcome.Recovered)
            {
                _autoClose.Interval = 9000;
                _autoClose.Start();
            }
        }

        private void OpenLogs()
        {
            try
            {
                Directory.CreateDirectory(UpdateProtocol.UpdateLogsDir);
                Process.Start(new ProcessStartInfo(UpdateProtocol.UpdateLogsDir) { UseShellExecute = true });
            }
            catch (Exception ex) { UpdateLog.Exception("Could not open updater logs", ex); }
        }

        private void OnFormClosing(object sender, FormClosingEventArgs e)
        {
            if (!_finished && e.CloseReason != CloseReason.WindowsShutDown)
            {
                e.Cancel = true;
                return;
            }
            _closing = true;
            _autoClose.Stop();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) { try { _autoClose.Dispose(); } catch { } }
            base.Dispose(disposing);
        }

        private static string Shorten(string text, int max)
        {
            if (String.IsNullOrEmpty(text)) return String.Empty;
            string value = text.Replace('\r', ' ').Replace('\n', ' ').Trim();
            return value.Length <= max ? value : value.Substring(0, Math.Max(0, max - 3)) + "...";
        }
    }

    internal static class UpdaterProgram
    {
        [STAThread]
        private static int Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            UpdaterOptions options = UpdaterOptions.Parse(args);
            UpdateLog.Initialize("updater.log");
            try
            {
                if (String.IsNullOrWhiteSpace(options.Root))
                {
                    UpdateLog.Write("Updater started without a root path.");
                    if (!options.Silent) MessageBox.Show("O atualizador não recebeu a pasta de instalação do Grape.",
                        "Grape - Atualização", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return 2;
                }
                string root = Path.GetFullPath(options.Root).TrimEnd(Path.DirectorySeparatorChar);
                options.Root = root;
                string mutexName = UpdateProtocol.GetUpdateMutexName(root);
                bool created;
                Mutex mutex = new Mutex(true, mutexName, out created);
                if (!created)
                {
                    UpdateLog.Write("Another updater is already running for this installation.");
                    if (!options.Silent) MessageBox.Show("O Grape já está sendo atualizado.",
                        "Grape - Atualização", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    mutex.Dispose();
                    return 3;
                }

                UpdaterResult result = null;
                try
                {
                    if (options.Silent)
                    {
                        UpdaterEngine engine = new UpdaterEngine(options, delegate(string message) { UpdateLog.Write(message); },
                            delegate(int percent, string detail) { UpdateLog.Write("Progress " + percent + "% " + (detail ?? String.Empty)); });
                        result = engine.Run();
                    }
                    else
                    {
                        using (UpdaterForm form = new UpdaterForm(options))
                        {
                            Application.Run(form);
                            result = form.Result;
                        }
                    }
                }
                finally
                {
                    try { mutex.ReleaseMutex(); } catch { }
                    mutex.Dispose();
                }

                if (result == null)
                {
                    UpdateLog.Write("Updater finished without a result.");
                    return 4;
                }

                bool relaunch = !options.NoRelaunch && result.Outcome != UpdaterOutcome.RecoveryFailed;
                if (relaunch)
                {
                    try
                    {
                        UpdaterEngine.LaunchApplication(root, true);
                        UpdateLog.Write("Relaunched Grape after update outcome " + result.Outcome + ".");
                    }
                    catch (Exception ex)
                    {
                        UpdateLog.Exception("Could not relaunch Grape", ex);
                        if (!options.Silent) MessageBox.Show("A atualização terminou, mas não foi possível abrir o Grape.\n\n" + ex.Message +
                            "\n\nAbra Grape.exe manualmente em:\n" + root,
                            "Grape - Atualização", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    }
                }
                return result.Outcome == UpdaterOutcome.Success ? 0 : (result.Outcome == UpdaterOutcome.Recovered ? 5 : 1);
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Fatal updater error", ex);
                if (!options.Silent) MessageBox.Show("O atualizador encontrou um erro inesperado.\n\n" + ex.Message +
                    "\n\nRegistros: " + UpdateProtocol.UpdateLogsDir,
                    "Grape - Atualização", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return 1;
            }
        }
    }
}