using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;

namespace Grape.Update
{
    internal static class UpdateProtocol
    {
        public const int Schema = 1;
        public const string AppName = "Grape";
        public const string Repository = "kauap06/grape";
        public const string RepositoryUrl = "https://github.com/kauap06/grape";
        public const string ReleasesApi = "https://api.github.com/repos/kauap06/grape/releases/latest";
        public const string ReleasesPage = "https://github.com/kauap06/grape/releases";
        public const string FallbackManifestUrl = "https://github.com/kauap06/grape/releases/latest/download/latest.json";
        public const string FallbackSignatureUrl = "https://github.com/kauap06/grape/releases/latest/download/latest.json.sig";
        public const string ManifestAssetName = "latest.json";
        public const string SignatureAssetName = "latest.json.sig";
        public const string UpdaterFileName = "GrapeUpdater.exe";
        public const string InstallerPrefix = "GrapeSetup-";
        public const string UserAgent = "GrapeUpdater/1.0 (+https://github.com/kauap06/grape)";
        public const int NetworkTimeoutMilliseconds = 12000;
        public const long MaximumInstallerBytes = 2147483648L;
        public const long MinimumInstallerBytes = 1048576L;

        // A chave privada correspondente NUNCA fica no repositório. A chave
        // pública é imutável no aplicativo; releases futuras são assinadas
        // com %USERPROFILE%\.grape-update\private-key.xml (ou o segredo
        // UPDATE_SIGNING_KEY na automação).
        public const string PublicKeyXml =
            "<RSAKeyValue><Modulus>8H/MBHjSQtKHsazAhCWJrKymvSBvkMFR+Ar7EE92NvBKYKqtDTfBMDWLMA23HoUd7w/4TYLYNXlTpmz0l1cJsJYcAeoBmrsQx/8hhIK5hPL1LRu1wHInlVqdLVgtL/jeB4Q8hlxv/F7rpdHR41g62jtwWvy2VOvQzw93SmfkaUpnh3Azn3V40dUZwxw+stVl1tiz6BNMiG2J1jzw2pzBIDc/+xvfQFCSfpqn2BGBQAU3fv1s44g4Yv7omIXkpkauPKYCNUfbWxZsig2NVED+lTpuL6kvitiE+8MXnCtK3zqMYVpCO09BZoWdQXydEYNtc4VjudasR7t0f4aeq4qibm1w7jhOoLyDDMx90o9VWD5pp/4bJR3mxgHZl5W19t18/mPP4pqwHueefVOtPWFMb36DSnPPi//J5vxUo8CXnvQCJxsVnwgnSM/FUuXBaNzrMbXTvOup+R51KRlXWd2Nqxcxdg6HKdeOMNRsLwBnJRtpOcRO/3ZvI8RBL2VPpxcZ</Modulus><Exponent>AQAB</Exponent></RSAKeyValue>";

        public static readonly int[] ServicePorts = new int[] { 33070, 8181, 8182, 8443 };

        public static string UpdateBaseDir
        {
            get
            {
                // Usado apenas por testes de ciclo de atualização e por instalações
                // de diagnóstico. O valor padrão continua sendo o perfil do usuário.
                string custom = Environment.GetEnvironmentVariable("GRAPE_UPDATE_DIR");
                if (!String.IsNullOrWhiteSpace(custom) && Path.IsPathRooted(custom)) return Path.GetFullPath(custom);
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Grape", "updates");
            }
        }

        public static string UpdateLogsDir
        {
            get { return Path.Combine(UpdateBaseDir, "logs"); }
        }

        public static string CacheDir
        {
            get { return Path.Combine(UpdateBaseDir, "cache"); }
        }

        public static string StatePath
        {
            get { return Path.Combine(UpdateBaseDir, "update-state.json"); }
        }

        public static string CachedManifestPath
        {
            get { return Path.Combine(CacheDir, ManifestAssetName); }
        }

        public static string CachedSignaturePath
        {
            get { return Path.Combine(CacheDir, SignatureAssetName); }
        }

        public static string BackupRoot
        {
            get { return Path.Combine(UpdateBaseDir, "backup"); }
        }

        public static string GetInstallerPath(string assetName)
        {
            return Path.Combine(CacheDir, assetName);
        }

        public static string GetUpdateMutexName(string root)
        {
            return "GrapeUpdating_" + ShortHash(Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar).ToLowerInvariant());
        }

