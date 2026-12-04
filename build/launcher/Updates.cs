using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Grape.Update;

namespace Grape.Launcher
{
    internal enum UpdatePhase
    {
        Idle,
        Checking,
        Downloading,
        Ready,
        Launching,
        NoUpdate,
        Failed
    }

    internal sealed class UpdateStatusEventArgs : EventArgs
    {
        public UpdatePhase Phase;
        public string Message;
        public UpdateManifest Manifest;
        public long Downloaded;
        public long Total;
        public string Error;
        public bool CanRetry;
    }

    internal sealed class RemoteRelease
    {
        public UpdateManifest Manifest;
        public byte[] ManifestBytes;
        public string SignatureText;
        public string ManifestUrl;
        public string Tag;
    }

    internal sealed class UpdateManager : IDisposable
    {
        private readonly string _root;
        private readonly string _currentVersion;
        private readonly object _sync = new object();
        private CancellationTokenSource _cancellation;
        private Task _task;
        private UpdateManifest _manifest;
        private UpdateState _state;
        private bool _started;
        private bool _disposed;
        private UpdatePhase _lastPhase = UpdatePhase.Idle;
        private string _lastVersion;

        public event EventHandler<UpdateStatusEventArgs> StatusChanged;

        public UpdateManager(string root)
        {
            _root = Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar);
            _currentVersion = AppInfo.ResolveInstalledVersion(_root);
            UpdateLog.Initialize("launcher-update.log");
            UpdateFiles.EnsureUpdateDirectories();
            try { _state = UpdateState.Load(); } catch { _state = null; }
        }

        public string CurrentVersion { get { return _currentVersion; } }

        public UpdateManifest Manifest
        {
            get { lock (_sync) { return _manifest; } }
        }

        public UpdateState State
        {
            get { lock (_sync) { return _state; } }
        }

        public void Start()
        {
            lock (_sync)
            {
                if (_disposed || _started) return;
                _started = true;
                _cancellation = new CancellationTokenSource();
                _task = Task.Run(new Action(delegate { RunAsync(_cancellation.Token); }));
            }
        }

        private void RunAsync(CancellationToken token)
        {
            try
            {
                UpdateLog.Write("Update check started; current=" + _currentVersion + "; root=" + _root);
                Publish(UpdatePhase.Checking, "Verificando atualizações...", null, 0, 0, null, false);

                // Uma atualização já baixada e autenticada continua disponível
                // mesmo se a rede estiver indisponível nesta abertura.
                RemoteRelease cached = TryLoadCachedRelease();
                if (cached != null && UpdateVersions.IsNewer(cached.Manifest.Version, _currentVersion))
                {
                    lock (_sync) { _manifest = cached.Manifest; }
                    if (UpdateFiles.HasExpectedInstaller(UpdateProtocol.GetInstallerPath(cached.Manifest.Asset), cached.Manifest.Size, cached.Manifest.Sha256))
                    {
                        MarkReady(cached, true);
                    }
                }

                RemoteRelease release;
                try
                {
                    release = FetchLatestRelease(token);
                }
                catch (OperationCanceledException) { throw; }
                catch (UpdateException ex)
                {
                    if (ex.Kind == "security" || ex.Kind == "manifest")
                    {
                        UpdateLog.Exception("Remote release rejected", ex);
                        Fail(ex.UserMessage, false);
                        return;
                    }

                    // Falha de rede/limite de consultas na abertura não é uma
                    // atualização com problema: o aplicativo continua normal e
                    // tenta de novo na próxima vez. Se já existe um instalador
                    // assinado em cache, ele continua disponível.
                    UpdateLog.Exception("GitHub check unavailable", ex);
                    if (cached != null && UpdateVersions.IsNewer(cached.Manifest.Version, _currentVersion) &&
                        UpdateFiles.HasExpectedInstaller(UpdateProtocol.GetInstallerPath(cached.Manifest.Asset), cached.Manifest.Size, cached.Manifest.Sha256))
                    {
                        UpdateLog.Write("Online check failed; using cached signed update " + cached.Manifest.Version);
                        return;
                    }
                    UpdateLog.Write("Update check unavailable; continuing without update UI.");
                    Publish(UpdatePhase.NoUpdate, "Não foi possível verificar atualizações agora.", null, 0, 0, null, false);
                    return;
                }
                catch (Exception ex)
                {
                    UpdateLog.Exception("Could not check GitHub releases", ex);
                    if (cached != null && UpdateVersions.IsNewer(cached.Manifest.Version, _currentVersion) &&
                        UpdateFiles.HasExpectedInstaller(UpdateProtocol.GetInstallerPath(cached.Manifest.Asset), cached.Manifest.Size, cached.Manifest.Sha256))
                    {
                        UpdateLog.Write("Online check failed; using cached signed update " + cached.Manifest.Version);
                        return;
                    }
                    UpdateLog.Write("Update check unavailable; continuing without update UI.");
                    Publish(UpdatePhase.NoUpdate, "Não foi possível verificar atualizações agora.", null, 0, 0, null, false);
                    return;
                }

                if (release == null)
                {
                    Publish(UpdatePhase.NoUpdate, "Nenhuma atualização disponível.", null, 0, 0, null, false);
                    return;
                }

                if (!UpdateVersions.IsNewer(release.Manifest.Version, _currentVersion))
                {
                    UpdateLog.Write("No newer release; latest=" + release.Manifest.Version + "; current=" + _currentVersion);
                    lock (_sync) { _manifest = null; }
                    _state = new UpdateState();
                    _state.CurrentVersion = _currentVersion;
                    _state.Status = "uptodate";
                    _state.Message = "O Grape está atualizado.";
                    _state.Save();
                    CleanupCache(null);
                    Publish(UpdatePhase.NoUpdate, "O Grape está atualizado.", null, 0, 0, null, false);
                    return;
                }

                lock (_sync) { _manifest = release.Manifest; }
                UpdateState downloading = new UpdateState();
                downloading.CurrentVersion = _currentVersion;
                downloading.TargetVersion = release.Manifest.Version;
                downloading.Status = "downloading";
                downloading.Message = "Baixando atualização...";
                downloading.InstallerPath = UpdateProtocol.GetInstallerPath(release.Manifest.Asset);
                downloading.InstallerSha256 = release.Manifest.Sha256;
                downloading.InstallerSize = release.Manifest.Size;
                downloading.ManifestUrl = release.ManifestUrl;
                downloading.ManifestPath = UpdateProtocol.CachedManifestPath;
                downloading.SignaturePath = UpdateProtocol.CachedSignaturePath;
                downloading.NotesUrl = release.Manifest.NotesUrl;
                downloading.Attempt = 1;
                ReplaceState(downloading);

                if (!UpdateFiles.HasExpectedInstaller(downloading.InstallerPath, downloading.InstallerSize, downloading.InstallerSha256))
                {
                    DownloadInstaller(release.Manifest, token);
                }
                else
                {
                    UpdateLog.Write("Reusing validated installer in cache: " + downloading.InstallerPath);
                }

                MarkReady(release, false);
            }
            catch (OperationCanceledException)
            {
                UpdateLog.Write("Update check cancelled; partial download is kept for resume.");
                UpdateState state = UpdateState.Load();
                if (state != null && state.Status == "downloading")
                {
                    state.Status = "paused";
                    state.Message = "Download pausado.";
                    state.Save();
                }
            }
            catch (UpdateException ex)
            {
                UpdateLog.Exception("Update failed", ex);
                Fail(ex.UserMessage, ex.Kind == "download" || ex.Kind == "network" || ex.Kind == "disk");
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Unexpected update failure", ex);
                Fail("Não foi possível atualizar o Grape.", false);
            }
        }

