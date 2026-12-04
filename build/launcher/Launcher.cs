using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Security;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;
using Grape.Update;

namespace Grape.Launcher
{
    internal static class AppInfo
    {
        public static string Version { get { return BuildInfo.Version; } }
        public const string Title = "Grape";
        public const string LocalUrl = "https://localhost:8443/";

        // O VERSION da instalação é a fonte de verdade quando existe. Isso evita
        // que um inicializador antigo ofereça novamente a versão que já está
        // instalada depois de uma atualização.
        public static string ResolveInstalledVersion(string root)
        {
            try
            {
                string path = Path.Combine(root, "VERSION");
                if (File.Exists(path))
                {
                    string value = File.ReadAllText(path, Encoding.UTF8).Trim();
                    string normalized;
                    if (UpdateVersions.TryNormalize(value, out normalized)) return normalized;
                }
            }
            catch { }
            return Version;
        }
    }

    internal sealed class LauncherOptions
    {
        public bool SmokeTest;
        public bool NoPrompt;

        public static LauncherOptions Parse(string[] args)
        {
            LauncherOptions options = new LauncherOptions();
            if (args == null) return options;
            foreach (string raw in args)
            {
                string arg = (raw ?? string.Empty).Trim().ToLowerInvariant();
                if (arg == "--smoke-test") options.SmokeTest = true;
                else if (arg == "--no-prompt") options.NoPrompt = true;
            }
            return options;
        }
    }

    internal static class Log
    {
        private static readonly object Sync = new object();
        private static string _path;

        public static void Initialize(string path)
        {
            lock (Sync)
            {
                _path = path;
                try
                {
                    string dir = Path.GetDirectoryName(path);
                    if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
                }
                catch { }
            }
        }

        public static void Write(string message)
        {
            lock (Sync)
            {
                try
                {
                    if (string.IsNullOrEmpty(_path)) return;
                    FileInfo info = new FileInfo(_path);
                    if (info.Exists && info.Length > 4 * 1024 * 1024)
                    {
                        string old = _path + ".old";
                        try { if (File.Exists(old)) File.Delete(old); } catch { }
                        try { File.Move(_path, old); } catch { }
                    }
                    string line = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff", CultureInfo.InvariantCulture)
                        + "  " + (message ?? string.Empty) + Environment.NewLine;
                    File.AppendAllText(_path, line, new UTF8Encoding(false));
                }
                catch { }
            }
        }

        public static void Exception(string context, Exception ex)
        {
            if (ex == null) { Write(context); return; }
            Write(context + ": " + ex.GetType().Name + ": " + ex.Message);
            Write(ex.StackTrace ?? string.Empty);
        }
    }

    internal sealed class LauncherState
    {
        public bool FirstRunCompleted;
        public bool CertificateInstalled;
        public string CertificateThumbprint;
        public string LastInstallResult;
    }

    internal static class StateStore
    {
        private const string KeyPath = @"Software\Grape\Launcher";

        public static LauncherState Load()
        {
            LauncherState state = new LauncherState();
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(KeyPath, false))
                {
                    if (key == null) return state;
                    state.FirstRunCompleted = ReadInt(key, "FirstRunCompleted") == 1;
                    state.CertificateInstalled = ReadInt(key, "CertificateInstalled") == 1;
                    state.CertificateThumbprint = Convert.ToString(key.GetValue("CertificateThumbprint", string.Empty));
                    state.LastInstallResult = Convert.ToString(key.GetValue("LastInstallResult", string.Empty));
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not read launcher state", ex);
            }
            return state;
        }

        public static void Save(LauncherState state)
        {
            if (state == null) return;
            try
            {
                using (RegistryKey key = Registry.CurrentUser.CreateSubKey(KeyPath))
                {
                    if (key == null) return;
                    key.SetValue("FirstRunCompleted", state.FirstRunCompleted ? 1 : 0, RegistryValueKind.DWord);
                    key.SetValue("CertificateInstalled", state.CertificateInstalled ? 1 : 0, RegistryValueKind.DWord);
                    if (!string.IsNullOrEmpty(state.CertificateThumbprint))
                        key.SetValue("CertificateThumbprint", state.CertificateThumbprint, RegistryValueKind.String);
                    if (!string.IsNullOrEmpty(state.LastInstallResult))
                        key.SetValue("LastInstallResult", state.LastInstallResult, RegistryValueKind.String);
                    key.SetValue("LastLaunchUtc", DateTime.UtcNow.ToString("o", CultureInfo.InvariantCulture), RegistryValueKind.String);
                    key.SetValue("Version", AppInfo.Version, RegistryValueKind.String);
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not write launcher state", ex);
            }
        }

        private static int ReadInt(RegistryKey key, string name)
        {
            object value = key.GetValue(name);
            if (value == null) return 0;
            int parsed;
            return int.TryParse(Convert.ToString(value, CultureInfo.InvariantCulture), out parsed) ? parsed : 0;
        }
    }

    internal sealed class CertificateInfo
    {
        public string Thumbprint;
        public string Subject;
        public DateTime NotBefore;
        public DateTime NotAfter;
    }