        public static string ShortHash(string text)
        {
            using (SHA1 sha = SHA1.Create())
            {
                byte[] bytes = sha.ComputeHash(Encoding.UTF8.GetBytes(text ?? String.Empty));
                StringBuilder builder = new StringBuilder();
                for (int i = 0; i < 8; i++) builder.Append(bytes[i].ToString("x2", CultureInfo.InvariantCulture));
                return builder.ToString();
            }
        }
    }

    internal static class UpdateVersions
    {
        public static bool TryNormalize(string value, out string normalized)
        {
            normalized = null;
            if (String.IsNullOrWhiteSpace(value)) return false;
            string text = value.Trim();
            if (text.StartsWith("v", StringComparison.OrdinalIgnoreCase)) text = text.Substring(1);
            string[] parts = text.Split('.');
            if (parts.Length < 3 || parts.Length > 4) return false;
            for (int i = 0; i < parts.Length; i++)
            {
                int number;
                if (!Int32.TryParse(parts[i], NumberStyles.None, CultureInfo.InvariantCulture, out number) || number < 0) return false;
                parts[i] = number.ToString(CultureInfo.InvariantCulture);
            }
            normalized = String.Join(".", parts);
            return true;
        }

        public static bool TryParse(string value, out Version version)
        {
            version = null;
            string normalized;
            if (!TryNormalize(value, out normalized)) return false;
            return Version.TryParse(normalized, out version);
        }

        public static int Compare(string left, string right)
        {
            Version a;
            Version b;
            if (!TryParse(left, out a)) return -1;
            if (!TryParse(right, out b)) return 1;
            return a.CompareTo(b);
        }

        public static bool IsNewer(string candidate, string current)
        {
            return Compare(candidate, current) > 0;
        }

        public static string Normalize(string value)
        {
            string normalized;
            return TryNormalize(value, out normalized) ? normalized : value;
        }
    }

    internal sealed class UpdateException : Exception
    {
        public readonly string UserMessage;
        public readonly string Kind;

        public UpdateException(string kind, string userMessage, string technical)
            : base(String.IsNullOrWhiteSpace(technical) ? userMessage : technical)
        {
            Kind = kind ?? "update";
            UserMessage = userMessage ?? "Não foi possível atualizar o Grape.";
        }

        public UpdateException(string kind, string userMessage, string technical, Exception inner)
            : base(String.IsNullOrWhiteSpace(technical) ? userMessage : technical, inner)
        {
            Kind = kind ?? "update";
            UserMessage = userMessage ?? "Não foi possível atualizar o Grape.";
        }
    }

    internal static class UpdateJson
    {
        private static JavaScriptSerializer CreateSerializer()
        {
            JavaScriptSerializer serializer = new JavaScriptSerializer();
            serializer.MaxJsonLength = 4 * 1024 * 1024;
            return serializer;
        }

        public static Dictionary<string, object> ParseObject(string json)
        {
            if (String.IsNullOrWhiteSpace(json)) throw new FormatException("JSON vazio.");
            object value = CreateSerializer().DeserializeObject(json);
            Dictionary<string, object> result = value as Dictionary<string, object>;
            if (result == null) throw new FormatException("JSON não é um objeto.");
            return result;
        }

        public static string Serialize(object value)
        {
            return CreateSerializer().Serialize(value);
        }

        public static object Get(Dictionary<string, object> obj, string key)
        {
            if (obj == null || String.IsNullOrEmpty(key)) return null;
            object value;
            return obj.TryGetValue(key, out value) ? value : null;
        }

        public static string GetString(Dictionary<string, object> obj, string key)
        {
            object value = Get(obj, key);
            if (value == null) return null;
            string text = value as string;
            return text == null ? Convert.ToString(value, CultureInfo.InvariantCulture) : text;
        }

        public static long GetLong(Dictionary<string, object> obj, string key, long fallback)
        {
            object value = Get(obj, key);
            if (value == null) return fallback;
            try { return Convert.ToInt64(value, CultureInfo.InvariantCulture); } catch { return fallback; }
        }

        public static int GetInt(Dictionary<string, object> obj, string key, int fallback)
        {
            long value = GetLong(obj, key, fallback);
            if (value < Int32.MinValue || value > Int32.MaxValue) return fallback;
            return (int)value;
        }

        public static bool GetBool(Dictionary<string, object> obj, string key, bool fallback)
        {
            object value = Get(obj, key);
            if (value == null) return fallback;
            if (value is bool) return (bool)value;
            bool parsed;
            return Boolean.TryParse(Convert.ToString(value, CultureInfo.InvariantCulture), out parsed) ? parsed : fallback;
        }

        public static Dictionary<string, object>[] GetObjectArray(Dictionary<string, object> obj, string key)
        {
            object value = Get(obj, key);
            object[] array = value as object[];
            if (array == null) return new Dictionary<string, object>[0];
            List<Dictionary<string, object>> result = new List<Dictionary<string, object>>();
            foreach (object item in array)
            {
                Dictionary<string, object> dictionary = item as Dictionary<string, object>;
                if (dictionary != null) result.Add(dictionary);
            }
            return result.ToArray();
        }
    }

    internal sealed class UpdateManifest
    {
        public int Schema;
        public string App;
        public string Version;
        public string Tag;
        public string Asset;
        public string Url;
        public string Sha256;
        public long Size;
        public string NotesUrl;
        public string PublishedAt;

        public static UpdateManifest Parse(string json)
        {
            Dictionary<string, object> root = UpdateJson.ParseObject(json);
            int schema = UpdateJson.GetInt(root, "schema", 0);
            if (schema != UpdateProtocol.Schema)
                throw new UpdateException("manifest", "O formato do manifesto de atualização não é compatível com esta versão do Grape.", "Unsupported manifest schema: " + schema);

            string app = UpdateJson.GetString(root, "app");
            if (!String.Equals(app, UpdateProtocol.AppName, StringComparison.Ordinal))
                throw new UpdateException("manifest", "O manifesto não pertence ao Grape.", "Unexpected app: " + app);

            string version;
            if (!UpdateVersions.TryNormalize(UpdateJson.GetString(root, "version"), out version))
                throw new UpdateException("manifest", "O manifesto contém uma versão inválida.", "Invalid version.");

            string tag = (UpdateJson.GetString(root, "tag") ?? "").Trim();
            if (tag.Length == 0) tag = "v" + version;

            string asset = (UpdateJson.GetString(root, "asset") ?? "").Trim();
            string expectedAsset = UpdateProtocol.InstallerPrefix + version + ".exe";
            if (!String.Equals(asset, expectedAsset, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O nome do instalador no manifesto é inválido.", "Unexpected asset: " + asset);

            string url = (UpdateJson.GetString(root, "url") ?? "").Trim();
            Uri uri;
            if (!Uri.TryCreate(url, UriKind.Absolute, out uri) || uri.Scheme != Uri.UriSchemeHttps ||
                !String.Equals(uri.Host, "github.com", StringComparison.OrdinalIgnoreCase) || uri.Query.Length != 0)
                throw new UpdateException("manifest", "O endereço do instalador no manifesto não é seguro.", "Invalid installer URL: " + url);
            string expectedPrefix = "/" + UpdateProtocol.Repository + "/releases/download/" + tag + "/";
            if (!uri.AbsolutePath.StartsWith(expectedPrefix, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O instalador não pertence à versão oficial do Grape.", "Unexpected installer path: " + uri.AbsolutePath);
            if (!String.Equals(Uri.UnescapeDataString(uri.Segments[uri.Segments.Length - 1]), asset, StringComparison.OrdinalIgnoreCase))
                throw new UpdateException("manifest", "O arquivo do instalador não confere com o manifesto.", "Installer file mismatch.");

            string sha = (UpdateJson.GetString(root, "sha256") ?? "").Trim().ToLowerInvariant();
            if (sha.Length != 64) throw new UpdateException("manifest", "O manifesto não contém um SHA-256 válido.", "Invalid SHA-256.");
            for (int i = 0; i < sha.Length; i++)
            {
                char c = sha[i];
                if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f')))
                    throw new UpdateException("manifest", "O manifesto não contém um SHA-256 válido.", "Invalid SHA-256.");
            }

            long size = UpdateJson.GetLong(root, "size", -1);
            if (size < UpdateProtocol.MinimumInstallerBytes || size > UpdateProtocol.MaximumInstallerBytes)
                throw new UpdateException("manifest", "O tamanho do instalador no manifesto é inválido.", "Invalid installer size: " + size);

            string notes = (UpdateJson.GetString(root, "notesUrl") ?? "").Trim();
            if (notes.Length > 0)
            {
                Uri notesUri;
                if (!Uri.TryCreate(notes, UriKind.Absolute, out notesUri) || notesUri.Scheme != Uri.UriSchemeHttps ||
                    !String.Equals(notesUri.Host, "github.com", StringComparison.OrdinalIgnoreCase) ||
                    !notesUri.AbsolutePath.StartsWith("/" + UpdateProtocol.Repository + "/releases/", StringComparison.OrdinalIgnoreCase))
                    throw new UpdateException("manifest", "O endereço das novidades no manifesto não é seguro.", "Invalid notes URL: " + notes);
            }

            UpdateManifest manifest = new UpdateManifest();
            manifest.Schema = schema;
            manifest.App = app;
            manifest.Version = version;
            manifest.Tag = tag;
            manifest.Asset = asset;
            manifest.Url = uri.AbsoluteUri;
            manifest.Sha256 = sha;
            manifest.Size = size;
            manifest.NotesUrl = notes;
            manifest.PublishedAt = UpdateJson.GetString(root, "publishedAt") ?? String.Empty;
            return manifest;
        }

        public static bool VerifySignature(byte[] manifestBytes, string signatureText)
        {
            if (manifestBytes == null || manifestBytes.Length == 0 || String.IsNullOrWhiteSpace(signatureText)) return false;
            byte[] signature;
            try { signature = Convert.FromBase64String(signatureText.Trim()); }
            catch { return false; }
            if (signature.Length == 0) return false;
            try
            {
                using (RSACryptoServiceProvider rsa = new RSACryptoServiceProvider())
                {
                    rsa.FromXmlString(UpdateProtocol.PublicKeyXml);
                    using (SHA256 sha = SHA256.Create())
                        return rsa.VerifyData(manifestBytes, sha, signature);
                }
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Could not verify manifest signature", ex);
                return false;
            }
        }
    }

    internal static class UpdateFiles
    {
        public static string ComputeSha256(string path)
        {
            using (FileStream stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read))
            using (SHA256 sha = SHA256.Create())
            {
                return ToHex(sha.ComputeHash(stream));
            }
        }

        public static string ToHex(byte[] bytes)
        {
            StringBuilder builder = new StringBuilder(bytes.Length * 2);
            for (int i = 0; i < bytes.Length; i++) builder.Append(bytes[i].ToString("x2", CultureInfo.InvariantCulture));
            return builder.ToString();
        }

        public static bool HasExpectedInstaller(string path, long expectedSize, string expectedSha256)
        {
            try
            {
                FileInfo info = new FileInfo(path);
                if (!info.Exists || info.Length != expectedSize) return false;
                return String.Equals(ComputeSha256(path), expectedSha256, StringComparison.OrdinalIgnoreCase);
            }
            catch { return false; }
        }

        public static void DeleteQuietly(string path)
        {
            try { if (!String.IsNullOrEmpty(path) && File.Exists(path)) File.Delete(path); } catch { }
        }

        public static void EnsureUpdateDirectories()
        {
            Directory.CreateDirectory(UpdateProtocol.UpdateBaseDir);
            Directory.CreateDirectory(UpdateProtocol.UpdateLogsDir);
            Directory.CreateDirectory(UpdateProtocol.CacheDir);
        }
    }

    internal static class UpdateLog
    {
        private static readonly object Sync = new object();
        private static string _path;

        public static void Initialize(string fileName)
        {
            lock (Sync)
            {
                try
                {
                    Directory.CreateDirectory(UpdateProtocol.UpdateLogsDir);
                    _path = Path.Combine(UpdateProtocol.UpdateLogsDir, String.IsNullOrWhiteSpace(fileName) ? "update.log" : fileName);
                }
                catch { _path = null; }
            }
        }

        public static void Write(string message)
        {
            lock (Sync)
            {
                if (String.IsNullOrEmpty(_path))
                {
                    try
                    {
                        Directory.CreateDirectory(UpdateProtocol.UpdateLogsDir);
                        _path = Path.Combine(UpdateProtocol.UpdateLogsDir, "update.log");
                    }
                    catch { return; }
                }
                try
                {
                    FileInfo info = new FileInfo(_path);
                    if (info.Exists && info.Length > 5 * 1024 * 1024)
                    {
                        string old = _path + ".old";
                        try { if (File.Exists(old)) File.Delete(old); } catch { }
                        try { File.Move(_path, old); } catch { }
                    }
                    string line = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff", CultureInfo.InvariantCulture) +
                        " [" + System.Diagnostics.Process.GetCurrentProcess().Id.ToString(CultureInfo.InvariantCulture) + "]  " +
                        (message ?? String.Empty) + Environment.NewLine;
                    File.AppendAllText(_path, line, new UTF8Encoding(false));
                }
                catch { }
            }
        }

        public static void Exception(string context, Exception ex)
        {
            if (ex == null) { Write(context); return; }
            Write(context + ": " + ex.GetType().Name + ": " + ex.Message);
            Write(ex.StackTrace ?? String.Empty);
            Exception inner = ex.InnerException;
            int depth = 0;
            while (inner != null && depth < 3)
            {
                Write("  inner: " + inner.GetType().Name + ": " + inner.Message);
                inner = inner.InnerException;
                depth++;
            }
        }
    }

    internal sealed class UpdateState
    {
        public string CurrentVersion = String.Empty;
        public string TargetVersion = String.Empty;
        public string Status = "idle";
        public string Message = String.Empty;
        public string InstallerPath = String.Empty;
        public string InstallerSha256 = String.Empty;
        public long InstallerSize;
        public long DownloadedBytes;
        public string ManifestUrl = String.Empty;
        public string ManifestPath = String.Empty;
        public string SignaturePath = String.Empty;
        public string NotesUrl = String.Empty;
        public string BackupPath = String.Empty;
        public string InstallerLog = String.Empty;
        public string LastError = String.Empty;
        public string UpdatedAtUtc = String.Empty;
        public bool NoticeShown;
        public int Attempt;

        public static UpdateState Load()
        {
            try
            {
                if (!File.Exists(UpdateProtocol.StatePath)) return null;
                string json = File.ReadAllText(UpdateProtocol.StatePath, Encoding.UTF8);
                Dictionary<string, object> root = UpdateJson.ParseObject(json);
                UpdateState state = new UpdateState();
                state.CurrentVersion = UpdateJson.GetString(root, "currentVersion") ?? String.Empty;
                state.TargetVersion = UpdateJson.GetString(root, "targetVersion") ?? String.Empty;
                state.Status = UpdateJson.GetString(root, "status") ?? "idle";
                state.Message = UpdateJson.GetString(root, "message") ?? String.Empty;
                state.InstallerPath = UpdateJson.GetString(root, "installerPath") ?? String.Empty;
                state.InstallerSha256 = UpdateJson.GetString(root, "installerSha256") ?? String.Empty;
                state.InstallerSize = UpdateJson.GetLong(root, "installerSize", 0);
                state.DownloadedBytes = UpdateJson.GetLong(root, "downloadedBytes", 0);
                state.ManifestUrl = UpdateJson.GetString(root, "manifestUrl") ?? String.Empty;
                state.ManifestPath = UpdateJson.GetString(root, "manifestPath") ?? String.Empty;
                state.SignaturePath = UpdateJson.GetString(root, "signaturePath") ?? String.Empty;
                state.NotesUrl = UpdateJson.GetString(root, "notesUrl") ?? String.Empty;
                state.BackupPath = UpdateJson.GetString(root, "backupPath") ?? String.Empty;
                state.InstallerLog = UpdateJson.GetString(root, "installerLog") ?? String.Empty;
                state.LastError = UpdateJson.GetString(root, "lastError") ?? String.Empty;
                state.UpdatedAtUtc = UpdateJson.GetString(root, "updatedAtUtc") ?? String.Empty;
                state.NoticeShown = UpdateJson.GetBool(root, "noticeShown", false);
                state.Attempt = UpdateJson.GetInt(root, "attempt", 0);
                return state;
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Could not read update state", ex);
                return null;
            }
        }

        public void Save()
        {
            try
            {
                UpdateFiles.EnsureUpdateDirectories();
                UpdatedAtUtc = DateTime.UtcNow.ToString("o", CultureInfo.InvariantCulture);
                Dictionary<string, object> root = new Dictionary<string, object>();
                root["currentVersion"] = CurrentVersion;
                root["targetVersion"] = TargetVersion;
                root["status"] = Status;
                root["message"] = Message;
                root["installerPath"] = InstallerPath;
                root["installerSha256"] = InstallerSha256;
                root["installerSize"] = InstallerSize;
                root["downloadedBytes"] = DownloadedBytes;
                root["manifestUrl"] = ManifestUrl;
                root["manifestPath"] = ManifestPath;
                root["signaturePath"] = SignaturePath;
                root["notesUrl"] = NotesUrl;
                root["backupPath"] = BackupPath;
                root["installerLog"] = InstallerLog;
                root["lastError"] = LastError;
                root["updatedAtUtc"] = UpdatedAtUtc;
                root["noticeShown"] = NoticeShown;
                root["attempt"] = Attempt;
                string json = UpdateJson.Serialize(root);
                string temporary = UpdateProtocol.StatePath + ".tmp";
                File.WriteAllText(temporary, json, new UTF8Encoding(false));
                if (File.Exists(UpdateProtocol.StatePath))
                {
                    try { File.Replace(temporary, UpdateProtocol.StatePath, null); }
                    catch
                    {
                        File.Copy(temporary, UpdateProtocol.StatePath, true);
                        File.Delete(temporary);
                    }
                }
                else
                {
                    File.Move(temporary, UpdateProtocol.StatePath);
                }
            }
            catch (Exception ex)
            {
                UpdateLog.Exception("Could not write update state", ex);
            }
        }
    }
}