        private void MarkReady(RemoteRelease release, bool cached)
        {
            lock (_sync) { _manifest = release.Manifest; }
            UpdateState state = new UpdateState();
            state.CurrentVersion = _currentVersion;
            state.TargetVersion = release.Manifest.Version;
            state.Status = "ready";
            state.Message = "Atualização pronta para instalar.";
            state.InstallerPath = UpdateProtocol.GetInstallerPath(release.Manifest.Asset);
            state.InstallerSha256 = release.Manifest.Sha256;
            state.InstallerSize = release.Manifest.Size;
            state.DownloadedBytes = release.Manifest.Size;
            state.ManifestUrl = release.ManifestUrl;
            state.ManifestPath = UpdateProtocol.CachedManifestPath;
            state.SignaturePath = UpdateProtocol.CachedSignaturePath;
            state.NotesUrl = release.Manifest.NotesUrl;
            state.Attempt = cached ? 0 : 1;
            ReplaceState(state);
            CleanupCache(release.Manifest.Asset);
            UpdateLog.Write("Update ready: version=" + release.Manifest.Version + "; installer=" + state.InstallerPath + "; cached=" + cached);
            Publish(UpdatePhase.Ready, "Atualização pronta para instalar.", release.Manifest, release.Manifest.Size, release.Manifest.Size, null, false);
        }

        private void Fail(string message, bool canRetry)
        {
            UpdateState state = _state;
            if (state == null) state = new UpdateState();
            state.CurrentVersion = _currentVersion;
            state.Status = "failed";
            state.Message = message ?? "Não foi possível atualizar o Grape.";
            state.LastError = message ?? "Não foi possível atualizar o Grape.";
            state.NoticeShown = false;
            ReplaceState(state);
            Publish(UpdatePhase.Failed, state.Message, null, 0, 0, state.Message, canRetry);
        }

        private void ReplaceState(UpdateState state)
        {
            lock (_sync) { _state = state; }
            try { state.Save(); } catch (Exception ex) { UpdateLog.Exception("Could not persist update state", ex); }
        }

        private void Publish(UpdatePhase phase, string message, UpdateManifest manifest, long downloaded, long total, string error, bool canRetry)
        {
            lock (_sync)
            {
                string key = phase.ToString() + "|" + (manifest == null ? String.Empty : manifest.Version);
                if (phase != UpdatePhase.Downloading && phase == _lastPhase && key == _lastVersion) return;
                _lastPhase = phase;
                _lastVersion = key;
            }
            EventHandler<UpdateStatusEventArgs> handler = StatusChanged;
            if (handler == null) return;
            UpdateStatusEventArgs args = new UpdateStatusEventArgs();
            args.Phase = phase;
            args.Message = message;
            args.Manifest = manifest;
            args.Downloaded = downloaded;
            args.Total = total;
            args.Error = error;
            args.CanRetry = canRetry;
            try { handler(this, args); }
            catch (Exception ex) { UpdateLog.Exception("Update UI callback failed", ex); }
        }

        public void Dispose()
        {
            lock (_sync)
            {
                if (_disposed) return;
                _disposed = true;
                try { if (_cancellation != null) _cancellation.Cancel(); } catch { }
            }
        }