    internal static class CertTool
    {
        public static CertificateInfo Load(string path)
        {
            try
            {
                byte[] der = ReadDer(path);
                if (der == null) return null;
                using (X509Certificate2 cert = new X509Certificate2(der))
                {
                    CertificateInfo info = new CertificateInfo();
                    info.Thumbprint = Normalize(cert.Thumbprint);
                    info.Subject = cert.Subject;
                    info.NotBefore = cert.NotBefore;
                    info.NotAfter = cert.NotAfter;
                    return info;
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not read certificate " + path, ex);
                return null;
            }
        }

        public static string GetThumbprint(string path)
        {
            CertificateInfo info = Load(path);
            return info == null ? null : info.Thumbprint;
        }

        public static bool IsTrusted(string thumbprint)
        {
            if (string.IsNullOrEmpty(thumbprint)) return false;
            thumbprint = Normalize(thumbprint);
            if (InStore(thumbprint, StoreLocation.CurrentUser)) return true;
            if (InStore(thumbprint, StoreLocation.LocalMachine)) return true;
            return false;
        }

        public static bool InstallerMatchesCa(string installerPath, string caPath)
        {
            try
            {
                if (!File.Exists(installerPath) || !File.Exists(caPath)) return false;
                string caThumb = GetThumbprint(caPath);
                if (string.IsNullOrEmpty(caThumb)) return false;
                string text = File.ReadAllText(installerPath);
                string marker = "set \"GRAPE_CA_B64=";
                int start = text.IndexOf(marker, StringComparison.OrdinalIgnoreCase);
                if (start < 0) return false;
                start += marker.Length;
                int end = text.IndexOf((char)34, start);
                if (end < 0) return false;
                string b64 = text.Substring(start, end - start).Trim();
                if (b64.Length == 0 || b64.IndexOf("@CERT_BASE64@", StringComparison.Ordinal) >= 0) return false;
                byte[] der = Convert.FromBase64String(Regex.Replace(b64, "\\s+", string.Empty));
                using (X509Certificate2 cert = new X509Certificate2(der))
                {
                    return string.Equals(Normalize(cert.Thumbprint), caThumb, StringComparison.OrdinalIgnoreCase);
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not inspect installer " + installerPath, ex);
                return false;
            }
        }

        public static string Normalize(string thumbprint)
        {
            if (thumbprint == null) return string.Empty;
            return thumbprint.Replace(" ", string.Empty).Trim().ToUpperInvariant();
        }

        private static bool InStore(string thumbprint, StoreLocation location)
        {
            X509Store store = null;
            try
            {
                store = new X509Store(StoreName.Root, location);
                store.Open(OpenFlags.ReadOnly | OpenFlags.OpenExistingOnly);
                foreach (X509Certificate2 cert in store.Certificates)
                {
                    if (string.Equals(Normalize(cert.Thumbprint), thumbprint, StringComparison.OrdinalIgnoreCase)) return true;
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not read " + location + " Root store", ex);
            }
            finally
            {
                if (store != null)
                {
                    try { store.Close(); } catch { }
                }
            }
            return false;
        }

        public static bool HasValidChain(X509Certificate2 leaf, string caPath, out string error)
        {
            error = null;
            X509Certificate2 root = null;
            X509Certificate2 intermediate = null;
            X509Certificate2 issuing = null;
            try
            {
                byte[] rootDer = ReadDer(caPath);
                if (rootDer == null) { error = "A CA local não pôde ser lida para validar o certificado HTTPS."; return false; }
                root = new X509Certificate2(rootDer);
                if (root.NotBefore > DateTime.Now) { error = "A autoridade certificadora local ainda não é válida."; return false; }
                if (root.NotAfter <= DateTime.Now) { error = "A autoridade certificadora local está expirada."; return false; }

                string intermediatePath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                    "Caddy", "pki", "authorities", "local", "intermediate.crt");
                try
                {
                    if (File.Exists(intermediatePath))
                    {
                        byte[] intermediateDer = ReadDer(intermediatePath);
                        if (intermediateDer != null) intermediate = new X509Certificate2(intermediateDer);
                    }
                }
                catch { intermediate = null; }

                // O certificado do host e assinado pela CA de emissao do Grape,
                // nao pela intermediaria do Caddy. Sem ela no ExtraStore a
                // cadeia fica parcial e o launcher recusaria o proprio HTTPS.
                try
                {
                    string issuingPath = Path.Combine(Path.GetDirectoryName(caPath), "grape-issuing.crt");
                    if (File.Exists(issuingPath))
                    {
                        byte[] issuingDer = ReadDer(issuingPath);
                        if (issuingDer != null) issuing = new X509Certificate2(issuingDer);
                    }
                }
                catch { issuing = null; }

                bool anchored = false;
                using (X509Chain chain = new X509Chain())
                {
                    chain.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
                    chain.ChainPolicy.VerificationFlags = X509VerificationFlags.AllowUnknownCertificateAuthority;
                    chain.ChainPolicy.ExtraStore.Add(root);
                    if (intermediate != null) chain.ChainPolicy.ExtraStore.Add(intermediate);
                    if (issuing != null) chain.ChainPolicy.ExtraStore.Add(issuing);
                    chain.Build(leaf);
                    foreach (X509ChainElement element in chain.ChainElements)
                    {
                        if (String.Equals(Normalize(element.Certificate.Thumbprint), Normalize(root.Thumbprint), StringComparison.OrdinalIgnoreCase))
                        {
                            anchored = true;
                            break;
                        }
                    }
                    foreach (X509ChainStatus status in chain.ChainStatus)
                    {
                        if (status.Status == X509ChainStatusFlags.NoError) continue;
                        if (status.Status == X509ChainStatusFlags.UntrustedRoot) continue;
                        if (status.Status == X509ChainStatusFlags.PartialChain && anchored) continue;
                        error = "O certificado HTTPS local não é válido para a CA do Grape (" + status.Status + ").";
                        return false;
                    }
                }
                if (!anchored)
                {
                    error = "O certificado HTTPS não foi emitido pela autoridade local do Grape.";
                    return false;
                }
                return true;
            }
            catch (Exception ex)
            {
                error = "Não foi possível validar o certificado HTTPS local: " + ex.Message;
                return false;
            }
            finally
            {
                if (issuing != null) issuing.Dispose();
                if (intermediate != null) intermediate.Dispose();
                if (root != null) root.Dispose();
            }
        }

        public static byte[] ReadDer(string path)
        {
            string text = File.ReadAllText(path);
            const string begin = "-----BEGIN CERTIFICATE-----";
            const string end = "-----END CERTIFICATE-----";
            int start = text.IndexOf(begin, StringComparison.Ordinal);
            int finish = text.IndexOf(end, StringComparison.Ordinal);
            if (start >= 0 && finish > start)
            {
                string b64 = text.Substring(start + begin.Length, finish - (start + begin.Length));
                b64 = Regex.Replace(b64, "\\s+", string.Empty);
                return Convert.FromBase64String(b64);
            }
            byte[] raw = File.ReadAllBytes(path);
            if (raw.Length > 2 && raw[0] == 0x30) return raw;
            return null;
        }

        /// <summary>
        /// Baixa o certificado publico da CA do host em /ca.crt. A conexao
        /// e aceita somente para essa leitura; o certificado baixado e validado
        /// contra a cadeia TLS apresentada antes de ser oferecido ao usuario.
        /// </summary>
        public static X509Certificate2 DownloadRoot(string host, int port, out string error)
        {
            error = null;
            X509Certificate2 leaf = null;
            List<X509Certificate2> presented = new List<X509Certificate2>();
            try
            {
                string url = "https://" + host + ":" + port.ToString(CultureInfo.InvariantCulture) + "/ca.crt";
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
                request.Method = "GET";
                request.Timeout = 8000;
                request.ReadWriteTimeout = 8000;
                request.AllowAutoRedirect = false;
                request.KeepAlive = false;
                request.Proxy = null;
                request.UserAgent = "Grape/1.0";
                request.ServerCertificateValidationCallback = delegate(object sender, X509Certificate certificate, X509Chain chain, SslPolicyErrors errors)
                {
                    try
                    {
                        if (certificate != null) leaf = new X509Certificate2(certificate);
                        if (chain != null)
                        {
                            foreach (X509ChainElement element in chain.ChainElements)
                            {
                                try { presented.Add(new X509Certificate2(element.Certificate.RawData)); }
                                catch { }
                            }
                        }
                    }
                    catch { }
                    // A leitura do certificado publico precisa acontecer antes de
                    // existir confianca. A identidade e validada logo abaixo.
                    return true;
                };

                byte[] body;
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                using (Stream input = response.GetResponseStream())
                using (MemoryStream buffer = new MemoryStream())
                {
                    if (response.StatusCode != HttpStatusCode.OK)
                    {
                        error = "O host respondeu " + response.StatusCode + " ao pedir o certificado.";
                        return null;
                    }
                    const int maxCertificateBytes = 64 * 1024;
                    byte[] chunk = new byte[8192];
                    int read;
                    while (input != null && (read = input.Read(chunk, 0, chunk.Length)) > 0)
                    {
                        if (buffer.Length + read > maxCertificateBytes)
                        {
                            error = "O arquivo de certificado do host e grande demais.";
                            return null;
                        }
                        buffer.Write(chunk, 0, read);
                    }
                    body = buffer.ToArray();
                }

                if (body == null || body.Length == 0)
                {
                    error = "O host nao devolveu um certificado.";
                    return null;
                }

                List<X509Certificate2> downloaded = ParseCertificates(body);
                X509Certificate2 root = null;
                foreach (X509Certificate2 candidate in downloaded)
                {
                    if (root == null && IsCertificateAuthority(candidate) &&
                        string.Equals(candidate.Subject, candidate.Issuer, StringComparison.OrdinalIgnoreCase))
                    {
                        root = candidate;
                    }
                    else
                    {
                        candidate.Dispose();
                    }
                }
                if (root == null)
                {
                    error = "O arquivo recebido nao e uma autoridade certificadora valida.";
                    return null;
                }
                if (leaf == null)
                {
                    root.Dispose();
                    error = "O servidor nao apresentou o certificado da conexao.";
                    return null;
                }
                if (!ChainsTo(leaf, root, presented))
                {
                    root.Dispose();
                    error = "O certificado recebido nao corresponde ao certificado usado pelo host.";
                    return null;
                }
                return root;
            }
            catch (Exception ex)
            {
                error = ex.Message;
                return null;
            }
            finally
            {
                if (leaf != null) leaf.Dispose();
                foreach (X509Certificate2 certificate in presented)
                {
                    try { certificate.Dispose(); } catch { }
                }
            }
        }

        /// <summary>
        /// Instala somente a CA publica do host no repositorio do usuario
        /// atual, sem administrador e sem UAC. A tela que chama este metodo ja
        /// mostrou o host e confirmou a operacao.
        /// </summary>
        public static bool InstallRoot(X509Certificate2 root, out string output)
        {
            output = string.Empty;
            if (root == null) return false;
            if (IsTrusted(root.Thumbprint))
            {
                output = "O certificado do host ja estava confiavel nesta conta do Windows.";
                return true;
            }

            string temp = Path.Combine(Path.GetTempPath(), "grape-remote-ca-" + Guid.NewGuid().ToString("N") + ".crt");
            try
            {
                File.WriteAllBytes(temp, root.RawData);
                string certutil = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "certutil.exe");
                if (!File.Exists(certutil))
                {
                    output = "O componente de certificados do Windows (certutil.exe) nao foi encontrado.";
                    return false;
                }
                RunResult run = HiddenRunner.Run(certutil, "-user -addstore Root \"" + temp + "\"", Path.GetTempPath(),
                    TimeSpan.FromSeconds(30), null, "certutil-remote-ca", true);
                output = run.Output;
                for (int attempt = 0; attempt < 6; attempt++)
                {
                    if (IsTrusted(root.Thumbprint)) return true;
                    if (attempt < 5) Thread.Sleep(400);
                }
                if (String.IsNullOrEmpty(output)) output = "O Windows nao confirmou a confianca no certificado do host.";
                return false;
            }
            catch (Exception ex)
            {
                output = ex.Message;
                return false;
            }
            finally
            {
                try { if (File.Exists(temp)) File.Delete(temp); } catch { }
            }
        }

        public static bool IsCertificateAuthority(X509Certificate2 certificate)
        {
            if (certificate == null) return false;
            try
            {
                if (certificate.NotBefore > DateTime.Now || certificate.NotAfter <= DateTime.Now) return false;
                X509BasicConstraintsExtension constraints = null;
                foreach (X509Extension extension in certificate.Extensions)
                {
                    constraints = extension as X509BasicConstraintsExtension;
                    if (constraints != null) break;
                }
                return constraints != null && constraints.CertificateAuthority;
            }
            catch { return false; }
        }

        private static bool ChainsTo(X509Certificate2 leaf, X509Certificate2 root, List<X509Certificate2> presented)
        {
            X509Chain chain = null;
            try
            {
                chain = new X509Chain();
                chain.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
                chain.ChainPolicy.VerificationFlags = X509VerificationFlags.AllowUnknownCertificateAuthority;
                chain.ChainPolicy.ExtraStore.Add(root);
                foreach (X509Certificate2 certificate in presented)
                {
                    if (certificate == null) continue;
                    if (string.Equals(Normalize(certificate.Thumbprint), Normalize(leaf.Thumbprint), StringComparison.OrdinalIgnoreCase)) continue;
                    if (string.Equals(Normalize(certificate.Thumbprint), Normalize(root.Thumbprint), StringComparison.OrdinalIgnoreCase)) continue;
                    chain.ChainPolicy.ExtraStore.Add(certificate);
                }

                chain.Build(leaf);
                bool anchored = false;
                foreach (X509ChainElement element in chain.ChainElements)
                {
                    if (string.Equals(Normalize(element.Certificate.Thumbprint), Normalize(root.Thumbprint), StringComparison.OrdinalIgnoreCase))
                    {
                        anchored = true;
                        break;
                    }
                }
                if (!anchored) return false;

                foreach (X509ChainElement element in chain.ChainElements)
                {
                    foreach (X509ChainStatus status in element.ChainElementStatus)
                    {
                        if (status.Status == X509ChainStatusFlags.NoError) continue;
                        if (status.Status == X509ChainStatusFlags.UntrustedRoot) continue;
                        return false;
                    }
                }
                return true;
            }
            catch { return false; }
            finally
            {
                if (chain != null) chain.Dispose();
            }
        }

        private static List<X509Certificate2> ParseCertificates(byte[] raw)
        {
            List<X509Certificate2> result = new List<X509Certificate2>();
            if (raw == null || raw.Length == 0) return result;
            string text = Encoding.ASCII.GetString(raw);
            MatchCollection matches = Regex.Matches(text,
                "-----BEGIN CERTIFICATE-----(.*?)-----END CERTIFICATE-----",
                RegexOptions.Singleline);
            if (matches.Count > 0)
            {
                foreach (Match match in matches)
                {
                    try
                    {
                        string base64 = Regex.Replace(match.Groups[1].Value, "\\s+", string.Empty);
                        result.Add(new X509Certificate2(Convert.FromBase64String(base64)));
                    }
                    catch { }
                }
                return result;
            }
            try
            {
                if (raw.Length > 2 && raw[0] == 0x30) result.Add(new X509Certificate2(raw));
            }
            catch { }
            return result;
        }
    }

    /// <summary>
    /// Gera o certificado TLS exclusivo deste host, assinado pela autoridade
    /// de emissão do Grape. A chave privada da raiz não fica no aplicativo;
    /// só a chave da CA de emissão (protegida por senha no PFX) e o certificado
    /// público da raiz viajam com o instalador. Assim qualquer host do Grape
    /// recebe um certificado próprio, mas todos os convidados confiam na mesma
    /// raiz instalada uma única vez.
    /// </summary>
    internal static class HostCertificate
    {
        private const string PfxPassword = "GrapeHostIssuing2026";

