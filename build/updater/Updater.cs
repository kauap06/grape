using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Grape.Update;

namespace Grape.Updater
{
    internal sealed class UpdaterOptions
    {
        public string Installer = String.Empty;
        public string Manifest = String.Empty;
        public string Signature = String.Empty;
        public string Root = String.Empty;
        public int ParentPid;
        public bool Silent;
        public bool NoRelaunch;

        public static UpdaterOptions Parse(string[] args)
        {
            UpdaterOptions options = new UpdaterOptions();
            if (args == null) return options;
            for (int i = 0; i < args.Length; i++)
            {
                string raw = args[i] ?? String.Empty;
                if (String.Equals(raw, "--silent", StringComparison.OrdinalIgnoreCase)) { options.Silent = true; continue; }
                if (String.Equals(raw, "--no-relaunch", StringComparison.OrdinalIgnoreCase)) { options.NoRelaunch = true; continue; }
                if (!raw.StartsWith("--", StringComparison.Ordinal)) continue;
                string key = raw.Substring(2);
                string value = null;
                int equals = key.IndexOf('=');
                if (equals >= 0)
                {
                    value = key.Substring(equals + 1);
                    key = key.Substring(0, equals);
                }
                else if (i + 1 < args.Length && !String.IsNullOrWhiteSpace(args[i + 1]) && !args[i + 1].StartsWith("--", StringComparison.Ordinal))
                {
                    value = args[++i];
                }
                if (value == null) continue;
                if (String.Equals(key, "installer", StringComparison.OrdinalIgnoreCase)) options.Installer = value;
                else if (String.Equals(key, "manifest", StringComparison.OrdinalIgnoreCase)) options.Manifest = value;
                else if (String.Equals(key, "signature", StringComparison.OrdinalIgnoreCase)) options.Signature = value;
                else if (String.Equals(key, "root", StringComparison.OrdinalIgnoreCase)) options.Root = value;
                else if (String.Equals(key, "parent-pid", StringComparison.OrdinalIgnoreCase))
                {
                    int pid;
                    if (Int32.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out pid)) options.ParentPid = pid;
                }
            }
            return options;
        }
    }

    internal enum UpdaterOutcome
    {
        Success,
        Recovered,
        Failed,
        RecoveryFailed
    }

    internal sealed class UpdaterResult
    {
        public UpdaterOutcome Outcome;
        public string Message = String.Empty;
        public string InstallerLog = String.Empty;
        public string BackupPath = String.Empty;
        public string Version = String.Empty;
    }

    internal sealed class UpdaterEngine
    {
        private static readonly string[] ExcludedPaths = new string[]
        {
            "data",
            "logs",
            "portable\\php\\opcache", // cache regenerável; caminhos internos podem exceder o limite do Windows
            "portable\\mariadb\\data",
            "config\\local.php",
            ".backup-complete"
        };

        private readonly UpdaterOptions _options;
        private readonly Action<string> _report;
        private readonly Action<int, string> _progress;
        private string _root;
        private string _oldVersion;
        private string _installer;
        private string _installerLog;
        private long _installerSize;
        private string _installerSha256;
        private string _backupPath;
        private string _targetVersion;
        private bool _installStarted;

        public UpdaterEngine(UpdaterOptions options, Action<string> report, Action<int, string> progress)
        {
            _options = options;
            _report = report;
            _progress = progress;
        }

        public UpdaterResult Run()
        {
            UpdaterResult result = new UpdaterResult();
            try
            {
                UpdateLog.Initialize("updater.log");
                UpdateLog.Write("Updater started; pid=" + Process.GetCurrentProcess().Id + "; args root=" + _options.Root +
                    "; installer=" + _options.Installer + "; parent=" + _options.ParentPid);
                ValidateOptions();
                ReadInstalledVersion();
                UpdateManifest manifest = VerifyManifestAndInstaller();
                _targetVersion = manifest.Version;
                _installerSize = manifest.Size;
                _installerSha256 = manifest.Sha256;
                result.Version = manifest.Version;

                Report("Aguardando o Grape fechar...");
                WaitForParent();
                WaitForServices();

                Report("Criando cópia de segurança...");
                SetState("backing_up", "Criando cópia de segurança da versão atual...", String.Empty);
                _backupPath = CreateBackup();
                result.BackupPath = _backupPath;

                // O instalador é verificado novamente imediatamente antes de
                // executar, para não confiar em um arquivo que mudou no disco.
                VerifyInstaller(manifest, true);
                _installerLog = Path.Combine(UpdateProtocol.UpdateLogsDir,
                    "installer-" + manifest.Version + "-" + DateTime.UtcNow.ToString("yyyyMMddHHmmss", CultureInfo.InvariantCulture) + ".log");
                result.InstallerLog = _installerLog;
                Report("Instalando a versão " + manifest.Version + "...");
                SetState("installing", "Instalando a versão " + manifest.Version + "...", String.Empty);
                _installStarted = true;
                RunInstaller();
                VerifyInstalledVersion(manifest.Version);
                WritePayloadVersion(manifest.Version);
                SetState("updated", "Grape atualizado para a versão " + manifest.Version + ".", String.Empty);
                UpdateLog.Write("Update succeeded: " + _oldVersion + " -> " + manifest.Version);
                result.Outcome = UpdaterOutcome.Success;
                result.Message = "Grape atualizado para a versão " + manifest.Version + ".";
                Report("Atualização concluída. Abrindo o Grape...");
                return result;
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Updater failed", ex);
                string message = ex is UpdateException ? ((UpdateException)ex).UserMessage :
                    "Não foi possível concluir a atualização.";
                result.Message = message;
                result.InstallerLog = _installerLog ?? String.Empty;
                result.BackupPath = _backupPath ?? String.Empty;

                if (_installStarted && !String.IsNullOrWhiteSpace(_backupPath))
                {
                    Report("Restaurando a versão anterior...");
                    SetState("restoring", "A instalação não foi concluída. Restaurando a versão anterior...", message);
                    try
                    {
                        RestoreBackup();
                        SetState("failed", "A atualização não foi concluída. A versão anterior foi restaurada.", message);
                        result.Outcome = UpdaterOutcome.Recovered;
                        result.Message = "A atualização não foi concluída. A versão anterior foi restaurada e será aberta novamente.";
                        Report("Versão anterior restaurada. Abrindo o Grape...");
                        return result;
                    }
                    catch (Exception restoreError)
                    {
                        UpdateLog.Exception("Rollback failed", restoreError);
                        string recovery = "A atualização falhou e não foi possível restaurar automaticamente. " +
                            "A cópia de segurança está em " + _backupPath + ". Registros: " + UpdateProtocol.UpdateLogsDir;
                        SetState("recovery_failed", recovery, restoreError.Message);
                        result.Outcome = UpdaterOutcome.RecoveryFailed;
                        result.Message = recovery;
                        return result;
                    }
                }

                SetState("failed", message, message);
                result.Outcome = UpdaterOutcome.Failed;
                return result;
            }
        }

        private void ValidateOptions()
        {
            if (String.IsNullOrWhiteSpace(_options.Root)) throw new UpdateException("install", "A pasta de instalação não foi informada.", "Missing root.");
            _root = Path.GetFullPath(_options.Root).TrimEnd(Path.DirectorySeparatorChar);
            if (String.Equals(_root, Path.GetPathRoot(_root), StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("install", "A pasta de instalação é inválida.", "Root is a drive root.");
            if (!Directory.Exists(_root)) throw new UpdateException("install", "A pasta de instalação não existe.", "Root missing: " + _root);
            if (!File.Exists(Path.Combine(_root, "Grape.exe")) || !File.Exists(Path.Combine(_root, "VERSION")))
                throw new UpdateException("install", "A instalação do Grape está incompleta.", "Root is not a Grape installation: " + _root);
            if (_options.ParentPid <= 0) throw new UpdateException("install", "O processo do Grape não foi informado.", "Invalid parent pid.");
            if (_options.ParentPid == Process.GetCurrentProcess().Id) throw new UpdateException("install", "O processo do Grape é inválido.", "Parent pid is updater.");

            string updateBase = Path.GetFullPath(UpdateProtocol.UpdateBaseDir).TrimEnd(Path.DirectorySeparatorChar);
            if (IsInside(_root, updateBase) || IsInside(updateBase, _root))
                throw new UpdateException("install", "A pasta de atualizações não pode ficar dentro da instalação.", "Update dir/root overlap.");

            _options.Manifest = Path.GetFullPath(_options.Manifest);
            _options.Signature = Path.GetFullPath(_options.Signature);
            if (!String.Equals(_options.Manifest, Path.GetFullPath(UpdateProtocol.CachedManifestPath), StringComparison.OrdinalIgnoreCase) ||
                !String.Equals(_options.Signature, Path.GetFullPath(UpdateProtocol.CachedSignaturePath), StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("security", "O manifesto de atualização não está no local esperado.", "Unexpected manifest path.");
            if (!File.Exists(_options.Manifest) || !File.Exists(_options.Signature))
                throw new UpdateException("security", "O manifesto assinado da atualização não foi encontrado.", "Manifest/signature missing.");
        }

        private void ReadInstalledVersion()
        {
            string value = File.ReadAllText(Path.Combine(_root, "VERSION"), Encoding.UTF8).Trim();
            if (!UpdateVersions.TryNormalize(value, out _oldVersion))
                throw new UpdateException("install", "A versão instalada do Grape é inválida.", "Invalid installed VERSION: " + value);
        }

        private UpdateManifest VerifyManifestAndInstaller()
        {
            byte[] bytes = File.ReadAllBytes(_options.Manifest);
            string signature = File.ReadAllText(_options.Signature, Encoding.UTF8);
            if (!UpdateManifest.VerifySignature(bytes, signature))
                throw new UpdateException("security", "A assinatura do manifesto de atualização é inválida. A instalação foi cancelada.", "Manifest signature invalid.");
            UpdateManifest manifest = UpdateManifest.Parse(Encoding.UTF8.GetString(bytes));
            if (!UpdateVersions.IsNewer(manifest.Version, _oldVersion))
                throw new UpdateException("install", "A atualização não é mais nova que a versão instalada. A instalação foi cancelada.",
                    "Downgrade blocked: " + manifest.Version + " <= " + _oldVersion);
            string expected = Path.GetFullPath(UpdateProtocol.GetInstallerPath(manifest.Asset));
            _options.Installer = Path.GetFullPath(_options.Installer);
            if (!String.Equals(expected, _options.Installer, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("security", "O instalador não está no local esperado.", "Unexpected installer path.");
            _installer = expected;
            VerifyInstaller(manifest, false);
            UpdateLog.Write("Manifest verified: " + _oldVersion + " -> " + manifest.Version + "; installer=" + _installer);
            return manifest;
        }

        private void VerifyInstaller(UpdateManifest manifest, bool beforeInstall)
        {
            if (!File.Exists(_installer))
                throw new UpdateException("security", "O instalador da atualização não foi encontrado.", "Installer missing: " + _installer);
            FileInfo file = new FileInfo(_installer);
            if (file.Length != manifest.Size)
                throw new UpdateException("security", "O tamanho do instalador não confere com o manifesto.",
                    "Installer size mismatch: " + file.Length + " / " + manifest.Size);
            string actual = UpdateFiles.ComputeSha256(_installer);
            if (!String.Equals(actual, manifest.Sha256, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("security", "A verificação de integridade do instalador falhou. A instalação foi cancelada.",
                    "Installer SHA-256 mismatch: " + actual);
            UpdateLog.Write((beforeInstall ? "Installer re-verified immediately before install: " : "Installer verified: ") + actual);
        }

        private void WaitForParent()
        {
            try
            {
                Process parent = Process.GetProcessById(_options.ParentPid);
                UpdateLog.Write("Waiting for parent process " + _options.ParentPid + " (" + SafeProcessName(parent) + ") to exit.");
                if (!parent.WaitForExit(120000))
                {
                    throw new UpdateException("install", "O Grape não fechou a tempo. Feche o aplicativo e tente novamente.",
                        "Parent process did not exit within 120 seconds.");
                }
                UpdateLog.Write("Parent process exited.");
            }
            catch (ArgumentException)
            {
                UpdateLog.Write("Parent process was already gone.");
            }
        }

        private void WaitForServices()
        {
            UpdateLog.Write("Waiting for local service ports to be released.");
            DateTime deadline = DateTime.UtcNow.AddSeconds(60);
            while (DateTime.UtcNow < deadline)
            {
                bool busy = false;
                try
                {
                    IPEndPoint[] listeners = IPGlobalProperties.GetIPGlobalProperties().GetActiveTcpListeners();
                    foreach (IPEndPoint listener in listeners)
                    {
                        foreach (int port in UpdateProtocol.ServicePorts)
                        {
                            if (listener.Port == port) { busy = true; break; }
                        }
                        if (busy) break;
                    }
                }
                catch (Exception ex)
                {
                    UpdateLog.Exception("Could not enumerate TCP listeners", ex);
                    return;
                }
                if (!busy)
                {
                    UpdateLog.Write("Service ports are free.");
                    Thread.Sleep(800);
                    return;
                }
                Thread.Sleep(500);
            }
            UpdateLog.Write("Service ports are still active; proceeding with the installer without terminating unrelated processes.");
        }

        private string CreateBackup()
        {
            string folder = Path.Combine(UpdateProtocol.BackupRoot, "app-" + _oldVersion + "-to-" +
                Path.GetFileNameWithoutExtension(_installer).Replace(UpdateProtocol.InstallerPrefix, String.Empty));
            folder = Path.GetFullPath(folder);
            if (IsInside(folder, _root) || IsInside(_root, folder))
                throw new UpdateException("install", "A cópia de segurança não pode ficar dentro da instalação.", "Unsafe backup path.");
            string marker = Path.Combine(folder, ".backup-complete");
            if (File.Exists(marker) && File.Exists(Path.Combine(folder, "VERSION")) && File.Exists(Path.Combine(folder, "Grape.exe")))
            {
                string backupVersion = File.ReadAllText(Path.Combine(folder, "VERSION"), Encoding.UTF8).Trim();
                string normalizedBackup;
                if (UpdateVersions.TryNormalize(backupVersion, out normalizedBackup) &&
                    String.Equals(normalizedBackup, _oldVersion, StringComparison.Ordinal))
                {
                    UpdateLog.Write("Reusing complete backup: " + folder);
                    _progress(100, "Cópia de segurança já existente");
                    return folder;
                }
                UpdateLog.Write("Discarding stale backup from version " + backupVersion);
            }
            if (Directory.Exists(folder)) Directory.Delete(folder, true);
            Directory.CreateDirectory(folder);
            long total = GetTreeSize(_root);
            string driveRoot = Path.GetPathRoot(folder);
            if (!String.IsNullOrEmpty(driveRoot))
            {
                DriveInfo drive = new DriveInfo(driveRoot);
                long required = total + 512L * 1024 * 1024;
                if (drive.AvailableFreeSpace < required)
                    throw new UpdateException("disk", "Não há espaço em disco suficiente para criar a cópia de segurança da atualização.",
                        "Backup space: free=" + drive.AvailableFreeSpace + "; required=" + required);
            }
            UpdateLog.Write("Creating backup at " + folder + "; estimated bytes=" + total);
            long copied = 0;
            CopyTree(_root, folder, delegate(long bytes, string relative)
            {
                copied += bytes;
                int percent = total <= 0 ? 0 : (int)Math.Min(99, Math.Round(copied * 100.0 / total));
                _progress(percent, "Copiando " + relative);
            });
            File.WriteAllText(marker, DateTime.UtcNow.ToString("o", CultureInfo.InvariantCulture), new UTF8Encoding(false));
            UpdateLog.Write("Backup complete: " + folder);
            _progress(100, "Cópia de segurança concluída");
            return folder;
        }

        private void RunInstaller()
        {
            if (!File.Exists(_installer)) throw new UpdateException("install", "O instalador desapareceu antes da instalação.", "Installer missing.");
            Directory.CreateDirectory(UpdateProtocol.UpdateLogsDir);
            string arguments = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=" + Quote(_installerLog) + " /DIR=" + Quote(_root);
            UpdateLog.Write("Running installer: " + _installer + " " + arguments);
            Process process = new Process();
            process.StartInfo.FileName = _installer;
            process.StartInfo.Arguments = arguments;
            process.StartInfo.WorkingDirectory = Path.GetDirectoryName(_installer);
            process.StartInfo.UseShellExecute = false;
            process.StartInfo.CreateNoWindow = true;
            process.StartInfo.WindowStyle = ProcessWindowStyle.Hidden;
            if (!process.Start()) throw new UpdateException("install", "Não foi possível iniciar o instalador.", "Process.Start returned false.");
            UpdateLog.Write("Installer started; pid=" + process.Id);
            process.WaitForExit();
            int exitCode = process.ExitCode;
            process.Dispose();
            UpdateLog.Write("Installer exited with code " + exitCode);
            if (exitCode != 0)
                throw new UpdateException("install", "O instalador não concluiu a atualização. Código " + exitCode + ".",
                    "Installer exit code " + exitCode + "; log=" + _installerLog);
        }

        private void VerifyInstalledVersion(string expected)
        {
            string versionFile = Path.Combine(_root, "VERSION");
            if (!File.Exists(versionFile) || !File.Exists(Path.Combine(_root, "Grape.exe")))
                throw new UpdateException("install", "A nova versão não foi instalada completamente.", "Missing VERSION or Grape.exe after install.");
            string actual = File.ReadAllText(versionFile, Encoding.UTF8).Trim();
            string normalized;
            if (!UpdateVersions.TryNormalize(actual, out normalized) || !String.Equals(normalized, expected, StringComparison.Ordinal))
                throw new UpdateException("install", "A versão instalada não confere com a atualização.", "Installed version mismatch: " + actual);
            UpdateLog.Write("Installed version verified: " + actual);
        }

        private void WritePayloadVersion(string version)
        {
            string path = Path.Combine(_root, ".payload-version");
            string temporary = path + ".tmp";
            File.WriteAllText(temporary, version + Environment.NewLine, new UTF8Encoding(false));
            if (File.Exists(path))
            {
                try { File.Replace(temporary, path, null); }
                catch
                {
                    File.Copy(temporary, path, true);
                    File.Delete(temporary);
                }
            }
            else File.Move(temporary, path);
            UpdateLog.Write("Wrote .payload-version " + version);
        }

        private void RestoreBackup()
        {
            if (String.IsNullOrWhiteSpace(_backupPath) || !Directory.Exists(_backupPath))
                throw new UpdateException("recovery", "A cópia de segurança da versão anterior não foi encontrada.", "Backup missing.");
            if (!File.Exists(Path.Combine(_backupPath, "VERSION")) || !File.Exists(Path.Combine(_backupPath, "Grape.exe")))
                throw new UpdateException("recovery", "A cópia de segurança está incompleta.", "Backup VERSION or Grape.exe missing.");
            string backupVersion = File.ReadAllText(Path.Combine(_backupPath, "VERSION"), Encoding.UTF8).Trim();
            string normalized;
            if (!UpdateVersions.TryNormalize(backupVersion, out normalized) || !String.Equals(normalized, _oldVersion, StringComparison.Ordinal))
                throw new UpdateException("recovery", "A cópia de segurança não corresponde à versão anterior.", "Backup version mismatch before restore: " + backupVersion);
            UpdateLog.Write("Restoring backup from " + _backupPath);
            CopyTree(_backupPath, _root, delegate(long bytes, string relative) { _progress(-1, "Restaurando " + relative); });
            string current = File.ReadAllText(Path.Combine(_root, "VERSION"), Encoding.UTF8).Trim();
            if (!String.Equals(current, backupVersion, StringComparison.Ordinal) || !File.Exists(Path.Combine(_root, "Grape.exe")))
                throw new UpdateException("recovery", "A restauração não foi concluída.", "Restored VERSION or Grape.exe mismatch: " + current);
            string payload = Path.Combine(_backupPath, ".payload-version");
            if (File.Exists(payload))
            {
                File.Copy(payload, Path.Combine(_root, ".payload-version"), true);
            }
            else
            {
                File.WriteAllText(Path.Combine(_root, ".payload-version"), _oldVersion + Environment.NewLine, new UTF8Encoding(false));
            }
            UpdateLog.Write("Backup restored successfully: " + _oldVersion);
            _progress(100, "Versão anterior restaurada");
        }

        private void SetState(string status, string message, string error)
        {
            try
            {
                UpdateState state = UpdateState.Load();
                if (state == null) state = new UpdateState();
                state.CurrentVersion = status == "updated" ? _targetVersion : _oldVersion;
                state.TargetVersion = status == "updated" ? String.Empty : (_targetVersion ?? state.TargetVersion ?? String.Empty);
                state.Status = status;
                state.Message = message ?? String.Empty;
                state.LastError = error ?? String.Empty;
                state.InstallerPath = _installer ?? String.Empty;
                state.InstallerSize = _installerSize;
                state.InstallerSha256 = _installerSha256 ?? String.Empty;
                state.ManifestPath = _options.Manifest ?? String.Empty;
                state.SignaturePath = _options.Signature ?? String.Empty;
                state.BackupPath = _backupPath ?? String.Empty;
                state.InstallerLog = _installerLog ?? String.Empty;
                state.NoticeShown = false;
                state.Save();
            }
            catch (Exception ex) { UpdateLog.Exception("Could not save updater state", ex); }
        }

        private static long GetTreeSize(string source)
        {
            long total = 0;
            Stack<string> pending = new Stack<string>();
            pending.Push(source);
            while (pending.Count > 0)
            {
                string directory = pending.Pop();
                foreach (string file in Directory.GetFiles(directory))
                {
                    string relative = Relative(source, file);
                    if (IsExcluded(relative)) continue;
                    try { total += new FileInfo(file).Length; } catch { }
                }
                foreach (string child in Directory.GetDirectories(directory))
                {
                    string relative = Relative(source, child);
                    if (IsExcluded(relative)) continue;
                    FileAttributes attributes = File.GetAttributes(child);
                    if ((attributes & FileAttributes.ReparsePoint) != 0) continue;
                    pending.Push(child);
                }
            }
            return total;
        }

        private static void CopyTree(string source, string destination, Action<long, string> progress)
        {
            Stack<string> pending = new Stack<string>();
            pending.Push(source);
            while (pending.Count > 0)
            {
                string directory = pending.Pop();
                foreach (string file in Directory.GetFiles(directory))
                {
                    string relative = Relative(source, file);
                    if (IsExcluded(relative)) continue;
                    string target = Path.Combine(destination, relative);
                    string targetDirectory = Path.GetDirectoryName(target);
                    if (!Directory.Exists(targetDirectory)) Directory.CreateDirectory(targetDirectory);
                    long length = new FileInfo(file).Length;
                    try
                    {
                        if (File.Exists(target))
                        {
                            try { File.SetAttributes(target, FileAttributes.Normal); } catch { }
                        }
                        File.Copy(file, target, true);
                        try { File.SetLastWriteTimeUtc(target, File.GetLastWriteTimeUtc(file)); } catch { }
                        if (progress != null) progress(length, relative);
                    }
                    catch (Exception ex)
                    {
                        throw new UpdateException("disk", "Não foi possível copiar um arquivo da atualização: " + relative,
                            "Copy failed: " + file + " -> " + target + ": " + ex.Message, ex);
                    }
                }
                foreach (string child in Directory.GetDirectories(directory))
                {
                    string relative = Relative(source, child);
                    if (IsExcluded(relative)) continue;
                    FileAttributes attributes = File.GetAttributes(child);
                    if ((attributes & FileAttributes.ReparsePoint) != 0) continue;
                    pending.Push(child);
                }
            }
        }

        private static bool IsExcluded(string relative)
        {
            string normalized = (relative ?? String.Empty).Replace('/', '\\').TrimEnd('\\');
            foreach (string excluded in ExcludedPaths)
            {
                if (normalized.Equals(excluded, StringComparison.OrdinalIgnoreCase) ||
                    normalized.StartsWith(excluded + "\\", StringComparison.OrdinalIgnoreCase)) return true;
            }
            return false;
        }

        private static string Relative(string root, string path)
        {
            string fullRoot = Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            string fullPath = Path.GetFullPath(path);
            return fullPath.StartsWith(fullRoot, StringComparison.OrdinalIgnoreCase) ? fullPath.Substring(fullRoot.Length) : Path.GetFileName(path);
        }

        private static bool IsInside(string candidate, string parent)
        {
            string a = Path.GetFullPath(candidate).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            string b = Path.GetFullPath(parent).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            return a.StartsWith(b, StringComparison.OrdinalIgnoreCase);
        }

        private static string Quote(string value)
        {
            if (value == null) return "\"\"";
            return "\"" + value.Replace("\"", "\\\"") + "\"";
        }

        private static string SafeProcessName(Process process)
        {
            try { return process.ProcessName; } catch { return "unknown"; }
        }

        private void Report(string message)
        {
            UpdateLog.Write(message);
            try { if (_report != null) _report(message); } catch { }
        }

        public static void LaunchApplication(string root, bool fromUpdate)
        {
            string executable = Path.Combine(root, "Grape.exe");
            if (!File.Exists(executable)) return;
            ProcessStartInfo start = new ProcessStartInfo(executable);
            start.WorkingDirectory = root;
            start.UseShellExecute = true;
            if (fromUpdate) start.Arguments = "--from-update";
            Process.Start(start);
        }
    }
}