        private RemoteRelease TryLoadCachedRelease()
        {
            try
            {
                if (!File.Exists(UpdateProtocol.CachedManifestPath) || !File.Exists(UpdateProtocol.CachedSignaturePath)) return null;
                byte[] bytes = File.ReadAllBytes(UpdateProtocol.CachedManifestPath);
                string signature = File.ReadAllText(UpdateProtocol.CachedSignaturePath, Encoding.UTF8);
                if (!UpdateManifest.VerifySignature(bytes, signature))
                {
                    UpdateLog.Write("Cached manifest signature is invalid; ignoring cache.");
                    return null;
                }
                UpdateManifest manifest = UpdateManifest.Parse(Encoding.UTF8.GetString(bytes));
                RemoteRelease release = new RemoteRelease();
                release.Manifest = manifest;
                release.ManifestBytes = bytes;
                release.SignatureText = signature;
                release.ManifestUrl = UpdateProtocol.FallbackManifestUrl;
                release.Tag = manifest.Tag;
                return release;
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Could not use cached manifest", ex);
                return null;
            }
        }

        private RemoteRelease FetchLatestRelease(CancellationToken token)
        {
            Exception apiFailure = null;
            try
            {
                return FetchFromApi(token);
            }
            catch (OperationCanceledException) { throw; }
            catch (UpdateException ex)
            {
                if (ex.Kind == "security" || ex.Kind == "manifest") throw;
                apiFailure = ex;
                UpdateLog.Exception("GitHub API check failed; trying signed static manifest", ex);
            }
            catch (Exception ex)
            {
                apiFailure = ex;
                UpdateLog.Exception("GitHub API check failed; trying signed static manifest", ex);
            }

            try
            {
                return FetchFromFallback(token);
            }
            catch (OperationCanceledException) { throw; }
            catch (UpdateException ex)
            {
                if (ex.Kind == "security" || ex.Kind == "manifest") throw;
                throw new UpdateException("network", "Não foi possível verificar atualizações agora.",
                    "GitHub API and static manifest failed: " + (apiFailure == null ? "unknown" : apiFailure.Message), ex);
            }
            catch (Exception ex)
            {
                throw new UpdateException("network", "Não foi possível verificar atualizações agora.",
                    "GitHub API and static manifest failed: " + (apiFailure == null ? "unknown" : apiFailure.Message), ex);
            }
        }