        public static bool Ensure(LauncherContext context, out string error)
        {
            error = null;
            try
            {
                if (!File.Exists(context.TrustRootPath))
                {
                    error = "A raiz do Grape não foi encontrada em " + context.TrustRootPath + ".";
                    return false;
                }
                if (!File.Exists(context.IssuingPfxPath))
                {
                    error = "A CA de emissão do Grape não foi encontrada em " + context.IssuingPfxPath + ".";
                    return false;
                }

                List<string> dnsNames = new List<string>();
                List<IPAddress> addresses = new List<IPAddress>();
                AddDns(dnsNames, "localhost");
                AddDns(dnsNames, Environment.MachineName);
                try { AddDns(dnsNames, Dns.GetHostName()); } catch { }
                AddAddress(addresses, IPAddress.Loopback);
                AddAddress(addresses, IPAddress.IPv6Loopback);
                if (!String.IsNullOrEmpty(context.RadminIp))
                {
                    IPAddress radmin;
                    if (IPAddress.TryParse(context.RadminIp, out radmin)) AddAddress(addresses, radmin);
                }
                try
                {
                    foreach (NetworkInterface nic in NetworkInterface.GetAllNetworkInterfaces())
                    {
                        if (nic.OperationalStatus != OperationalStatus.Up) continue;
                        foreach (UnicastIPAddressInformation info in nic.GetIPProperties().UnicastAddresses)
                        {
                            if (info.Address == null) continue;
                            if (info.Address.AddressFamily != AddressFamily.InterNetwork &&
                                info.Address.AddressFamily != AddressFamily.InterNetworkV6) continue;
                            AddAddress(addresses, info.Address);
                        }
                    }
                }
                catch (Exception ex) { Log.Exception("Could not enumerate local addresses for TLS", ex); }

                X509Certificate2 issuer = null;
                try
                {
                    issuer = new X509Certificate2(File.ReadAllBytes(context.IssuingPfxPath), PfxPassword,
                        X509KeyStorageFlags.Exportable);
                    if (!issuer.HasPrivateKey)
                    {
                        error = "A CA de emissão do Grape não tem chave privada utilizável.";
                        return false;
                    }

                    using (RSACryptoServiceProvider rsa = new RSACryptoServiceProvider(2048))
                    {
                        // O CSP do .NET Framework pode manter 1024 bits se apenas
                        // KeySize for atribuído depois; o construtor garante 2048.
                        rsa.PersistKeyInCsp = false;
                        CertificateRequest request = new CertificateRequest(
                            "CN=Grape Host", rsa, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);
                        request.CertificateExtensions.Add(new X509BasicConstraintsExtension(false, false, 0, true));
                        request.CertificateExtensions.Add(new X509KeyUsageExtension(
                            X509KeyUsageFlags.DigitalSignature | X509KeyUsageFlags.KeyEncipherment, true));
                        OidCollection usages = new OidCollection();
                        usages.Add(new Oid("1.3.6.1.5.5.7.3.1")); // serverAuth
                        request.CertificateExtensions.Add(new X509EnhancedKeyUsageExtension(usages, false));

                        SubjectAlternativeNameBuilder san = new SubjectAlternativeNameBuilder();
                        foreach (string name in dnsNames) san.AddDnsName(name);
                        foreach (IPAddress address in addresses) san.AddIpAddress(address);
                        request.CertificateExtensions.Add(san.Build());

                        byte[] serial = new byte[16];
                        using (RNGCryptoServiceProvider rng = new RNGCryptoServiceProvider()) rng.GetBytes(serial);
                        serial[0] = (byte)(serial[0] & 0x7F);
                        bool nonZero = false;
                        foreach (byte b in serial) if (b != 0) { nonZero = true; break; }
                        if (!nonZero) serial[serial.Length - 1] = 1;

                        DateTimeOffset notBefore = DateTimeOffset.Now.AddMinutes(-5);
                        DateTimeOffset notAfter = DateTimeOffset.Now.AddDays(397);
                        using (X509Certificate2 leaf = request.Create(issuer, notBefore, notAfter, serial))
                        {
                            string leafPem = ToPem(leaf.Export(X509ContentType.Cert), "CERTIFICATE");
                            string issuerPem = ToPem(issuer.Export(X509ContentType.Cert), "CERTIFICATE");
                            string keyPem = ToPem(EncodeRsaPrivateKey(rsa.ExportParameters(true)), "RSA PRIVATE KEY");

                            Directory.CreateDirectory(Path.GetDirectoryName(context.TlsCertPath));
                            WriteAtomic(context.TlsCertPath, leafPem + issuerPem);
                            WriteAtomic(context.TlsKeyPath, keyPem);
                        }
                    }
                    Log.Write("Host TLS certificate generated: " + context.TlsCertPath + " / " + context.TlsKeyPath +
                        " / SANs=" + dnsNames.Count + " DNS + " + addresses.Count + " IP");
                    return true;
                }
                finally
                {
                    if (issuer != null) issuer.Dispose();
                }
            }
            catch (Exception ex)
            {
                error = ex.Message;
                Log.Exception("Could not generate host TLS certificate", ex);
                return false;
            }
        }

        private static void AddDns(List<string> list, string value)
        {
            if (String.IsNullOrEmpty(value)) return;
            if (!list.Contains(value)) list.Add(value);
        }

        private static void AddAddress(List<IPAddress> list, IPAddress value)
        {
            if (value == null) return;
            foreach (IPAddress existing in list)
            {
                if (existing.Equals(value)) return;
            }
            list.Add(value);
        }

        private static void WriteAtomic(string path, string text)
        {
            string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            File.WriteAllText(temp, text, new UTF8Encoding(false));
            if (File.Exists(path)) File.Delete(path);
            File.Move(temp, path);
        }

        private static string ToPem(byte[] der, string label)
        {
            string base64 = Convert.ToBase64String(der, Base64FormattingOptions.InsertLineBreaks);
            return "-----BEGIN " + label + "-----\r\n" + base64 + "\r\n-----END " + label + "-----\r\n";
        }

        // PKCS#1 RSAPrivateKey, que o Caddy/Go aceita em PEM.
        private static byte[] EncodeRsaPrivateKey(RSAParameters parameters)
        {
            List<byte[]> parts = new List<byte[]>();
            parts.Add(DerInteger(new byte[] { 0 }));
            parts.Add(DerInteger(parameters.Modulus));
            parts.Add(DerInteger(parameters.Exponent));
            parts.Add(DerInteger(parameters.D));
            parts.Add(DerInteger(parameters.P));
            parts.Add(DerInteger(parameters.Q));
            parts.Add(DerInteger(parameters.DP));
            parts.Add(DerInteger(parameters.DQ));
            parts.Add(DerInteger(parameters.InverseQ));
            return DerSequence(parts.ToArray());
        }

        private static byte[] DerInteger(byte[] value)
        {
            int start = 0;
            while (start < value.Length - 1 && value[start] == 0) start++;
            int length = value.Length - start;
            bool addZero = length > 0 && (value[start] & 0x80) != 0;
            byte[] body = new byte[length + (addZero ? 1 : 0)];
            int offset = addZero ? 1 : 0;
            Array.Copy(value, start, body, offset, length);
            return DerTlv(0x02, body);
        }

        private static byte[] DerSequence(byte[][] items)
        {
            int total = 0;
            foreach (byte[] item in items) total += item.Length;
            byte[] body = new byte[total];
            int offset = 0;
            foreach (byte[] item in items)
            {
                Array.Copy(item, 0, body, offset, item.Length);
                offset += item.Length;
            }
            return DerTlv(0x30, body);
        }

        private static byte[] DerTlv(byte tag, byte[] body)
        {
            byte[] length = DerLength(body.Length);
            byte[] result = new byte[1 + length.Length + body.Length];
            result[0] = tag;
            Array.Copy(length, 0, result, 1, length.Length);
            Array.Copy(body, 0, result, 1 + length.Length, body.Length);
            return result;
        }

        private static byte[] DerLength(int length)
        {
            if (length < 0x80) return new byte[] { (byte)length };
            int bytes = 0;
            int copy = length;
            while (copy > 0) { bytes++; copy >>= 8; }
            byte[] result = new byte[bytes + 1];
            result[0] = (byte)(0x80 | bytes);
            for (int i = bytes; i >= 1; i--)
            {
                result[i] = (byte)(length & 0xFF);
                length >>= 8;
            }
            return result;
        }
    }

    internal sealed class RunResult
    {
        public int ExitCode;
        public bool TimedOut;
        public string Output;
    }

    internal static class HiddenRunner
    {
        public static RunResult Run(string scriptPath, string arguments, string workingDir, TimeSpan timeout,
            IDictionary<string, string> environment, string tag, bool closeStandardInput)
        {
            RunResult result = new RunResult();
            result.ExitCode = -1;
            result.Output = string.Empty;
            bool isBatch = scriptPath.EndsWith(".bat", StringComparison.OrdinalIgnoreCase)
                || scriptPath.EndsWith(".cmd", StringComparison.OrdinalIgnoreCase);

            string fileName;
            string commandArguments;
            if (isBatch)
            {
                string relative = MakeRelative(workingDir, scriptPath);
                fileName = Path.Combine(Environment.SystemDirectory, "cmd.exe");
                commandArguments = "/d /s /c \"\"" + relative + "\"";
                if (!string.IsNullOrEmpty(arguments)) commandArguments += " " + arguments;
                commandArguments += "\"";
            }
            else
            {
                fileName = scriptPath;
                commandArguments = arguments ?? string.Empty;
            }

            StringBuilder output = new StringBuilder();
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo(fileName, commandArguments);
                psi.WorkingDirectory = workingDir;
                psi.UseShellExecute = false;
                psi.CreateNoWindow = true;
                psi.WindowStyle = ProcessWindowStyle.Hidden;
                psi.RedirectStandardOutput = true;
                psi.RedirectStandardError = true;
                psi.RedirectStandardInput = closeStandardInput;
                if (environment != null)
                {
                    foreach (KeyValuePair<string, string> pair in environment)
                        psi.EnvironmentVariables[pair.Key] = pair.Value;
                }

                using (Process process = new Process())
                {
                    process.StartInfo = psi;
                    process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                    {
                        if (e.Data == null) return;
                        lock (output) output.AppendLine(e.Data);
                        Log.Write("[" + tag + "] " + e.Data);
                    };
                    process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e)
                    {
                        if (e.Data == null) return;
                        lock (output) output.AppendLine(e.Data);
                        Log.Write("[" + tag + ":err] " + e.Data);
                    };

                    process.Start();
                    if (closeStandardInput)
                    {
                        try { process.StandardInput.Close(); } catch { }
                    }
                    process.BeginOutputReadLine();
                    process.BeginErrorReadLine();

                    int milliseconds = (int)Math.Min(int.MaxValue, Math.Max(1000, timeout.TotalMilliseconds));
                    bool exited = process.WaitForExit(milliseconds);
                    if (!exited)
                    {
                        result.TimedOut = true;
                        Log.Write("[" + tag + "] timed out after " + milliseconds + " ms; terminating process tree.");
                        KillTree(process.Id);
                        try { process.WaitForExit(3000); } catch { }
                    }
                    else
                    {
                        try { process.WaitForExit(1500); } catch { }
                        result.ExitCode = process.ExitCode;
                    }
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Hidden process failed: " + scriptPath, ex);
            }

