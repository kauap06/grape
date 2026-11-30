using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace Grape.Bootstrap
{
    internal static class Program
    {
        private const int FooterSize = 32;
        private const string Magic = "GRAPESF1";

        private static readonly string[] RequiredPayload = new string[]
        {
            "Grape.exe",
            "GrapeUpdater.exe",
            "VERSION",
            "bin\\start-host.bat",
            "bin\\stop-host.bat",
            "database\\bootstrap.php",
            "database\\migrate.php",
            "database\\healthcheck.php",
            "deploy\\Caddyfile",
            "deploy\\ca\\make-guest-installer.bat",
            "deploy\\ca\\guest-installer-template.bat",
            "portable\\php\\php.exe",
            "portable\\caddy\\caddy.exe",
            "portable\\mariadb\\bin\\mysqld.exe",
            "portable\\mariadb\\bin\\mariadb-install-db.exe",
            "portable\\mariadb\\bin\\mariadb-admin.exe",
            "public\\index.php",
            "vendor\\autoload.php",
            "runtime\\webview2\\msedgewebview2.exe"
        };

        [STAThread]
        private static int Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            try
            {
                return Run(args);
            }
            catch (OperationCanceledException)
            {
                return 0;
            }
            catch (Exception ex)
            {
                string log = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Grape", "bootstrap.log");
                try
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(log));
                    File.AppendAllText(log, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + " " + ex + Environment.NewLine, Encoding.UTF8);
                }
                catch { }
                MessageBox.Show("Não foi possível preparar o Grape." + Environment.NewLine + Environment.NewLine + ex.Message + Environment.NewLine + Environment.NewLine + "Detalhes: " + log,
                    "Grape", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return 1;
            }
        }

        private static int Run(string[] args)
        {
            string exe = Path.GetFullPath(Process.GetCurrentProcess().MainModule.FileName);
            Footer footer = ReadFooter(exe);

            string root = Environment.GetEnvironmentVariable("GRAPE_SFX_ROOT");
            if (String.IsNullOrWhiteSpace(root))
                root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Grape", "app");
            root = Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar);
            Directory.CreateDirectory(root);

            string inner = Path.Combine(root, "Grape.exe");
            string marker = Path.Combine(root, ".payload-version");
            string extracting = Path.Combine(root, ".payload-extracting");
            bool created;
            string mutexName = "GrapeLauncher_" + ShortHash(root);

            using (Mutex mutex = new Mutex(true, mutexName, out created))
            {
                if (!created)
                {
                    MessageBox.Show("O Grape já está em execução." + Environment.NewLine + Environment.NewLine + "Use a janela do Grape na barra de tarefas para abri-lo.",
                        "Grape", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return 0;
                }

                bool ready = InstallReady(root, marker, extracting, footer.Version);
                LogBootstrap("Start: version=" + footer.Version + "; ready=" + ready + "; root=" + root);
                if (!ready)
                {
                    try
                    {
                        File.WriteAllText(extracting, DateTime.Now.ToString("u"), Encoding.ASCII);
                        ExtractWithProgress(exe, footer, root);
                        string missing;
                        if (!PayloadComplete(root, out missing))
                            throw new InvalidDataException("O pacote extraído está incompleto: " + missing);
                        try { File.Delete(extracting); }
                        catch { }
                        File.WriteAllText(marker, footer.Version, Encoding.ASCII);
                        LogBootstrap("Extraction complete; payload validated; marker=" + footer.Version);
                    }
                    catch (Exception ex)
                    {
                        LogBootstrap("Extraction failed: " + ex);
                        throw;
                    }
                }
            }

            if (!File.Exists(inner))
                throw new FileNotFoundException("O executável interno do Grape não foi encontrado.", inner);

            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = inner;
            psi.WorkingDirectory = root;
            psi.Arguments = JoinArguments(args);
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            Process.Start(psi);
            return 0;
        }

        private static bool InstallReady(string root, string marker, string extracting, string version)
        {
            if (File.Exists(extracting)) return false;
            string installed = ReadMarker(marker);
            if (String.IsNullOrWhiteSpace(installed))
                installed = ReadMarker(Path.Combine(root, "VERSION"));
            int comparison = CompareVersions(installed, version);
            if (comparison < 0) return false;
            string missing;
            if (comparison == 0) return PayloadComplete(root, out missing);

            // A instalação é mais nova que este executável único. Nunca extraia
            // o payload antigo por cima dela; se a instalação mais nova estiver
            // incompleta, pare e peça o instalador novo em vez de fazer downgrade.
            if (PayloadComplete(root, out missing)) return true;
            throw new InvalidDataException("A instalação existente (" + installed +
                ") é mais nova que este executável, mas está incompleta: " + missing +
                ". Baixe o instalador da versão mais recente para reparar a instalação.");
        }

        // O marcador pode ser mais novo que este SFX quando o aplicativo foi
        // atualizado pelo instalador. Nesse caso, reextrair o payload antigo
        // faria downgrade da instalação; apenas abrimos o Grape já atualizado.
        private static int CompareVersions(string left, string right)
        {
            Version a;
            Version b;
            if (!Version.TryParse((left ?? String.Empty).Trim().TrimStart('v', 'V'), out a)) return -1;
            if (!Version.TryParse((right ?? String.Empty).Trim().TrimStart('v', 'V'), out b)) return -1;
            return a.CompareTo(b);
        }

        private static bool PayloadComplete(string root, out string missing)
        {
            foreach (string relative in RequiredPayload)
            {
                string path = Path.Combine(root, relative.Replace('\\', Path.DirectorySeparatorChar));
                try
                {
                    FileInfo info = new FileInfo(path);
                    if (!info.Exists || info.Length == 0)
                    {
                        missing = relative;
                        return false;
                    }
                }
                catch
                {
                    missing = relative;
                    return false;
                }
            }
            missing = null;
            return true;
        }

        private static void LogBootstrap(string message)
        {
            try
            {
                string log = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Grape", "bootstrap.log");
                Directory.CreateDirectory(Path.GetDirectoryName(log));
                File.AppendAllText(log, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + " " + message + Environment.NewLine, Encoding.UTF8);
            }
            catch { }
        }

        private static void ExtractWithProgress(string exe, Footer footer, string root)
        {
            using (SplashForm splash = new SplashForm())
            {
                splash.Show();
                Application.DoEvents();
                try
                {
                    using (FileStream file = new FileStream(exe, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                    using (SubStream sub = new SubStream(file, footer.Offset, footer.Length))
                    using (ZipArchive zip = new ZipArchive(sub, ZipArchiveMode.Read))
                    {
                        long total = 0;
                        foreach (ZipArchiveEntry entry in zip.Entries) total += Math.Max(0, entry.Length);
                        long done = 0;
                        splash.SetProgress(0, total);
                        foreach (ZipArchiveEntry entry in zip.Entries)
                        {
                            if (splash.Cancelled) throw new OperationCanceledException();
                            long entryLength = Math.Max(0, entry.Length);
                            string name = entry.FullName.Replace('\\', '/');
                            if (String.IsNullOrEmpty(name)) { done += entryLength; continue; }
                            bool isDir = name.EndsWith("/", StringComparison.Ordinal);
                            string relative = name.TrimEnd('/').Replace('/', Path.DirectorySeparatorChar);
                            if (relative.Length == 0) { done += entryLength; continue; }
                            string dest = Path.GetFullPath(Path.Combine(root, relative));
                            string rootPrefix = root + Path.DirectorySeparatorChar;
                            if (dest != root && !dest.StartsWith(rootPrefix, StringComparison.OrdinalIgnoreCase))
                                throw new InvalidDataException("Arquivo inválido no pacote: " + name);

                            if (isDir)
                            {
                                Directory.CreateDirectory(dest);
                                done += entryLength;
                                continue;
                            }

                            if (IsPreserved(relative))
                            {
                                done += entryLength;
                                continue;
                            }

                            string dir = Path.GetDirectoryName(dest);
                            if (!String.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
                            using (Stream input = entry.Open())
                            using (FileStream output = new FileStream(dest, FileMode.Create, FileAccess.Write, FileShare.None))
                            {
                                CopyStream(input, output, splash, entryLength, done, total);
                            }

                            done += entryLength;
                            splash.SetProgress(done, total);
                            Application.DoEvents();
                        }
                    }

                    Directory.CreateDirectory(Path.Combine(root, "data", "sessions"));
                    Directory.CreateDirectory(Path.Combine(root, "logs"));
                    Directory.CreateDirectory(Path.Combine(root, "deploy", "ca", "dist"));
                    Directory.CreateDirectory(Path.Combine(root, "portable", "mariadb", "data"));
                }
                finally
                {
                    splash.Close();
                }
            }
        }

        private static bool IsPreserved(string relative)
        {
            string value = relative.Replace('\\', '/').ToLowerInvariant();
            if (value == "config/local.php") return true;
            return value.StartsWith("data/", StringComparison.Ordinal)
                || value.StartsWith("logs/", StringComparison.Ordinal)
                || value.StartsWith("portable/mariadb/data/", StringComparison.Ordinal)
                || value.StartsWith("deploy/ca/dist/", StringComparison.Ordinal);
        }

        private static void CopyStream(Stream input, Stream output, SplashForm splash, long entryLength, long done, long total)
        {
            byte[] buffer = new byte[131072];
            long copied = 0;
            long nextReport = 2 * 1024 * 1024;
            int read;
            while ((read = input.Read(buffer, 0, buffer.Length)) > 0)
            {
                if (splash.Cancelled) throw new OperationCanceledException();
                output.Write(buffer, 0, read);
                copied += read;
                if (copied >= nextReport)
                {
                    splash.SetProgress(done + copied, total);
                    Application.DoEvents();
                    nextReport += 2 * 1024 * 1024;
                }
            }
        }

        private static string JoinArguments(string[] args)
        {
            if (args == null || args.Length == 0) return String.Empty;
            StringBuilder builder = new StringBuilder();
            for (int i = 0; i < args.Length; i++)
            {
                if (i > 0) builder.Append(' ');
                builder.Append(Quote(args[i]));
            }
            return builder.ToString();
        }

        private static string Quote(string value)
        {
            if (String.IsNullOrEmpty(value)) return "\"\"";
            if (value.IndexOfAny(new char[] { ' ', '\t', '\n', '\v', '\"' }) < 0) return value;
            return "\"" + value.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
        }

        private static string ReadMarker(string path)
        {
            try { return File.Exists(path) ? File.ReadAllText(path).Trim() : String.Empty; }
            catch { return String.Empty; }
        }

        private static Footer ReadFooter(string exe)
        {
            using (FileStream file = new FileStream(exe, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            {
                if (file.Length < FooterSize) throw new InvalidDataException("Pacote do Grape incompleto.");
                file.Seek(-FooterSize, SeekOrigin.End);
                byte[] footer = new byte[FooterSize];
                ReadExact(file, footer);
                string magic = Encoding.ASCII.GetString(footer, 24, 8);
                if (magic != Magic) throw new InvalidDataException("Pacote do Grape não reconhecido.");
                string version = Encoding.ASCII.GetString(footer, 0, 16).TrimEnd('\0', ' ');
                ulong length = BitConverter.ToUInt64(footer, 16);
                long offset = file.Length - FooterSize - (long)length;
                if (length == 0 || offset < 0) throw new InvalidDataException("Pacote do Grape inválido.");
                if (String.IsNullOrEmpty(version)) version = "dev";
                return new Footer(offset, (long)length, version);
            }
        }

        private static void ReadExact(Stream stream, byte[] buffer)
        {
            int offset = 0;
            while (offset < buffer.Length)
            {
                int read = stream.Read(buffer, offset, buffer.Length - offset);
                if (read <= 0) throw new EndOfStreamException();
                offset += read;
            }
        }

        private static string ShortHash(string text)
        {
            using (SHA1 sha = SHA1.Create())
            {
                byte[] hash = sha.ComputeHash(Encoding.UTF8.GetBytes(text ?? String.Empty));
                StringBuilder builder = new StringBuilder();
                for (int i = 0; i < 8; i++) builder.Append(hash[i].ToString("x2"));
                return builder.ToString();
            }
        }

        private struct Footer
        {
            public readonly long Offset;
            public readonly long Length;
            public readonly string Version;

            public Footer(long offset, long length, string version)
            {
                Offset = offset;
                Length = length;
                Version = version;
            }
        }

        private sealed class SubStream : Stream
        {
            private readonly Stream _base;
            private readonly long _start;
            private readonly long _length;
            private long _position;

            public SubStream(Stream baseStream, long start, long length)
            {
                _base = baseStream;
                _start = start;
                _length = length;
                _position = 0;
                _base.Position = _start;
            }

            public override bool CanRead { get { return true; } }
            public override bool CanSeek { get { return true; } }
            public override bool CanWrite { get { return false; } }
            public override long Length { get { return _length; } }
            public override long Position
            {
                get { return _position; }
                set { _position = value; _base.Position = _start + value; }
            }

            public override int Read(byte[] buffer, int offset, int count)
            {
                long remaining = _length - _position;
                if (remaining <= 0) return 0;
                if (count > remaining) count = (int)remaining;
                int read = _base.Read(buffer, offset, count);
                if (read > 0) _position += read;
                return read;
            }

            public override long Seek(long offset, SeekOrigin origin)
            {
                long target;
                if (origin == SeekOrigin.Begin) target = offset;
                else if (origin == SeekOrigin.Current) target = _position + offset;
                else target = _length + offset;
                if (target < 0 || target > _length) throw new IOException("Posição inválida no pacote.");
                _position = target;
                _base.Position = _start + target;
                return _position;
            }

            public override void Flush() { }
            public override void SetLength(long value) { throw new NotSupportedException(); }
            public override void Write(byte[] buffer, int offset, int count) { throw new NotSupportedException(); }
        }

        private sealed class SplashForm : Form
        {
            private readonly Label _detail;
            private readonly Label _percent;
            private readonly Panel _track;
            private readonly Panel _fill;
            private readonly Button _cancel;
            private bool _cancelled;

            public SplashForm()
            {
                Text = "Grape";
                ClientSize = new Size(560, 190);
                FormBorderStyle = FormBorderStyle.FixedDialog;
                ControlBox = false;
                MaximizeBox = false;
                MinimizeBox = false;
                StartPosition = FormStartPosition.CenterScreen;
                BackColor = Color.FromArgb(17, 17, 24);
                ForeColor = Color.FromArgb(244, 244, 248);
                Font = new Font("Segoe UI", 9.5f);
                TopMost = true;

                Label title = new Label();
                title.Text = "Preparando o Grape";
                title.Font = new Font("Segoe UI Semibold", 18f);
                title.ForeColor = ForeColor;
                title.SetBounds(30, 24, 500, 34);
                Controls.Add(title);

                _track = new Panel();
                _track.SetBounds(32, 114, 498, 6);
                _track.BackColor = Color.FromArgb(50, 48, 66);
                Controls.Add(_track);

                _fill = new Panel();
                _fill.SetBounds(0, 0, 0, 6);
                _fill.BackColor = Color.FromArgb(139, 92, 246);
                _track.Controls.Add(_fill);

                _detail = new Label();
                _detail.Text = "Extraindo os arquivos...";
                _detail.ForeColor = Color.FromArgb(190, 190, 204);
                _detail.AutoEllipsis = true;
                _detail.SetBounds(32, 78, 400, 22);
                Controls.Add(_detail);

                _percent = new Label();
                _percent.Text = "0%";
                _percent.TextAlign = ContentAlignment.MiddleRight;
                _percent.ForeColor = Color.FromArgb(190, 190, 204);
                _percent.SetBounds(440, 78, 90, 22);
                Controls.Add(_percent);

                _cancel = new Button();
                _cancel.Text = "Cancelar";
                _cancel.SetBounds(440, 144, 90, 28);
                _cancel.FlatStyle = FlatStyle.Flat;
                _cancel.FlatAppearance.BorderColor = Color.FromArgb(76, 70, 100);
                _cancel.BackColor = Color.FromArgb(30, 28, 42);
                _cancel.ForeColor = Color.FromArgb(220, 220, 232);
                _cancel.Click += delegate
                {
                    _cancelled = true;
                    _cancel.Enabled = false;
                    _detail.Text = "Cancelando...";
                };
                Controls.Add(_cancel);
            }

            public bool Cancelled { get { return _cancelled; } }

            public void SetProgress(long done, long total)
            {
                if (_cancelled) return;
                int percent = total > 0 ? (int)Math.Round(done * 100.0 / total) : 0;
                if (percent < 0) percent = 0;
                if (percent > 100) percent = 100;
                _percent.Text = percent + "%";
                _fill.Width = (int)Math.Round(_track.ClientSize.Width * percent / 100.0);
                _fill.Refresh();
            }

            protected override void OnShown(EventArgs e)
            {
                base.OnShown(e);
                _fill.Width = 0;
                _track.Refresh();
            }
        }
    }
}