        private RemoteRelease FetchFromApi(CancellationToken token)
        {
            string finalUrl;
            byte[] response = DownloadSmall(UpdateProtocol.ReleasesApi, 2 * 1024 * 1024,
                "application/vnd.github+json", token, true, out finalUrl);
            Dictionary<string, object> root = UpdateJson.ParseObject(Encoding.UTF8.GetString(response));
            if (UpdateJson.GetBool(root, "draft", false)) throw new UpdateException("network", "A versão mais recente ainda é um rascunho.", "Draft release.");
            if (UpdateJson.GetBool(root, "prerelease", false)) throw new UpdateException("network", "A versão mais recente é um pré-lançamento.", "Prerelease.");

            string tag = (UpdateJson.GetString(root, "tag_name") ?? String.Empty).Trim();
            if (tag.Length == 0) throw new UpdateException("manifest", "A versão mais recente não possui uma tag válida.", "Missing tag_name.");
            string htmlUrl = (UpdateJson.GetString(root, "html_url") ?? String.Empty).Trim();
            ValidateReleasePage(htmlUrl);

            Dictionary<string, object> manifestAsset = null;
            Dictionary<string, object> signatureAsset = null;
            Dictionary<string, object> installerAsset = null;
            Dictionary<string, object>[] assets = UpdateJson.GetObjectArray(root, "assets");
            foreach (Dictionary<string, object> asset in assets)
            {
                string name = (UpdateJson.GetString(asset, "name") ?? String.Empty).Trim();
                if (String.Equals(name, UpdateProtocol.ManifestAssetName, StringComparison.OrdinalIgnoreCase)) manifestAsset = asset;
                else if (String.Equals(name, UpdateProtocol.SignatureAssetName, StringComparison.OrdinalIgnoreCase)) signatureAsset = asset;
            }
            if (manifestAsset == null) throw new UpdateException("manifest", "A versão publicada não contém o manifesto de atualização assinado.", "latest.json asset is missing.");
            if (signatureAsset == null) throw new UpdateException("security", "A versão publicada não contém a assinatura do manifesto.", "latest.json.sig asset is missing.");

            string manifestUrl = GetOfficialAssetUrl(manifestAsset);
            string signatureUrl = GetOfficialAssetUrl(signatureAsset);
            string ignored;
            byte[] manifestBytes = DownloadSmall(manifestUrl, 1024 * 1024, "application/json", token, false, out ignored);
            byte[] signatureBytes = DownloadSmall(signatureUrl, 16 * 1024, "text/plain", token, false, out ignored);
            string signatureText = Encoding.UTF8.GetString(signatureBytes);
            if (!UpdateManifest.VerifySignature(manifestBytes, signatureText))
                throw new UpdateException("security", "A assinatura do manifesto de atualização é inválida. A atualização foi cancelada.", "Manifest signature verification failed.");

            UpdateManifest manifest = UpdateManifest.Parse(Encoding.UTF8.GetString(manifestBytes));
            if (!String.Equals(manifest.Tag, tag, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O manifesto não pertence à versão publicada.", "Manifest tag mismatch: " + manifest.Tag + " / " + tag);

            foreach (Dictionary<string, object> asset in assets)
            {
                string name = (UpdateJson.GetString(asset, "name") ?? String.Empty).Trim();
                if (String.Equals(name, manifest.Asset, StringComparison.OrdinalIgnoreCase)) installerAsset = asset;
            }
            if (installerAsset == null) throw new UpdateException("manifest", "O instalador indicado no manifesto não está anexado à versão.", "Installer asset is missing.");
            long apiSize = UpdateJson.GetLong(installerAsset, "size", -1);
            if (apiSize != manifest.Size) throw new UpdateException("manifest", "O tamanho do instalador não confere com a versão publicada.", "Installer size mismatch: " + apiSize + " / " + manifest.Size);
            string installerUrl = GetOfficialAssetUrl(installerAsset);
            if (!String.Equals(installerUrl, manifest.Url, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O endereço do instalador não confere com a versão publicada.", "Installer URL mismatch.");

            CacheManifest(manifestBytes, signatureText);
            RemoteRelease release = new RemoteRelease();
            release.Manifest = manifest;
            release.ManifestBytes = manifestBytes;
            release.SignatureText = signatureText;
            release.ManifestUrl = manifestUrl;
            release.Tag = tag;
            UpdateLog.Write("GitHub API release accepted: tag=" + tag + "; version=" + manifest.Version + "; installer=" + manifest.Asset);
            return release;
        }

        private RemoteRelease FetchFromFallback(CancellationToken token)
        {
            string ignored;
            byte[] manifestBytes = DownloadSmall(UpdateProtocol.FallbackManifestUrl, 1024 * 1024, "application/json", token, false, out ignored);
            byte[] signatureBytes = DownloadSmall(UpdateProtocol.FallbackSignatureUrl, 16 * 1024, "text/plain", token, false, out ignored);
            string signatureText = Encoding.UTF8.GetString(signatureBytes);
            if (!UpdateManifest.VerifySignature(manifestBytes, signatureText))
                throw new UpdateException("security", "A assinatura do manifesto de atualização é inválida. A atualização foi cancelada.", "Static manifest signature verification failed.");
            UpdateManifest manifest = UpdateManifest.Parse(Encoding.UTF8.GetString(manifestBytes));
            CacheManifest(manifestBytes, signatureText);
            RemoteRelease release = new RemoteRelease();
            release.Manifest = manifest;
            release.ManifestBytes = manifestBytes;
            release.SignatureText = signatureText;
            release.ManifestUrl = UpdateProtocol.FallbackManifestUrl;
            release.Tag = manifest.Tag;
            UpdateLog.Write("Signed static manifest accepted: version=" + manifest.Version + "; installer=" + manifest.Asset);
            return release;
        }

        private static void ValidateReleasePage(string url)
        {
            Uri uri;
            if (!Uri.TryCreate(url, UriKind.Absolute, out uri) || uri.Scheme != Uri.UriSchemeHttps ||
                !String.Equals(uri.Host, "github.com", StringComparison.OrdinalIgnoreCase) ||
                !uri.AbsolutePath.StartsWith("/" + UpdateProtocol.Repository + "/releases/", StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O endereço da versão publicada não é oficial.", "Invalid release page: " + url);
        }

        private static string GetOfficialAssetUrl(Dictionary<string, object> asset)
        {
            string url = (UpdateJson.GetString(asset, "browser_download_url") ?? String.Empty).Trim();
            Uri uri;
            if (!Uri.TryCreate(url, UriKind.Absolute, out uri) || uri.Scheme != Uri.UriSchemeHttps ||
                !String.Equals(uri.Host, "github.com", StringComparison.OrdinalIgnoreCase) || uri.Query.Length != 0 ||
                !uri.AbsolutePath.StartsWith("/" + UpdateProtocol.Repository + "/releases/download/", StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "Um arquivo da versão não possui um endereço oficial.", "Invalid release asset URL: " + url);
            return uri.AbsoluteUri;
        }

        private static void CacheManifest(byte[] manifestBytes, string signatureText)
        {
            UpdateFiles.EnsureUpdateDirectories();
            string temporaryManifest = UpdateProtocol.CachedManifestPath + ".tmp";
            string temporarySignature = UpdateProtocol.CachedSignaturePath + ".tmp";
            File.WriteAllBytes(temporaryManifest, manifestBytes);
            File.WriteAllText(temporarySignature, signatureText.Trim(), new UTF8Encoding(false));
            ReplaceFile(temporaryManifest, UpdateProtocol.CachedManifestPath);
            ReplaceFile(temporarySignature, UpdateProtocol.CachedSignaturePath);
        }

        private static void ReplaceFile(string temporary, string destination)
        {
            if (File.Exists(destination))
            {
                try { File.Replace(temporary, destination, null); }
                catch
                {
                    File.Copy(temporary, destination, true);
                    File.Delete(temporary);
                }
            }
            else
            {
                File.Move(temporary, destination);
            }
        }

        private static byte[] DownloadSmall(string url, int maximumBytes, string accept, CancellationToken token, bool api, out string finalUrl)
        {
            Uri uri;
            if (!Uri.TryCreate(url, UriKind.Absolute, out uri) || uri.Scheme != Uri.UriSchemeHttps)
                throw new UpdateException("network", "O endereço de atualização não usa HTTPS.", "Non-HTTPS URL: " + url);
            Exception last = null;
            for (int attempt = 1; attempt <= 2; attempt++)
            {
                if (token.IsCancellationRequested) throw new OperationCanceledException(token);
                HttpWebRequest request = null;
                try
                {
                    request = (HttpWebRequest)WebRequest.Create(uri);
                    request.UserAgent = UpdateProtocol.UserAgent;
                    request.Accept = accept;
                    request.Timeout = UpdateProtocol.NetworkTimeoutMilliseconds;
                    request.ReadWriteTimeout = UpdateProtocol.NetworkTimeoutMilliseconds;
                    request.AllowAutoRedirect = true;
                    request.MaximumAutomaticRedirections = 10;
                    request.AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate;
                    request.KeepAlive = false;
                    if (api) request.Headers["X-GitHub-Api-Version"] = "2022-11-28";
                    using (token.Register(delegate { try { request.Abort(); } catch { } }))
                    using (WebResponse response = request.GetResponse())
                    {
                        finalUrl = response.ResponseUri == null ? url : response.ResponseUri.AbsoluteUri;
                        Uri finalUri;
                        if (!Uri.TryCreate(finalUrl, UriKind.Absolute, out finalUri) || finalUri.Scheme != Uri.UriSchemeHttps)
                            throw new UpdateException("network", "A conexão de atualização não permaneceu em HTTPS.", "Non-HTTPS final URL: " + finalUrl);
                        using (Stream stream = response.GetResponseStream())
                        {
                            if (stream == null) throw new UpdateException("network", "A resposta de atualização veio vazia.", "Null response stream.");
                            using (MemoryStream output = new MemoryStream())
                            {
                                byte[] buffer = new byte[32768];
                                int read;
                                while ((read = stream.Read(buffer, 0, buffer.Length)) > 0)
                                {
                                    if (token.IsCancellationRequested) throw new OperationCanceledException(token);
                                    if (output.Length + read > maximumBytes)
                                        throw new UpdateException("manifest", "A resposta de atualização é maior que o esperado.", "Response exceeds " + maximumBytes + " bytes.");
                                    output.Write(buffer, 0, read);
                                }
                                return output.ToArray();
                            }
                        }
                    }
                }
                catch (OperationCanceledException) { throw; }
                catch (WebException ex)
                {
                    if (token.IsCancellationRequested) throw new OperationCanceledException(token);
                    HttpWebResponse response = ex.Response as HttpWebResponse;
                    if (response != null)
                    {
                        string remaining = response.Headers["X-RateLimit-Remaining"];
                        if ((int)response.StatusCode == 403 && remaining == "0")
                        {
                            last = new UpdateException("network", "O limite de consultas do GitHub foi atingido. O Grape tentará novamente mais tarde.", "GitHub API rate limit exceeded.", ex);
                        }
                        try { response.Close(); } catch { }
                    }
                    if (last == null) last = ex;
                }
                catch (Exception ex)
                {
                    last = ex;
                }
                if (attempt < 2) Thread.Sleep(700);
            }
            finalUrl = url;
            UpdateException update = last as UpdateException;
            if (update != null) throw update;
            throw new UpdateException("network", "Não foi possível conectar ao serviço de atualizações.", "Download failed: " + (last == null ? "unknown" : last.Message), last);
        }
        private void DownloadInstaller(UpdateManifest manifest, CancellationToken token)
        {
            UpdateFiles.EnsureUpdateDirectories();
            string destination = UpdateProtocol.GetInstallerPath(manifest.Asset);
            string partial = destination + ".part";
            if (File.Exists(destination)) UpdateFiles.DeleteQuietly(destination);
            try
            {
                if (File.Exists(partial) && new FileInfo(partial).Length > manifest.Size)
                {
                    UpdateLog.Write("Removing oversized partial download.");
                    UpdateFiles.DeleteQuietly(partial);
                }
                long existing = File.Exists(partial) ? new FileInfo(partial).Length : 0;
                long required = Math.Max(0, manifest.Size - existing) + 256L * 1024 * 1024;
                string driveRoot = Path.GetPathRoot(UpdateProtocol.CacheDir);
                if (!String.IsNullOrEmpty(driveRoot))
                {
                    DriveInfo drive = new DriveInfo(driveRoot);
                    if (drive.AvailableFreeSpace < required)
                        throw new UpdateException("disk", "Não há espaço em disco suficiente para baixar a atualização.",
                            "Insufficient disk space: free=" + drive.AvailableFreeSpace + "; required=" + required);
                }

                Exception last = null;
                for (int attempt = 1; attempt <= 3; attempt++)
                {
                    if (token.IsCancellationRequested) throw new OperationCanceledException(token);
                    try
                    {
                        DownloadOnce(manifest, destination, partial, token);
                        last = null;
                        break;
                    }
                    catch (OperationCanceledException) { throw; }
                    catch (UpdateException ex)
                    {
                        if (ex.Kind == "security" || ex.Kind == "disk") throw;
                        last = ex;
                    }
                    catch (Exception ex)
                    {
                        last = ex;
                    }
                    UpdateLog.Exception("Download attempt " + attempt + " failed", last);
                    if (attempt < 3) Thread.Sleep(1000 * attempt);
                }

                if (last != null)
                {
                    UpdateException update = last as UpdateException;
                    if (update != null) throw update;
                    throw new UpdateException("network", "Não foi possível baixar a atualização. O download será retomado na próxima abertura.",
                        "Installer download failed: " + last.Message, last);
                }

                if (!File.Exists(partial)) throw new UpdateException("download", "O download da atualização não foi concluído.", "Partial installer is missing.");
                long length = new FileInfo(partial).Length;
                if (length != manifest.Size)
                {
                    throw new UpdateException("network", "O download da atualização ficou incompleto. O Grape tentará novamente.",
                        "Partial size mismatch: " + length + " / " + manifest.Size);
                }

                UpdateLog.Write("Download complete; validating SHA-256...");
                string actual = UpdateFiles.ComputeSha256(partial);
                if (!String.Equals(actual, manifest.Sha256, StringComparison.OrdinalIgnoreCase))
                {
                    UpdateFiles.DeleteQuietly(partial);
                    UpdateFiles.DeleteQuietly(destination);
                    throw new UpdateException("security", "A verificação de integridade falhou. A atualização foi cancelada.",
                        "Installer SHA-256 mismatch: expected=" + manifest.Sha256 + "; actual=" + actual);
                }

                UpdateFiles.DeleteQuietly(destination);
                File.Move(partial, destination);
                UpdateState state = _state;
                if (state != null)
                {
                    state.DownloadedBytes = manifest.Size;
                    state.Status = "downloaded";
                    state.Message = "Download concluído. Verificando...";
                    state.Save();
                }
                UpdateLog.Write("Installer validated: " + destination + " (" + manifest.Size + " bytes, SHA-256 " + actual + ")");
            }
            catch (OperationCanceledException) { throw; }
            catch (UpdateException) { throw; }
            catch (Exception ex)
            {
                throw new UpdateException("download", "Não foi possível salvar a atualização.", "Could not save installer: " + ex.Message, ex);
            }
        }

        private void DownloadOnce(UpdateManifest manifest, string destination, string partial, CancellationToken token)
        {
            long existing = File.Exists(partial) ? new FileInfo(partial).Length : 0;
            if (existing == manifest.Size)
            {
                string hash = UpdateFiles.ComputeSha256(partial);
                if (String.Equals(hash, manifest.Sha256, StringComparison.OrdinalIgnoreCase))
                {
                    UpdateFiles.DeleteQuietly(destination);
                    File.Move(partial, destination);
                    return;
                }
                UpdateFiles.DeleteQuietly(partial);
                existing = 0;
            }

            HttpWebRequest request = (HttpWebRequest)WebRequest.Create(new Uri(manifest.Url));
            request.UserAgent = UpdateProtocol.UserAgent;
            request.Accept = "application/octet-stream";
            request.Timeout = UpdateProtocol.NetworkTimeoutMilliseconds;
            request.ReadWriteTimeout = UpdateProtocol.NetworkTimeoutMilliseconds;
            request.AllowAutoRedirect = true;
            request.MaximumAutomaticRedirections = 10;
            request.AutomaticDecompression = DecompressionMethods.None;
            request.KeepAlive = false;
            if (existing > 0) request.AddRange(existing);
            UpdateLog.Write("Downloading installer: existing=" + existing + "; total=" + manifest.Size + "; url=" + manifest.Url);

            using (token.Register(delegate { try { request.Abort(); } catch { } }))
            using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
            {
                if (response.ResponseUri == null || response.ResponseUri.Scheme != Uri.UriSchemeHttps)
                    throw new UpdateException("network", "A conexão do download não permaneceu em HTTPS.", "Non-HTTPS installer response.");
                int status = (int)response.StatusCode;
                bool append = existing > 0 && status == 206;
                if (status != 200 && status != 206)
                    throw new UpdateException("network", "O servidor de atualizações recusou o download.", "HTTP " + status);
                if (status == 206 && existing == 0)
                {
                    existing = 0;
                    append = false;
                }
                if (append)
                {
                    string contentRange = response.Headers["Content-Range"];
                    if (String.IsNullOrWhiteSpace(contentRange) || !contentRange.StartsWith("bytes ", StringComparison.OrdinalIgnoreCase))
                        throw new UpdateException("network", "O servidor não confirmou a retomada do download.", "Missing Content-Range.");
                    string range = contentRange.Substring(6);
                    int dash = range.IndexOf('-');
                    long start;
                    if (dash <= 0 || !Int64.TryParse(range.Substring(0, dash), NumberStyles.Integer, CultureInfo.InvariantCulture, out start) || start != existing)
                    {
                        UpdateLog.Write("Content-Range did not match the partial file; restarting download.");
                        UpdateFiles.DeleteQuietly(partial);
                        existing = 0;
                        append = false;
                        throw new UpdateException("network", "A retomada do download falhou. O Grape tentará novamente.", "Unexpected Content-Range: " + contentRange);
                    }
                }

                long contentLength = response.ContentLength;
                if (contentLength > 0 && existing + contentLength > manifest.Size)
                    throw new UpdateException("network", "O servidor enviou mais dados que o esperado.", "Response larger than manifest size.");

                using (FileStream output = new FileStream(partial, append ? FileMode.Append : FileMode.Create, FileAccess.Write, FileShare.None, 131072, false))
                {
                    using (Stream input = response.GetResponseStream())
                    {
                        if (input == null) throw new UpdateException("network", "O servidor não enviou o instalador.", "Null installer stream.");
                        long downloaded = existing;
                        byte[] buffer = new byte[131072];
                        int read;
                        DateTime lastUi = DateTime.MinValue;
                        DateTime lastState = DateTime.MinValue;
                        while ((read = input.Read(buffer, 0, buffer.Length)) > 0)
                        {
                            if (token.IsCancellationRequested) throw new OperationCanceledException(token);
                            downloaded += read;
                            if (downloaded > manifest.Size)
                                throw new UpdateException("network", "O servidor enviou mais dados que o esperado.", "Downloaded more than manifest size.");
                            output.Write(buffer, 0, read);
                            DateTime now = DateTime.UtcNow;
                            if ((now - lastUi).TotalMilliseconds >= 250)
                            {
                                lastUi = now;
                                Publish(UpdatePhase.Downloading, "Baixando atualização...", manifest, downloaded, manifest.Size, null, false);
                            }
                            if ((now - lastState).TotalSeconds >= 2)
                            {
                                lastState = now;
                                UpdateState state = _state;
                                if (state != null)
                                {
                                    state.DownloadedBytes = downloaded;
                                    state.Save();
                                }
                            }
                        }
                        output.Flush();
                        downloaded = output.Length;
                        if (downloaded != manifest.Size)
                            throw new UpdateException("network", "O download da atualização ficou incompleto.", "Downloaded " + downloaded + " of " + manifest.Size + " bytes.");
                        Publish(UpdatePhase.Downloading, "Baixando atualização...", manifest, downloaded, manifest.Size, null, false);
                    }
                }
            }
        }

        private void CleanupCache(string keepAsset)
        {
            try
            {
                if (!Directory.Exists(UpdateProtocol.CacheDir)) return;
                foreach (string file in Directory.GetFiles(UpdateProtocol.CacheDir, UpdateProtocol.InstallerPrefix + "*.exe"))
                {
                    if (!String.IsNullOrEmpty(keepAsset) &&
                        String.Equals(Path.GetFileName(file), keepAsset, StringComparison.OrdinalIgnoreCase)) continue;
                    UpdateFiles.DeleteQuietly(file);
                }
                // O arquivo .part não é mais necessário depois que o instalador
                // final passou pelo SHA-256. Removê-lo também libera disco.
                foreach (string file in Directory.GetFiles(UpdateProtocol.CacheDir, UpdateProtocol.InstallerPrefix + "*.exe.part"))
                {
                    UpdateFiles.DeleteQuietly(file);
                }
            }
            catch (Exception ex) { UpdateLog.Exception("Could not clean update cache", ex); }
        }

        public void OpenReleaseNotes()
        {
            UpdateManifest manifest = Manifest;
            if (manifest == null || String.IsNullOrWhiteSpace(manifest.NotesUrl)) return;
            try { Process.Start(new ProcessStartInfo(manifest.NotesUrl) { UseShellExecute = true }); }
            catch (Exception ex) { UpdateLog.Exception("Could not open release notes", ex); }
        }

        public void LaunchUpdater()
        {
            UpdateManifest manifest = Manifest;
            if (manifest == null) throw new UpdateException("install", "A atualização não está pronta.", "No manifest.");
            string installer = UpdateProtocol.GetInstallerPath(manifest.Asset);
            if (!UpdateFiles.HasExpectedInstaller(installer, manifest.Size, manifest.Sha256))
                throw new UpdateException("install", "O instalador baixado não é mais válido. Baixe novamente.", "Cached installer failed validation.");
            if (!File.Exists(UpdateProtocol.CachedManifestPath) || !File.Exists(UpdateProtocol.CachedSignaturePath))
                throw new UpdateException("install", "O manifesto assinado não está disponível.", "Cached manifest/signature missing.");

            string source = Path.Combine(_root, UpdateProtocol.UpdaterFileName);
            if (!File.Exists(source))
                throw new UpdateException("install", "O atualizador do Grape não foi encontrado. Reinstale o aplicativo.", "Missing updater: " + source);

            UpdateLog.Write("Preparing detached updater from " + source);
            string runtime = Path.Combine(UpdateProtocol.UpdateBaseDir, "runtime");
            Directory.CreateDirectory(runtime);
            string copy = Path.Combine(runtime, "GrapeUpdater-" + Process.GetCurrentProcess().Id.ToString(CultureInfo.InvariantCulture) + "-" +
                DateTime.UtcNow.ToString("yyyyMMddHHmmss", CultureInfo.InvariantCulture) + ".exe");
            File.Copy(source, copy, true);
            string sourceHash = UpdateFiles.ComputeSha256(source);
            string copyHash = UpdateFiles.ComputeSha256(copy);
            if (!String.Equals(sourceHash, copyHash, StringComparison.OrdinalIgnoreCase))
            {
                UpdateFiles.DeleteQuietly(copy);
                throw new UpdateException("install", "Não foi possível preparar o atualizador.", "Updater copy hash mismatch.");
            }

            foreach (string old in Directory.GetFiles(runtime, "GrapeUpdater-*.exe"))
            {
                if (String.Equals(old, copy, StringComparison.OrdinalIgnoreCase)) continue;
                try { File.Delete(old); } catch { }
            }

            string arguments = "--installer " + QuoteArgument(installer) +
                " --manifest " + QuoteArgument(UpdateProtocol.CachedManifestPath) +
                " --signature " + QuoteArgument(UpdateProtocol.CachedSignaturePath) +
                " --root " + QuoteArgument(_root) +
                " --parent-pid " + Process.GetCurrentProcess().Id.ToString(CultureInfo.InvariantCulture);

            UpdateState state = _state;
            if (state == null) state = new UpdateState();
            state.CurrentVersion = _currentVersion;
            state.TargetVersion = manifest.Version;
            state.Status = "launching";
            state.Message = "Reiniciando para instalar...";
            state.InstallerPath = installer;
            state.InstallerSha256 = manifest.Sha256;
            state.InstallerSize = manifest.Size;
            state.ManifestPath = UpdateProtocol.CachedManifestPath;
            state.SignaturePath = UpdateProtocol.CachedSignaturePath;
            state.NotesUrl = manifest.NotesUrl;
            state.LastError = String.Empty;
            ReplaceState(state);

            try
            {
                int pid = UpdateProcessLauncher.StartDetached(copy, arguments);
                UpdateLog.Write("Detached updater started; pid=" + pid + "; copy=" + copy);
                Publish(UpdatePhase.Launching, "Reiniciando para instalar...", manifest, manifest.Size, manifest.Size, null, false);
            }
            catch (Exception ex)
            {
                state.Status = "failed";
                state.LastError = "Não foi possível iniciar o atualizador.";
                state.Message = state.LastError;
                state.Save();
                UpdateFiles.DeleteQuietly(copy);
                UpdateLog.Exception("Could not launch updater", ex);
                throw new UpdateException("install", "Não foi possível iniciar o atualizador. Tente novamente.", "Updater launch failed: " + ex.Message, ex);
            }
        }

        private static string QuoteArgument(string value)
        {
            if (value == null) return "\"\"";
            StringBuilder builder = new StringBuilder();
            builder.Append('"');
            int backslashes = 0;
            for (int i = 0; i < value.Length; i++)
            {
                char c = value[i];
                if (c == '\\') { backslashes++; continue; }
                if (c == '"')
                {
                    builder.Append('\\', backslashes * 2 + 1);
                    builder.Append('"');
                    backslashes = 0;
                    continue;
                }
                if (backslashes > 0) { builder.Append('\\', backslashes); backslashes = 0; }
                builder.Append(c);
            }
            if (backslashes > 0) builder.Append('\\', backslashes * 2);
            builder.Append('"');
            return builder.ToString();
        }

    }

    internal static class UpdateProcessLauncher
    {
        private const uint CREATE_BREAKAWAY_FROM_JOB = 0x01000000;
        private const int STARTF_USESHOWWINDOW = 0x00000001;
        private const short SW_SHOWNORMAL = 1;

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct STARTUPINFO
        {
            public int cb;
            public string lpReserved;
            public string lpDesktop;
            public string lpTitle;
            public int dwX;
            public int dwY;
            public int dwXSize;
            public int dwYSize;
            public int dwXCountChars;
            public int dwYCountChars;
            public int dwFillAttribute;
            public int dwFlags;
            public short wShowWindow;
            public short cbReserved2;
            public IntPtr lpReserved2;
            public IntPtr hStdInput;
            public IntPtr hStdOutput;
            public IntPtr hStdError;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct PROCESS_INFORMATION
        {
            public IntPtr hProcess;
            public IntPtr hThread;
            public int dwProcessId;
            public int dwThreadId;
        }

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern bool CreateProcess(string applicationName, StringBuilder commandLine, IntPtr processAttributes,
            IntPtr threadAttributes, bool inheritHandles, uint creationFlags, IntPtr environment, string currentDirectory,
            ref STARTUPINFO startupInfo, out PROCESS_INFORMATION processInformation);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool IsProcessInJob(IntPtr process, IntPtr job, [MarshalAs(UnmanagedType.Bool)] out bool result);

        [DllImport("kernel32.dll")]
        private static extern IntPtr GetCurrentProcess();

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool CloseHandle(IntPtr handle);

        public static int StartDetached(string executable, string arguments)
        {
            if (String.IsNullOrWhiteSpace(executable) || !File.Exists(executable))
                throw new FileNotFoundException("Updater executable was not found.", executable);
            bool inJob;
            try { IsProcessInJob(GetCurrentProcess(), IntPtr.Zero, out inJob); }
            catch { inJob = false; }
            uint flags = inJob ? CREATE_BREAKAWAY_FROM_JOB : 0;
            try
            {
                return CreateDetached(executable, arguments, flags, inJob);
            }
            catch (Win32Exception ex)
            {
                // Se o launcher estiver dentro de um job externo e o Windows negar
                // o breakaway, iniciar sem a flag colocaria o atualizador dentro
                // desse job: ele seria encerrado junto com o Grape. Nesse caso a
                // atualização falha de forma segura em vez de arriscar o updater.
                if (flags != 0 && ex.NativeErrorCode == 5)
                {
                    UpdateLog.Write("Breakaway from parent job was denied; refusing to start the updater inside the job.");
                    throw new UpdateException("install", "Não foi possível iniciar o atualizador fora do processo do Grape.",
                        "CREATE_BREAKAWAY_FROM_JOB denied.", ex);
                }
                throw;
            }
        }

        private static int CreateDetached(string executable, string arguments, uint flags, bool parentInJob)
        {
            StringBuilder commandLine = new StringBuilder(QuoteArgument(executable));
            if (!String.IsNullOrWhiteSpace(arguments))
            {
                commandLine.Append(' ');
                commandLine.Append(arguments);
            }
            STARTUPINFO startup = new STARTUPINFO();
            startup.cb = Marshal.SizeOf(typeof(STARTUPINFO));
            startup.dwFlags = STARTF_USESHOWWINDOW;
            startup.wShowWindow = SW_SHOWNORMAL;
            PROCESS_INFORMATION process;
            bool ok = CreateProcess(executable, commandLine, IntPtr.Zero, IntPtr.Zero, false, flags, IntPtr.Zero,
                Path.GetDirectoryName(executable), ref startup, out process);
            if (!ok)
            {
                int error = Marshal.GetLastWin32Error();
                throw new Win32Exception(error, "CreateProcess failed for the Grape updater.");
            }
            try
            {
                UpdateLog.Write("CreateProcess updater: pid=" + process.dwProcessId + "; parentInJob=" + parentInJob + "; flags=" + flags);
                return process.dwProcessId;
            }
            finally
            {
                if (process.hThread != IntPtr.Zero) CloseHandle(process.hThread);
                if (process.hProcess != IntPtr.Zero) CloseHandle(process.hProcess);
            }
        }

        private static string QuoteArgument(string value)
        {
            if (value == null) return "\"\"";
            StringBuilder builder = new StringBuilder();
            builder.Append('"');
            int backslashes = 0;
            for (int i = 0; i < value.Length; i++)
            {
                char c = value[i];
                if (c == '\\') { backslashes++; continue; }
                if (c == '"')
                {
                    builder.Append('\\', backslashes * 2 + 1);
                    builder.Append('"');
                    backslashes = 0;
                    continue;
                }
                if (backslashes > 0) { builder.Append('\\', backslashes); backslashes = 0; }
                builder.Append(c);
            }
            if (backslashes > 0) builder.Append('\\', backslashes * 2);
            builder.Append('"');
            return builder.ToString();
        }
    }
}