            lock (output) result.Output = output.ToString();
            return result;
        }

        public static void KillTree(int pid)
        {
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo("taskkill.exe", "/PID " + pid + " /T /F");
                psi.UseShellExecute = false;
                psi.CreateNoWindow = true;
                psi.WindowStyle = ProcessWindowStyle.Hidden;
                using (Process killer = Process.Start(psi))
                {
                    if (killer != null) killer.WaitForExit(5000);
                }
            }
            catch { }
            try
            {
                Process process = Process.GetProcessById(pid);
                if (process != null) process.Kill();
            }
            catch { }
        }

        private static string MakeRelative(string workingDir, string path)
        {
            string prefix = workingDir.TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            if (path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                return path.Substring(prefix.Length);
            return path;
        }
    }

    internal sealed class JobObject : IDisposable
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct IO_COUNTERS
        {
            public ulong ReadOperationCount;
            public ulong WriteOperationCount;
            public ulong OtherOperationCount;
            public ulong ReadTransferCount;
            public ulong WriteTransferCount;
            public ulong OtherTransferCount;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct JOBOBJECT_BASIC_LIMIT_INFORMATION
        {
            public long PerProcessUserTimeLimit;
            public long PerJobUserTimeLimit;
            public uint LimitFlags;
            public UIntPtr MinimumWorkingSetSize;
            public UIntPtr MaximumWorkingSetSize;
            public uint ActiveProcessLimit;
            public UIntPtr Affinity;
            public uint PriorityClass;
            public uint SchedulingClass;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION
        {
            public JOBOBJECT_BASIC_LIMIT_INFORMATION BasicLimitInformation;
            public IO_COUNTERS IoInfo;
            public UIntPtr ProcessMemoryLimit;
            public UIntPtr JobMemoryLimit;
            public UIntPtr PeakProcessMemoryUsed;
            public UIntPtr PeakJobMemoryUsed;
        }

        private const int JobObjectExtendedLimitInformation = 9;
        private const uint JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000;

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr CreateJobObject(IntPtr attributes, string name);

        [DllImport("kernel32.dll")]
        private static extern bool SetInformationJobObject(IntPtr job, int infoClass, IntPtr info, uint length);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool CloseHandle(IntPtr handle);

        private IntPtr _handle;

        public JobObject()
        {
            _handle = CreateJobObject(IntPtr.Zero, null);
            if (_handle == IntPtr.Zero)
            {
                Log.Write("CreateJobObject failed: " + Marshal.GetLastWin32Error());
                return;
            }
            IntPtr infoPointer = IntPtr.Zero;
            try
            {
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION info = new JOBOBJECT_EXTENDED_LIMIT_INFORMATION();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                int size = Marshal.SizeOf(typeof(JOBOBJECT_EXTENDED_LIMIT_INFORMATION));
                infoPointer = Marshal.AllocHGlobal(size);
                Marshal.StructureToPtr(info, infoPointer, false);
                if (!SetInformationJobObject(_handle, JobObjectExtendedLimitInformation, infoPointer, (uint)size))
                    Log.Write("SetInformationJobObject failed: " + Marshal.GetLastWin32Error());
            }
            catch (Exception ex)
            {
                Log.Exception("Could not configure job object", ex);
            }
            finally
            {
                if (infoPointer != IntPtr.Zero) Marshal.FreeHGlobal(infoPointer);
            }
        }

        public void Assign(Process process)
        {
            if (_handle == IntPtr.Zero || process == null) return;
            try
            {
                if (!AssignProcessToJobObject(_handle, process.Handle))
                    Log.Write("AssignProcessToJobObject failed: " + Marshal.GetLastWin32Error());
            }
            catch (Exception ex)
            {
                Log.Exception("Could not assign process to job", ex);
            }
        }

        public void Dispose()
        {
            if (_handle != IntPtr.Zero)
            {
                CloseHandle(_handle);
                _handle = IntPtr.Zero;
            }
        }
    }

    internal sealed class CaInstallResult
    {
        public bool Success;
        public bool TimedOut;
        public int ExitCode;
        public string Installer;
        public string Output;

        public string Describe()
        {
            string where = String.IsNullOrEmpty(Installer) ? "Windows (usuário atual)" : Installer;
            string reason = TimedOut ? "tempo esgotado" : ("código de saída " + ExitCode);
            string text = "Método: " + where + Environment.NewLine + "Resultado: " + reason;
            if (!Success && !String.IsNullOrEmpty(Output)) text += Environment.NewLine + Output.Trim();
            return text;
        }
    }

    internal sealed class LauncherContext : IDisposable
    {
        private readonly object _sync = new object();
        private JobObject _job;
        private Process _host;
        private bool _stopRequested;
        private bool _stopCompleted;
        private bool _disposed;
        private StartupFailure _lastFailure;

        public readonly LauncherOptions Options;
        public readonly string Root;
        public readonly string LogsDir;
        public readonly string StartHostPath;
        public readonly string StopHostPath;
        public readonly string MakeGuestInstallerPath;
        public readonly string DistInstallerPath;
        public readonly string DeployInstallerPath;
        public readonly string CaddyRootPath;
        public readonly string TrustRootPath;
        public readonly string IssuingPfxPath;
        public readonly string TlsCertPath;
        public readonly string TlsKeyPath;

        public bool HttpsReady;
        public bool SharedTlsEnabled;
        public StartupStatus LastStatus;
        public bool CertificateKnown;
        public bool CertificateInstalled;
        public string CertificateThumbprint;
        public string CertificateSubject;
        public DateTime CertificateNotAfter;
        public bool FirstRun;
        public string LastError;
        public string RadminIp;
        public DateTime LaunchUtc;

        public LauncherContext(string root, LauncherOptions options)
        {
            Root = root;
            Options = options;
            LogsDir = Path.Combine(root, "logs");
            StartHostPath = Path.Combine(root, "bin", "start-host.bat");
            StopHostPath = Path.Combine(root, "bin", "stop-host.bat");
            MakeGuestInstallerPath = Path.Combine(root, "deploy", "ca", "make-guest-installer.bat");
            DistInstallerPath = Path.Combine(root, "deploy", "ca", "dist", "install-ca.bat");
            DeployInstallerPath = Path.Combine(root, "deploy", "ca", "install-ca.bat");
            TrustRootPath = Path.Combine(root, "deploy", "ca", "trust", "grape-root.crt");
            IssuingPfxPath = Path.Combine(root, "deploy", "ca", "trust", "grape-issuing.pfx");
            TlsCertPath = Path.Combine(root, "data", "tls", "host.crt");
            TlsKeyPath = Path.Combine(root, "data", "tls", "host.key");
            string appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
            CaddyRootPath = Path.Combine(appData, "Caddy", "pki", "authorities", "local", "root.crt");
        }

        public void Initialize()
        {
            Directory.CreateDirectory(LogsDir);
            Log.Initialize(Path.Combine(LogsDir, "launcher.log"));
            RadminIp = FindRadminIp();
            Log.Write("Grape launcher " + AppInfo.Version + " starting");
            Log.Write("Root: " + Root);
            Log.Write("OS: " + Environment.OSVersion + " / " + (Environment.Is64BitProcess ? "x64" : "x86"));
            Log.Write("Radmin IPv4: " + (RadminIp ?? "(not detected)"));
            if (Options.SmokeTest) Log.Write("Smoke-test mode: no prompt, no browser, no state changes.");
        }

        public string Validate()
        {
            string[] required = new string[]
            {
                StartHostPath,
                StopHostPath,
                Path.Combine(Root, "portable", "php", "php.exe"),
                Path.Combine(Root, "portable", "caddy", "caddy.exe"),
                Path.Combine(Root, "portable", "mariadb", "bin", "mysqld.exe"),
                Path.Combine(Root, "portable", "mariadb", "bin", "mariadb-install-db.exe"),
                Path.Combine(Root, "portable", "mariadb", "bin", "mariadb-admin.exe"),
                Path.Combine(Root, "vendor", "autoload.php"),
                Path.Combine(Root, "database", "bootstrap.php"),
                Path.Combine(Root, "database", "migrate.php"),
                Path.Combine(Root, "database", "healthcheck.php"),
                Path.Combine(Root, "deploy", "Caddyfile"),
                Path.Combine(Root, "deploy", "ca", "make-guest-installer.bat"),
                Path.Combine(Root, "deploy", "ca", "guest-installer-template.bat"),
                Path.Combine(Root, "public", "index.php"),
                Path.Combine(Root, "runtime", "webview2", "msedgewebview2.exe")
            };
            foreach (string path in required)
            {
                if (!File.Exists(path)) return "Arquivo obrigatório não encontrado: " + path;
            }
            if (!Directory.Exists(Path.Combine(Root, "public"))) return "Pasta obrigatória não encontrada: public";
            if (!Directory.Exists(Path.Combine(Root, "runtime", "webview2"))) return "Runtime do WebView2 não encontrado em runtime\\webview2.";
            return null;
        }

        public bool StartServices()
        {
            StartupFailure failure = StartServices(null, CancellationToken.None);
            LastError = failure == null ? null : failure.ToUserText(LogsDir);
            return failure == null;
        }

        /// <summary>
        /// Inicia os serviços e só retorna depois de verificar banco, PHP, WebSocket,
        /// HTTPS e os arquivos de certificado. Cada etapa tem timeout independente.
        /// </summary>
        public StartupFailure StartServices(Action<StartupUpdate> progress, CancellationToken token)
        {
            lock (_sync)
            {
                if (_disposed) return Failure(StartupStage.Failed, "Grape", "O inicializador já foi encerrado.", -1, null);
                ResetStopState();
            }

            _lastFailure = null;
            LastError = null;
            LastStatus = null;
            Report(progress, StartupStage.PreparingDependencies, "Conferindo os arquivos instalados", "Grape");

            string validation = Validate();
            if (!String.IsNullOrEmpty(validation))
            {
                StartupFailure failure = Failure(StartupStage.PreparingDependencies, "Instalação", validation, -1, null);
                LastError = failure.ToUserText(LogsDir);
                Log.Write("Validation failed: " + validation);
                return failure;
            }

            if (OwnedServiceRunning())
            {
                Log.Write("Owned Grape services were still running; stopping them before a clean start.");
                StopServices();
                ResetStopState();
            }
            PrepareCertificateCache();

            string tlsError;
            SharedTlsEnabled = HostCertificate.Ensure(this, out tlsError);
            if (!SharedTlsEnabled)
            {
                // Instalações antigas ou arquivos ausentes continuam abrindo com
                // o TLS interno do Caddy; nesse modo o instalador volta ao
                // comportamento antigo em vez de quebrar a hospedagem.
                Log.Write("Shared Grape TLS unavailable; falling back to Caddy internal TLS. " + tlsError);
            }

            LaunchUtc = DateTime.UtcNow;
            string statusPath = Path.Combine(LogsDir, "startup-status.txt");
            try { if (File.Exists(statusPath)) File.Delete(statusPath); } catch { }
            Directory.CreateDirectory(LogsDir);

            try
            {
                _job = new JobObject();
                _job.Assign(StartHostProcess());
            }
            catch (Exception ex)
            {
                Log.Exception("Could not start the host batch", ex);
                StartupFailure failure = Failure(StartupStage.StartingServices, "Serviços", "Não foi possível iniciar o inicializador de serviços: " + ex.Message, -1, null);
                LastError = failure.ToUserText(LogsDir);
                StopServices();
                return failure;
            }

            Log.Write("Waiting for startup status at " + statusPath);
            StartupStage current = StartupStage.PreparingDependencies;
            DateTime stageChanged = DateTime.UtcNow;
            bool hasStatus = false;
            bool readySignal = false;
            Stopwatch watch = Stopwatch.StartNew();
            StartupStatus lastStatus = null;

            while (true)
            {
                if (token.IsCancellationRequested)
                {
                    StopServices();
                    return Failure(current, "Grape", "A inicialização foi cancelada.", -1, lastStatus);
                }

                StartupStatus status = StartupStatusReader.Read(statusPath);
                lastStatus = status;
                LastStatus = status;

                if (String.Equals(status.Status, "FAILED", StringComparison.OrdinalIgnoreCase))
                {
                    StartupStage failedStage = StartupText.Parse(status.Stage);
                    if (failedStage == StartupStage.NotInitialized) failedStage = current;
                    StartupFailure failure = Failure(failedStage,
                        String.IsNullOrEmpty(status.Component) ? "Serviços" : status.Component,
                        String.IsNullOrEmpty(status.Detail) ? "O inicializador informou falha nesta etapa. Consulte o log indicado abaixo." : status.Detail,
                        status.Code, status);
                    LastError = failure.ToUserText(LogsDir);
                    Log.Write("Startup failed at " + status.Stage + ": " + status.Detail);
                    StopServices();
                    return failure;
                }

                if (String.Equals(status.Status, "READY", StringComparison.OrdinalIgnoreCase))
                {
                    readySignal = true;
                    break;
                }

                StartupStage parsed = StartupText.Parse(status.Stage);
                if (parsed != StartupStage.NotInitialized)
                {
                    hasStatus = true;
                    if (parsed != current)
                    {
                        current = parsed;
                        stageChanged = DateTime.UtcNow;
                        Report(progress, current, String.IsNullOrEmpty(status.Detail) ? StartupText.StageLabel(current) : status.Detail,
                            String.IsNullOrEmpty(status.Component) ? "Grape" : status.Component);
                    }
                }

                if (_host != null && _host.HasExited)
                {
                    int exitCode = -1;
                    try { exitCode = _host.ExitCode; } catch { }
                    StartupStage failedStage = String.IsNullOrEmpty(status.Stage) ? current : StartupText.Parse(status.Stage);
                    if (failedStage == StartupStage.NotInitialized) failedStage = current;
                    string detail = String.IsNullOrEmpty(status.Detail)
                        ? "O inicializador de serviços terminou antes de concluir a inicialização."
                        : status.Detail;
                    StartupFailure failure = Failure(failedStage, String.IsNullOrEmpty(status.Component) ? "Serviços" : status.Component,
                        detail + " Código de saída: " + exitCode + ".", exitCode, status);
                    LastError = failure.ToUserText(LogsDir);
                    Log.Write("start-host exited before READY. code=" + exitCode + "; status=" + status.Stage + " " + status.Status);
                    StopServices();
                    return failure;
                }

                if (!hasStatus && watch.Elapsed > TimeSpan.FromSeconds(20))
                {
                    StartupFailure failure = Failure(StartupStage.StartingServices, "Serviços",
                        "O inicializador não registrou nenhuma etapa em 20 segundos. Consulte logs\\start-host.log e logs\\launcher.log.", -1, status);
                    LastError = failure.ToUserText(LogsDir);
                    StopServices();
                    return failure;
                }

                int timeoutSeconds = StageTimeout(current);
                if (watch.Elapsed > TimeSpan.Zero && (DateTime.UtcNow - stageChanged).TotalSeconds > timeoutSeconds)
                {
                    StartupFailure failure = Failure(current, String.IsNullOrEmpty(status.Component) ? "Serviços" : status.Component,
                        "A etapa excedeu o tempo limite de " + timeoutSeconds + " segundos. O Grape encerrou os processos desta instalação; veja os logs para o último detalhe.",
                        -1, status);
                    LastError = failure.ToUserText(LogsDir);
                    Log.Write("Startup stage timeout: " + current + " after " + timeoutSeconds + "s");
                    StopServices();
                    return failure;
                }

                Thread.Sleep(250);
            }

            if (!readySignal)
            {
                StartupFailure failure = Failure(current, "Serviços", "O inicializador não sinalizou que os serviços estão prontos.", -1, lastStatus);
                LastError = failure.ToUserText(LogsDir);
                StopServices();
                return failure;
            }

            StartupFailure verifyFailure = VerifyServices(progress, token);
            if (verifyFailure != null)
            {
                LastError = verifyFailure.ToUserText(LogsDir);
                StopServices();
                return verifyFailure;
            }

            HttpsReady = true;
            DetectCertificate();
            FirstRun = !StateStore.Load().FirstRunCompleted;
            if (!CertificateKnown)
            {
                StartupFailure failure = Failure(StartupStage.PreparingCertificates, "Certificado",
                    "O HTTPS respondeu, mas a autoridade certificadora local não pôde ser lida.", -1, lastStatus);
                LastError = failure.ToUserText(LogsDir);
                StopServices();
                return failure;
            }

            Log.Write("Services ready and verified. Certificate=" + (CertificateThumbprint ?? "(unknown)") + "; trusted=" + CertificateInstalled + "; firstRun=" + FirstRun);
            Report(progress, StartupStage.VerifyingServices, "Serviços locais verificados", "Grape");
            return null;
        }

        private bool OwnedServiceRunning()
        {
            if (_host != null)
            {
                try { if (!_host.HasExited) return true; } catch { }
            }
            string prefix = Root.TrimEnd('\\') + "\\";
            string[] names = new string[] { "php", "caddy", "mysqld" };
            foreach (string name in names)
            {
                Process[] processes = null;
                try { processes = Process.GetProcessesByName(name); }
                catch { }
                if (processes == null) continue;
                foreach (Process process in processes)
                {
                    try
                    {
                        string path = process.MainModule == null ? null : process.MainModule.FileName;
                        if (!String.IsNullOrEmpty(path) && path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) return true;
                    }
                    catch { }
                    finally { try { process.Dispose(); } catch { } }
                }
            }
            return false;
        }

        private void PrepareCertificateCache()
        {
            try
            {
                string cacheDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                    "Caddy", "certificates", "local");
                if (!Directory.Exists(cacheDir)) return;

                string caPath = ResolveCaPath();
                bool remove = caPath == null;
                string reason = caPath == null ? "a CA local ainda não existe" : null;
                if (!remove)
                {
                    foreach (string file in Directory.GetFiles(cacheDir, "*.crt", SearchOption.AllDirectories))
                    {
                        try
                        {
                            byte[] der = CertTool.ReadDer(file);
                            if (der == null) { remove = true; reason = "certificado local ilegível"; break; }
                            using (X509Certificate2 leaf = new X509Certificate2(der))
                            {
                                string error;
                                if (leaf.SubjectName.Name == leaf.IssuerName.Name)
                                {
                                    remove = true;
                                    reason = "o cache contém um certificado autoassinado no lugar do certificado do servidor";
                                    break;
                                }
                                bool isCa = false;
                                foreach (X509Extension extension in leaf.Extensions)
                                {
                                    X509BasicConstraintsExtension basic = extension as X509BasicConstraintsExtension;
                                    if (basic != null && basic.CertificateAuthority) { isCa = true; break; }
                                }
                                if (isCa)
                                {
                                    remove = true;
                                    reason = "o cache contém uma autoridade certificadora no lugar do certificado do servidor";
                                    break;
                                }
                                if (!CertTool.HasValidChain(leaf, caPath, out error))
                                {
                                    remove = true;
                                    reason = error;
                                    break;
                                }
                            }
                        }
                        catch (Exception ex)
                        {
                            remove = true;
                            reason = "falha ao ler " + file + ": " + ex.Message;
                            break;
                        }
                    }
                }

                if (remove)
                {
                    Log.Write("Removing stale Caddy local certificate cache: " + reason);
                    try { Directory.Delete(cacheDir, true); }
                    catch (Exception ex) { Log.Exception("Could not remove stale Caddy certificate cache", ex); }
                }
            }
            catch (Exception ex)
            {
                Log.Exception("Could not prepare Caddy certificate cache", ex);
            }
        }

        private void ResetStopState()
        {
            lock (_sync)
            {
                while (_stopRequested && !_stopCompleted) System.Threading.Monitor.Wait(_sync);
                _stopRequested = false;
                _stopCompleted = false;
            }
            HttpsReady = false;
        }

        private void Report(Action<StartupUpdate> progress, StartupStage stage, string detail, string component)
        {
            Log.Write("Startup stage: " + stage + " / " + detail);
            if (progress == null) return;
            try { progress(new StartupUpdate(stage, detail, component)); }
            catch (Exception ex) { Log.Exception("Startup progress callback failed", ex); }
        }

        private StartupFailure Failure(StartupStage stage, string component, string detail, int exitCode, StartupStatus status)
        {
            StartupFailure failure = new StartupFailure();
            failure.Stage = stage;
            failure.Component = component;
            failure.Detail = detail;
            failure.ExitCode = exitCode;
            failure.StatusDetail = status == null ? null : status.Detail;
            _lastFailure = failure;
            Log.Write("Startup failure: stage=" + stage + "; component=" + component + "; detail=" + detail);
            return failure;
        }

        private static int StageTimeout(StartupStage stage)
        {
            switch (stage)
            {
                case StartupStage.PreparingDependencies: return HealthProbe.ReadTimeoutSeconds("GRAPE_TIMEOUT_PREPARE_SECONDS", 90);
                case StartupStage.InitializingDatabase: return HealthProbe.ReadTimeoutSeconds("GRAPE_TIMEOUT_DATABASE_SECONDS", 300);
                case StartupStage.StartingServices: return HealthProbe.ReadTimeoutSeconds("GRAPE_TIMEOUT_SERVICES_SECONDS", 120);
                case StartupStage.PreparingCertificates: return HealthProbe.ReadTimeoutSeconds("GRAPE_TIMEOUT_CERTIFICATES_SECONDS", 150);
                case StartupStage.VerifyingServices: return HealthProbe.ReadTimeoutSeconds("GRAPE_TIMEOUT_VERIFY_SECONDS", 60);
                default: return 60;
            }
        }

        private StartupFailure VerifyServices(Action<StartupUpdate> progress, CancellationToken token)
        {
            if (token.IsCancellationRequested) return Failure(StartupStage.VerifyingServices, "Grape", "A verificação foi cancelada.", -1, null);

            Report(progress, StartupStage.PreparingCertificates, "Preparando o certificado para convidados", "Certificado");
            string certError;
            if (!EnsureGuestInstaller(out certError))
            {
                return Failure(StartupStage.PreparingCertificates, "Certificado", certError, -1, LastStatus);
            }

            string caError;
            if (!ValidateHttpsCertificate(out caError))
            {
                return Failure(StartupStage.PreparingCertificates, "Certificado", caError, -1, LastStatus);
            }

            Report(progress, StartupStage.VerifyingServices, "Verificando banco, servidor web, WebSocket e HTTPS", "Grape");
            if (!HealthProbe.Tcp("127.0.0.1", 33070, 3000))
                return Failure(StartupStage.VerifyingServices, "MariaDB", "A porta local do banco de dados não está aceitando conexões.", -1, LastStatus);

            Report(progress, StartupStage.VerifyingServices, "Verificando a leitura do banco de dados", "MariaDB");
            string php = Path.Combine(Root, "portable", "php", "php.exe");
            string health = Path.Combine(Root, "database", "healthcheck.php");
            RunResult dbHealth = HiddenRunner.Run(php, "\"" + health + "\"", Root, TimeSpan.FromSeconds(20), null, "database-health", true);
            if (dbHealth.TimedOut || dbHealth.ExitCode != 0)
            {
                return Failure(StartupStage.VerifyingServices, "MariaDB",
                    "O banco de dados não passou na verificação de leitura." + (String.IsNullOrEmpty(dbHealth.Output) ? "" : " " + dbHealth.Output.Trim()),
                    dbHealth.ExitCode, LastStatus);
            }

            if (token.IsCancellationRequested) return Failure(StartupStage.VerifyingServices, "Grape", "A verificação foi cancelada.", -1, null);
            Report(progress, StartupStage.VerifyingServices, "Verificando o servidor web local", "PHP");
            string httpError;
            int httpStatus = HealthProbe.HttpStatus("http://127.0.0.1:8181/", 5000, out httpError);
            if (httpStatus < 200 || httpStatus >= 400)
            {
                return Failure(StartupStage.VerifyingServices, "PHP",
                    "O servidor web local não respondeu com sucesso." + (String.IsNullOrEmpty(httpError) ? "" : " " + httpError),
                    httpStatus, LastStatus);
            }

            Report(progress, StartupStage.VerifyingServices, "Verificando o acesso seguro HTTPS", "Caddy");
            string httpsError;
            int httpsStatus = HealthProbe.HttpStatus(AppInfo.LocalUrl, 7000, out httpsError);
            if (httpsStatus < 200 || httpsStatus >= 400)
            {
                return Failure(StartupStage.VerifyingServices, "Caddy",
                    "O endereço HTTPS local não respondeu com sucesso." + (String.IsNullOrEmpty(httpsError) ? "" : " " + httpsError),
                    httpsStatus, LastStatus);
            }

            Report(progress, StartupStage.VerifyingServices, "Verificando o canal WebSocket", "WebSocket");
            string wsError;
            if (!HealthProbe.WebSocketHandshake("localhost", 8443, 7000, out wsError))
            {
                return Failure(StartupStage.VerifyingServices, "WebSocket",
                    "O WebSocket não completou o handshake através do HTTPS." + (String.IsNullOrEmpty(wsError) ? "" : " " + wsError),
                    -1, LastStatus);
            }

            return null;
        }

        private bool ValidateHttpsCertificate(out string error)
        {
            error = null;
            try
            {
                string caPath = ResolveCaPath();
                CertificateInfo ca = caPath == null ? null : CertTool.Load(caPath);
                if (ca == null) { error = "A autoridade certificadora local não foi encontrada."; return false; }
                if (ca.NotAfter <= DateTime.Now) { error = "A autoridade certificadora local está expirada."; return false; }
                if (ca.NotBefore > DateTime.Now) { error = "A autoridade certificadora local ainda não é válida."; return false; }

                X509Certificate2 leaf = null;
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(AppInfo.LocalUrl);
                request.Method = "GET";
                request.Timeout = 7000;
                request.ReadWriteTimeout = 7000;
                request.AllowAutoRedirect = false;
                request.Proxy = null;
                request.KeepAlive = false;
                request.UserAgent = "GrapeLauncher/" + AppInfo.Version;
                request.ServerCertificateValidationCallback = delegate(object sender, System.Security.Cryptography.X509Certificates.X509Certificate certificate,
                    System.Security.Cryptography.X509Certificates.X509Chain chain, SslPolicyErrors errors)
                {
                    try { leaf = new X509Certificate2(certificate); } catch { }
                    return true;
                };
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                {
                    if ((int)response.StatusCode < 200 || (int)response.StatusCode >= 400) { error = "O HTTPS local não respondeu com sucesso."; return false; }
                }
                if (leaf == null) { error = "O certificado HTTPS local não pôde ser inspecionado."; return false; }
                try
                {
                    if (leaf.NotBefore > DateTime.Now) { error = "O certificado HTTPS local ainda não é válido. Verifique a data e a hora do Windows."; return false; }
                    if (leaf.NotAfter <= DateTime.Now) { error = "O certificado HTTPS local está expirado."; return false; }

                    string chainError;
                    if (!CertTool.HasValidChain(leaf, caPath, out chainError)) { error = chainError; return false; }
                    return true;
                }
                finally { leaf.Dispose(); }
            }
            catch (Exception ex)
            {
                error = "Não foi possível validar o certificado HTTPS local: " + ex.Message;
                return false;
            }
        }

        private bool EnsureGuestInstaller(out string error)
        {
            error = null;
            if (!WaitForFile(ResolveCaPath() ?? CaddyRootPath, TimeSpan.FromSeconds(15)))
            {
                error = "O Caddy não gerou a autoridade certificadora local em " + CaddyRootPath + ".";
                return false;
            }
            string caPath = ResolveCaPath();
            if (caPath == null)
            {
                error = "A autoridade certificadora do Grape não foi encontrada.";
                return false;
            }
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(DistInstallerPath));
                File.Copy(caPath, Path.Combine(Path.GetDirectoryName(DistInstallerPath), "caddy-root.crt"), true);
            }
            catch (Exception ex) { Log.Exception("Could not copy root certificate", ex); }

            if (CertTool.InstallerMatchesCa(DistInstallerPath, caPath)) return true;

            string directError;
            if (TryGenerateGuestInstaller(out directError)) return true;
            Log.Write("Direct guest installer generation failed: " + directError);

            if (File.Exists(MakeGuestInstallerPath))
            {
                Dictionary<string, string> env = new Dictionary<string, string>();
                env["GRAPE_HEADLESS"] = "1";
                RunResult run = HiddenRunner.Run(MakeGuestInstallerPath, String.Empty, Root,
                    TimeSpan.FromSeconds(45), env, "make-guest-installer", true);
                if (!run.TimedOut && CertTool.InstallerMatchesCa(DistInstallerPath, caPath)) return true;
                Log.Write("make-guest-installer fallback exit=" + run.ExitCode + " timedOut=" + run.TimedOut);
            }
            error = "Não foi possível gerar deploy\\ca\\dist\\install-ca.bat para convidados. " + directError;
            return false;
        }

        private bool TryGenerateGuestInstaller(out string error)
        {
            error = null;
            try
            {
                string templatePath = Path.Combine(Root, "deploy", "ca", "guest-installer-template.bat");
                if (!File.Exists(templatePath)) { error = "O modelo do instalador de convidados não existe."; return false; }
                string caPath = ResolveCaPath();
                if (caPath == null) { error = "A autoridade certificadora do Grape não foi encontrada."; return false; }
                byte[] der = CertTool.ReadDer(caPath);
                if (der == null || der.Length < 100) { error = "O certificado da CA local não pôde ser lido."; return false; }
                string template = File.ReadAllText(templatePath);
                if (template.IndexOf("@CERT_BASE64@", StringComparison.Ordinal) < 0)
                {
                    error = "O modelo do instalador não contém o marcador do certificado.";
                    return false;
                }
                string script = template.Replace("@CERT_BASE64@", Convert.ToBase64String(der));
                Directory.CreateDirectory(Path.GetDirectoryName(DistInstallerPath));
                string temp = DistInstallerPath + ".tmp";
                File.WriteAllText(temp, script, new UTF8Encoding(false));
                if (!CertTool.InstallerMatchesCa(temp, caPath))
                {
                    try { File.Delete(temp); } catch { }
                    error = "O instalador de convidados gerado não corresponde à CA atual.";
                    return false;
                }
                if (File.Exists(DistInstallerPath)) File.Delete(DistInstallerPath);
                File.Move(temp, DistInstallerPath);
                Log.Write("Guest installer generated directly from " + caPath);
                return true;
            }
            catch (Exception ex)
            {
                error = "Falha ao gerar o instalador de convidados: " + ex.Message;
                Log.Exception("Could not generate guest installer", ex);
                return false;
            }
        }

        private Process StartHostProcess()
        {
            ProcessStartInfo psi = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "cmd.exe"));
            string relative = RelativeToRoot(StartHostPath);
            psi.Arguments = "/d /s /c \"\"" + relative + "\"\"";
            psi.WorkingDirectory = Root;
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.WindowStyle = ProcessWindowStyle.Hidden;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.EnvironmentVariables["GRAPE_HEADLESS"] = "1";
            psi.EnvironmentVariables["GRAPE_LAUNCHER"] = "1";
            if (SharedTlsEnabled && File.Exists(TlsCertPath) && File.Exists(TlsKeyPath))
            {
                psi.EnvironmentVariables["GRAPE_TLS_CERT"] = TlsCertPath;
                psi.EnvironmentVariables["GRAPE_TLS_KEY"] = TlsKeyPath;
                psi.EnvironmentVariables["GRAPE_TRUST_ROOT"] = TrustRootPath;
            }

            Process process = new Process();
            process.StartInfo = psi;
            process.EnableRaisingEvents = true;
            process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
            {
                if (e.Data != null) Log.Write("[start-host] " + e.Data);
            };
            process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e)
            {
                if (e.Data != null) Log.Write("[start-host:err] " + e.Data);
            };
            process.Exited += delegate(object sender, EventArgs e)
            {
                try { Log.Write("start-host.bat exited with code " + process.ExitCode); }
                catch { }
            };
            process.Start();
            _host = process;
            process.BeginOutputReadLine();
            process.BeginErrorReadLine();
            Log.Write("Started bin\\start-host.bat hidden, PID " + process.Id);
            return process;
        }

        private void EnsureGuestInstaller()
        {
            if (_stopRequested) return;
            string caPath = ResolveCaPath();
            if (caPath == null || !WaitForFile(caPath, TimeSpan.FromSeconds(45)))
            {
                Log.Write("Grape root certificate not found at " + (caPath ?? TrustRootPath));
                return;
            }

            bool fresh = WaitForFreshFile(DistInstallerPath, TimeSpan.FromSeconds(30), LaunchUtc.AddSeconds(-3));
            if (fresh && CertTool.InstallerMatchesCa(DistInstallerPath, caPath))
            {
                Log.Write("Guest CA installer already matches the live Grape CA.");
                return;
            }

            if (!File.Exists(MakeGuestInstallerPath))
            {
                Log.Write("make-guest-installer.bat is missing; will use deploy\\ca\\install-ca.bat if needed.");
                return;
            }

            Log.Write("Refreshing deploy\\ca\\dist\\install-ca.bat from the live Caddy CA ...");
            Dictionary<string, string> env = new Dictionary<string, string>();
            env["GRAPE_HEADLESS"] = "1";
            RunResult result = HiddenRunner.Run(MakeGuestInstallerPath, string.Empty, Root,
                TimeSpan.FromSeconds(60), env, "make-guest-installer", true);
            Log.Write("make-guest-installer exit=" + result.ExitCode + " timedOut=" + result.TimedOut);
        }

        private void DetectCertificate()
        {
            string caPath = ResolveCaPath();
            CertificateKnown = false;
            CertificateInstalled = false;
            if (caPath == null)
            {
                Log.Write("No Caddy CA found.");
                return;
            }
            CertificateInfo info = CertTool.Load(caPath);
            if (info == null)
            {
                Log.Write("Caddy CA exists but could not be parsed: " + caPath);
                return;
            }
            CertificateKnown = true;
            CertificateThumbprint = info.Thumbprint;
            CertificateSubject = info.Subject;
            CertificateNotAfter = info.NotAfter;
            CertificateInstalled = CertTool.IsTrusted(info.Thumbprint);
            Log.Write("Caddy CA: " + info.Subject + " / " + info.Thumbprint + " / expira em " + info.NotAfter.ToString("u"));
        }

        public string ResolveCaPath()
        {
            // No modo compartilhado, a raiz é a mesma em todos os PCs do Grape.
            // Se a geração do certificado do host falhou, mantém o TLS interno
            // antigo e usa a CA do Caddy para não deixar a página sem confiança.
            if (SharedTlsEnabled && File.Exists(TrustRootPath)) return TrustRootPath;
            return File.Exists(CaddyRootPath) ? CaddyRootPath : null;
        }

        public string SelectInstaller()
        {
            string ca = ResolveCaPath();
            if (ca != null && File.Exists(DistInstallerPath) && CertTool.InstallerMatchesCa(DistInstallerPath, ca))
                return DistInstallerPath;
            if (File.Exists(DeployInstallerPath))
            {
                Log.Write("Using deploy\\ca\\install-ca.bat (dist installer missing or stale).");
                return DeployInstallerPath;
            }
            if (File.Exists(DistInstallerPath))
            {
                Log.Write("Using deploy\\ca\\dist\\install-ca.bat although it could not be verified.");
                return DistInstallerPath;
            }
            return null;
        }

        public string PromptInstallerPath()
        {
            string selected = SelectInstaller();
            return selected ?? DistInstallerPath;
        }

        /// <summary>
        /// Instala a CA do Caddy somente no repositório do usuário atual, sem
        /// administrador, UAC, scripts externos ou caminhos de instalador. A tela
        /// que chama este método já explicou e confirmou a operação.
        /// </summary>
        public CaInstallResult InstallCertificate()
        {
            CaInstallResult result = new CaInstallResult();
            result.Installer = "Windows (usuário atual)";
            string caPath = ResolveCaPath();
            if (caPath == null)
            {
                result.ExitCode = -1;
                result.Output = "A autoridade certificadora local do Grape não foi encontrada.";
                Log.Write(result.Output);
                return result;
            }

            CertificateInfo info = CertTool.Load(caPath);
            if (info == null)
            {
                result.ExitCode = -1;
                result.Output = "A autoridade certificadora local não pôde ser lida.";
                Log.Write(result.Output);
                return result;
            }

            CertificateThumbprint = info.Thumbprint;
            CertificateSubject = info.Subject;
            CertificateNotAfter = info.NotAfter;
            CertificateKnown = true;

            if (info.NotAfter <= DateTime.Now)
            {
                result.ExitCode = -1;
                result.Output = "A autoridade certificadora local está expirada. Feche o Grape, remova a pasta %APPDATA%\\Caddy\\pki e abra novamente.";
                Log.Write(result.Output);
                return result;
            }
            if (info.NotBefore > DateTime.Now)
            {
                result.ExitCode = -1;
                result.Output = "A autoridade certificadora local ainda não é válida. Verifique a data e a hora do Windows.";
                Log.Write(result.Output);
                return result;
            }

            if (CertTool.IsTrusted(info.Thumbprint))
            {
                CertificateInstalled = true;
                result.Success = true;
                result.ExitCode = 0;
                result.Output = "O certificado já estava confiável nesta conta do Windows.";
                Log.Write("CA already trusted for current user: " + info.Thumbprint);
                return result;
            }

            try
            {
                string certutil = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "certutil.exe");
                if (!File.Exists(certutil))
                {
                    result.ExitCode = -1;
                    result.Output = "O componente de certificados do Windows (certutil.exe) não foi encontrado.";
                    Log.Write(result.Output);
                    return result;
                }

                string arguments = "-user -addstore Root \"" + caPath + "\"";
                // O Windows mostra um aviso de seguranca que precisa ser aceito; 30s
                // era pouco e fazia a primeira instalacao falhar em PCs mais lentos.
                RunResult run = HiddenRunner.Run(certutil, arguments, Root, TimeSpan.FromSeconds(120), null, "certutil-ca", true);
                result.ExitCode = run.ExitCode;
                result.TimedOut = run.TimedOut;
                result.Output = run.Output;

                for (int attempt = 0; attempt < 6 && !CertificateInstalled; attempt++)
                {
                    if (attempt > 0) Thread.Sleep(400);
                    CertificateInstalled = CertTool.IsTrusted(info.Thumbprint);
                }
                result.Success = !run.TimedOut && run.ExitCode == 0 && CertificateInstalled;
                if (result.Success)
                {
                    result.Output = "Certificado adicionado à loja de Autoridades de Certificação Raiz Confiáveis do usuário atual.";
                }
                else if (!CertificateInstalled)
                {
                    result.Output = (String.IsNullOrEmpty(run.Output) ? String.Empty : run.Output.Trim() + Environment.NewLine + Environment.NewLine) +
                        "O Windows não confirmou a confiança no certificado. Verifique as políticas de certificado da conta.";
                }
                Log.Write("CA trust via certutil: exit=" + run.ExitCode + " timedOut=" + run.TimedOut + " trusted=" + CertificateInstalled + "; thumbprint=" + info.Thumbprint);
            }
            catch (Exception ex)
            {
                result.ExitCode = 1;
                result.Output = "Não foi possível gravar o certificado na loja do usuário atual: " + ex.Message;
                Log.Exception("Could not trust Caddy CA in CurrentUser store", ex);
            }

            CertificateInstalled = CertTool.IsTrusted(info.Thumbprint);
            result.Success = CertificateInstalled;
            if (!result.Success && String.IsNullOrEmpty(result.Output))
                result.Output = "O Windows não confirmou a confiança no certificado.";
            return result;
        }

        public void MarkFirstRunCompleted(string result)
        {
            LauncherState state = StateStore.Load();
            state.FirstRunCompleted = true;
            state.CertificateInstalled = CertificateInstalled;
            state.CertificateThumbprint = CertificateThumbprint;
            state.LastInstallResult = result;
            StateStore.Save(state);
            FirstRun = false;
            Log.Write("First-run marker saved: " + result);
        }

        public void SaveCertificateState()
        {
            LauncherState state = StateStore.Load();
            state.FirstRunCompleted = true;
            state.CertificateInstalled = CertificateInstalled;
            state.CertificateThumbprint = CertificateThumbprint;
            state.LastInstallResult = "installed";
            StateStore.Save(state);
            FirstRun = false;
        }

        public void StopServices()
        {
            lock (_sync)
            {
                if (_stopCompleted) return;
                if (_stopRequested)
                {
                    while (!_stopCompleted) System.Threading.Monitor.Wait(_sync);
                    return;
                }
                _stopRequested = true;
            }

            try
            {
                Log.Write("Stopping Grape services ...");
                if (File.Exists(StopHostPath))
                {
                    Dictionary<string, string> env = new Dictionary<string, string>();
                    env["GRAPE_HEADLESS"] = "1";
                    RunResult stop = HiddenRunner.Run(StopHostPath, string.Empty, Root,
                        TimeSpan.FromSeconds(30), env, "stop-host", true);
                    Log.Write("stop-host exit=" + stop.ExitCode + " timedOut=" + stop.TimedOut);
                }

                if (_host != null)
                {
                    try
                    {
                        if (!_host.HasExited) _host.Kill();
                    }
                    catch { }
                    try { _host.Dispose(); } catch { }
                    _host = null;
                }

                if (_job != null)
                {
                    try { _job.Dispose(); } catch { }
                    _job = null;
                }
                HttpsReady = false;
            }
            finally
            {
                lock (_sync)
                {
                    _stopCompleted = true;
                    System.Threading.Monitor.PulseAll(_sync);
                }
                Log.Write("Grape services stopped.");
            }
        }

        private bool WaitForHttps(TimeSpan timeout)
        {
            bool loggedFailure = false;
            Stopwatch watch = Stopwatch.StartNew();
            while (watch.Elapsed < timeout)
            {
                if (_stopRequested) return false;
                try
                {
                    if (_host != null && _host.HasExited && watch.Elapsed.TotalSeconds > 8)
                    {
                        Log.Write("start-host.bat exited before the HTTPS endpoint became ready.");
                        return false;
                    }
                }
                catch { }
                try
                {
                    HttpWebRequest request = (HttpWebRequest)WebRequest.Create(AppInfo.LocalUrl);
                    request.Method = "GET";
                    request.Timeout = 5000;
                    request.ReadWriteTimeout = 5000;
                    request.AllowAutoRedirect = false;
                    request.Proxy = null;
                    request.KeepAlive = false;
                    request.UserAgent = "GrapeLauncher/" + AppInfo.Version;
                    request.ServerCertificateValidationCallback = delegate { return true; };
                    using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                    {
                        int code = (int)response.StatusCode;
                        if (code >= 200 && code < 400) return true;
                    }
                }
                catch (WebException ex)
                {
                    if (!loggedFailure)
                    {
                        Log.Write("HTTPS poll failed: " + ex.Status + " / " + ex.Message);
                        loggedFailure = true;
                    }
                    HttpWebResponse response = ex.Response as HttpWebResponse;
                    if (response != null)
                    {
                        try { response.Close(); } catch { }
                    }
                }
                catch (Exception ex)
                {
                    if (!loggedFailure)
                    {
                        Log.Write("HTTPS poll failed: " + ex.Message);
                        loggedFailure = true;
                    }
                }
                Thread.Sleep(1500);
            }
            return false;
        }

        private static bool WaitForFile(string path, TimeSpan timeout)
        {
            Stopwatch watch = Stopwatch.StartNew();
            while (watch.Elapsed < timeout)
            {
                if (File.Exists(path)) return true;
                Thread.Sleep(1000);
            }
            return File.Exists(path);
        }

        private static bool WaitForFreshFile(string path, TimeSpan timeout, DateTime newerThanUtc)
        {
            Stopwatch watch = Stopwatch.StartNew();
            while (watch.Elapsed < timeout)
            {
                try
                {
                    if (File.Exists(path) && File.GetLastWriteTimeUtc(path) >= newerThanUtc) return true;
                }
                catch { }
                Thread.Sleep(1000);
            }
            try { return File.Exists(path) && File.GetLastWriteTimeUtc(path) >= newerThanUtc; }
            catch { return false; }
        }

        public void OpenLogs()
        {
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo("explorer.exe", "\"" + LogsDir + "\"");
                psi.UseShellExecute = true;
                Process.Start(psi);
            }
            catch (Exception ex)
            {
                Log.Exception("Could not open the logs folder", ex);
            }
        }

        public string InstallerDisplayPath()
        {
            string path = PromptInstallerPath();
            if (string.IsNullOrEmpty(path)) return "(não encontrado)";
            if (path.StartsWith(Root, StringComparison.OrdinalIgnoreCase))
                return path.Substring(Root.Length).TrimStart('\\');
            return path;
        }

        public string CertificateSummary()
        {
            if (!CertificateKnown) return "CA local não encontrada";
            return CertificateSubject + " (expira em " + CertificateNotAfter.ToString("yyyy-MM-dd") + ")";
        }

        public string DiagnosticsTail()
        {
            StringBuilder builder = new StringBuilder();
            builder.AppendLine("Consulte os logs: " + LogsDir);
            string[] files = new string[]
            {
                Path.Combine(LogsDir, "launcher.log"),
                Path.Combine(LogsDir, "http.log"),
                Path.Combine(LogsDir, "websocket.log"),
                Path.Combine(LogsDir, "caddy.log"),
                Path.Combine(LogsDir, "mysql.log")
            };
            foreach (string file in files)
            {
                string tail = ReadTail(file, 6, 64 * 1024);
                if (string.IsNullOrEmpty(tail)) continue;
                builder.AppendLine();
                builder.AppendLine("--- " + Path.GetFileName(file) + " ---");
                builder.AppendLine(tail);
            }
            string text = builder.ToString();
            if (text.Length > 4000) text = text.Substring(text.Length - 4000);
            return text;
        }

        private static string ReadTail(string path, int maxLines, int maxBytes)
        {
            try
            {
                if (!File.Exists(path)) return string.Empty;
                using (FileStream stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                {
                    long start = Math.Max(0, stream.Length - maxBytes);
                    stream.Seek(start, SeekOrigin.Begin);
                    using (StreamReader reader = new StreamReader(stream, Encoding.UTF8, true))
                    {
                        string text = reader.ReadToEnd();
                        string[] lines = text.Replace("\r\n", "\n").Split((char)10);
                        int count = Math.Min(maxLines, lines.Length);
                        StringBuilder builder = new StringBuilder();
                        for (int i = lines.Length - count; i < lines.Length; i++)
                        {
                            if (i < 0) continue;
                            builder.AppendLine(lines[i]);
                        }
                        return builder.ToString().Trim();
                    }
                }
            }
            catch { return string.Empty; }
        }

        private string RelativeToRoot(string path)
        {
            string prefix = Root.TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            if (path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) return path.Substring(prefix.Length);
            return path;
        }

        private static string FindRadminIp()
        {
            try
            {
                foreach (NetworkInterface ni in NetworkInterface.GetAllNetworkInterfaces())
                {
                    if (ni.OperationalStatus != OperationalStatus.Up) continue;
                    foreach (UnicastIPAddressInformation address in ni.GetIPProperties().UnicastAddresses)
                    {
                        if (address.Address.AddressFamily != AddressFamily.InterNetwork) continue;
                        string value = address.Address.ToString();
                        if (value.StartsWith("26.", StringComparison.Ordinal)) return value;
                    }
                }
            }
            catch { }
            return null;
        }

        public int RunSmokeTest()
        {
            Log.Write("Smoke test: starting services");
            bool ready = StartServices();
            StringBuilder report = new StringBuilder();
            report.AppendLine("Grape launcher smoke test");
            report.AppendLine("Time: " + DateTime.Now.ToString("u"));
            report.AppendLine("Root: " + Root);
            report.AppendLine("HTTPS ready: " + ready);
            report.AppendLine("Certificate known: " + CertificateKnown);
            report.AppendLine("Certificate installed: " + CertificateInstalled);
            report.AppendLine("Certificate thumbprint: " + (CertificateThumbprint ?? "(none)"));
            report.AppendLine("First run marker pending: " + FirstRun);
            report.AppendLine("Installer: " + InstallerDisplayPath());
            report.AppendLine("Radmin IPv4: " + (RadminIp ?? "(none)"));
            if (!ready) report.AppendLine("Error: " + (LastError ?? "(none)"));
            StopServices();
            report.AppendLine("Services stopped: true");
            report.AppendLine("Smoke test: " + (ready ? "PASS" : "FAIL"));
            try { File.WriteAllText(Path.Combine(LogsDir, "launcher-smoke.txt"), report.ToString()); }
            catch (Exception ex) { Log.Exception("Could not write smoke report", ex); }
            Log.Write("Smoke test: " + (ready ? "PASS" : "FAIL"));
            return ready ? 0 : 1;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            if (_job != null)
            {
                try { _job.Dispose(); } catch { }
                _job = null;
            }
            if (_host != null)
            {
                try { _host.Dispose(); } catch { }
                _host = null;
            }
        }
    }

    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            LauncherOptions options = LauncherOptions.Parse(args);
            try { ServicePointManager.SecurityProtocol = (SecurityProtocolType)3072; } catch { }
            try { ServicePointManager.Expect100Continue = false; } catch { }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            string root = Path.GetFullPath(AppDomain.CurrentDomain.BaseDirectory).TrimEnd(Path.DirectorySeparatorChar);

            string mutexName = "GrapeLauncher_" + ShortHash(root);
            bool createdNew;
            using (Mutex mutex = new Mutex(true, mutexName, out createdNew))
            {
                if (!createdNew)
                {
                    if (!options.SmokeTest)
                    {
                        MessageBox.Show("O Grape já está em execução.\n\nUse a janela do Grape na barra de tarefas para abri-lo.",
                            "Grape", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    }
                    return 0;
                }

                if (!options.SmokeTest && !HasArgument(args, "--from-update") && IsUpdateInProgress(root))
                {
                    MessageBox.Show("O Grape está sendo atualizado.\n\nAguarde alguns instantes; o aplicativo abrirá automaticamente.",
                        "Grape", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return 0;
                }

                using (LauncherContext context = new LauncherContext(root, options))
                {
                    context.Initialize();
                    if (options.SmokeTest) return context.RunSmokeTest();

                    Application.ThreadException += delegate(object sender, ThreadExceptionEventArgs e)
                    {
                        Log.Exception("Unhandled UI exception", e.Exception);
                        MessageBox.Show("O Grape encontrou um erro inesperado.\n\n" + e.Exception.Message + "\n\nRegistros: " + context.LogsDir,
                            "Grape", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    };
                    AppDomain.CurrentDomain.UnhandledException += delegate(object sender, UnhandledExceptionEventArgs e)
                    {
                        Log.Exception("Unhandled exception", e.ExceptionObject as Exception);
                    };

                    try
                    {
                        Application.Run(new MainForm(context));
                        return 0;
                    }
                    catch (Exception ex)
                    {
                        Log.Exception("Fatal launcher error", ex);
                        MessageBox.Show("Não foi possível iniciar o Grape.\n\n" + ex.Message + "\n\nRegistros: " + context.LogsDir,
                            "Grape", MessageBoxButtons.OK, MessageBoxIcon.Error);
                        return 1;
                    }
                }
            }
        }

        private static bool HasArgument(string[] args, string expected)
        {
            if (args == null) return false;
            foreach (string raw in args)
            {
                if (String.Equals((raw ?? String.Empty).Trim(), expected, StringComparison.OrdinalIgnoreCase)) return true;
            }
            return false;
        }

        private static bool IsUpdateInProgress(string root)
        {
            try
            {
                using (Mutex updateMutex = Mutex.OpenExisting(UpdateProtocol.GetUpdateMutexName(root)))
                {
                    bool acquired = false;
                    try { acquired = updateMutex.WaitOne(0); }
                    catch (AbandonedMutexException) { acquired = true; }
                    if (!acquired) return true;
                    try { updateMutex.ReleaseMutex(); } catch { }
                    return false;
                }
            }
            catch (WaitHandleCannotBeOpenedException) { return false; }
            catch (UnauthorizedAccessException) { return true; }
            catch { return false; }
        }

        private static string ShortHash(string text)
        {
            using (SHA1 sha = SHA1.Create())
            {
                byte[] hash = sha.ComputeHash(Encoding.UTF8.GetBytes(text ?? string.Empty));
                StringBuilder builder = new StringBuilder();
                for (int i = 0; i < 8; i++) builder.Append(hash[i].ToString("x2"));
                return builder.ToString();
            }
        }
    }
}