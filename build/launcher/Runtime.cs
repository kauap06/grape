using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Authentication;
using System.Text;
using System.Threading;

namespace Grape.Launcher
{
    internal enum StartupStage
    {
        NotInitialized,
        Extracting,
        PreparingDependencies,
        InitializingDatabase,
        PreparingCertificates,
        StartingServices,
        VerifyingServices,
        InitializingWebView2,
        OpeningApplication,
        Ready,
        Failed,
        Recovering
    }

    internal sealed class StartupUpdate
    {
        public StartupStage Stage;
        public string Detail;
        public string Component;

        public StartupUpdate(StartupStage stage, string detail, string component)
        {
            Stage = stage;
            Detail = detail;
            Component = component;
        }
    }

    internal sealed class StartupFailure
    {
        public StartupStage Stage;
        public string Component;
        public string Detail;
        public int ExitCode = -1;
        public string StatusDetail;

        public string ToUserText(string logsDir)
        {
            StringBuilder text = new StringBuilder();
            text.AppendLine("Etapa: " + StartupText.StageLabel(Stage));
            if (!String.IsNullOrEmpty(Component)) text.AppendLine("Componente: " + Component);
            if (!String.IsNullOrEmpty(Detail)) text.AppendLine();
            if (!String.IsNullOrEmpty(Detail)) text.AppendLine(Detail);
            if (!String.IsNullOrEmpty(StatusDetail) && StatusDetail != Detail)
            {
                text.AppendLine();
                text.AppendLine("Detalhe informado pelo inicializador: " + StatusDetail);
            }
            text.AppendLine();
            text.AppendLine("Registros: " + logsDir);
            return text.ToString();
        }
    }

    internal static class StartupText
    {
        public static string StageLabel(StartupStage stage)
        {
            switch (stage)
            {
                case StartupStage.Extracting: return "Extraindo os arquivos";
                case StartupStage.PreparingDependencies: return "Preparando os componentes";
                case StartupStage.InitializingDatabase: return "Preparando o banco de dados";
                case StartupStage.PreparingCertificates: return "Preparando o certificado de segurança";
                case StartupStage.StartingServices: return "Iniciando os serviços locais";
                case StartupStage.VerifyingServices: return "Verificando os serviços";
                case StartupStage.InitializingWebView2: return "Preparando a janela do Grape";
                case StartupStage.OpeningApplication: return "Abrindo o Grape";
                case StartupStage.Ready: return "Grape pronto";
                case StartupStage.Failed: return "Falha na inicialização";
                case StartupStage.Recovering: return "Tentando novamente";
                default: return "Iniciando o Grape";
            }
        }

        public static StartupStage Parse(string value)
        {
            value = (value ?? String.Empty).Trim().ToUpperInvariant();
            if (value == "PREPARING" || value == "DEPENDENCIES" || value == "PORTS") return StartupStage.PreparingDependencies;
            if (value == "DATABASE") return StartupStage.InitializingDatabase;
            if (value == "SERVICES" || value == "WEBSOCKET" || value == "HTTPS" || value == "DISCOVERY") return StartupStage.StartingServices;
            if (value == "CERTIFICATES") return StartupStage.PreparingCertificates;
            if (value == "READY") return StartupStage.VerifyingServices;
            return StartupStage.NotInitialized;
        }
    }

    internal sealed class StartupStatus
    {
        public string Stage = String.Empty;
        public string Detail = String.Empty;
        public string Component = String.Empty;
        public string Status = String.Empty;
        public int Code = -1;
    }

    internal static class StartupStatusReader
    {
        public static StartupStatus Read(string path)
        {
            StartupStatus status = new StartupStatus();
            try
            {
                if (!File.Exists(path)) return status;
                string[] lines = File.ReadAllLines(path, Encoding.UTF8);
                foreach (string raw in lines)
                {
                    string line = raw ?? String.Empty;
                    int split = line.IndexOf('=');
                    if (split <= 0) continue;
                    string key = line.Substring(0, split).Trim().ToUpperInvariant();
                    string value = line.Substring(split + 1).Trim();
                    if (key == "STAGE") status.Stage = value;
                    else if (key == "DETAIL") status.Detail = value;
                    else if (key == "COMPONENT") status.Component = value;
                    else if (key == "STATUS") status.Status = value.ToUpperInvariant();
                    else if (key == "CODE")
                    {
                        int code;
                        if (Int32.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out code)) status.Code = code;
                    }
                }
            }
            catch { }
            return status;
        }
    }

    internal static class HealthProbe
    {
        public static bool Tcp(string host, int port, int timeoutMs)
        {
            try
            {
                using (TcpClient client = new TcpClient())
                {
                    IAsyncResult result = client.BeginConnect(host, port, null, null);
                    bool connected = result.AsyncWaitHandle.WaitOne(timeoutMs);
                    try { result.AsyncWaitHandle.Close(); } catch { }
                    if (!connected) return false;
                    client.EndConnect(result);
                    return true;
                }
            }
            catch { return false; }
        }

        public static int HttpStatus(string url, int timeoutMs, out string error)
        {
            error = null;
            try
            {
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
                request.Method = "GET";
                request.Timeout = timeoutMs;
                request.ReadWriteTimeout = timeoutMs;
                request.AllowAutoRedirect = false;
                request.Proxy = null;
                request.KeepAlive = false;
                request.UserAgent = "GrapeLauncher/" + AppInfo.Version;
                request.ServerCertificateValidationCallback = delegate { return true; };
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                    return (int)response.StatusCode;
            }
            catch (WebException ex)
            {
                error = ex.Message;
                HttpWebResponse response = ex.Response as HttpWebResponse;
                if (response != null)
                {
                    int code = (int)response.StatusCode;
                    response.Close();
                    return code;
                }
                return -1;
            }
            catch (Exception ex)
            {
                error = ex.Message;
                return -1;
            }
        }

        public static bool WebSocketHandshake(string host, int port, int timeoutMs, out string error)
        {
            error = null;
            try
            {
                using (TcpClient client = new TcpClient())
                {
                    IAsyncResult result = client.BeginConnect(host, port, null, null);
                    bool connected = result.AsyncWaitHandle.WaitOne(timeoutMs);
                    try { result.AsyncWaitHandle.Close(); } catch { }
                    if (!connected) { error = "tempo esgotado ao conectar"; return false; }
                    client.EndConnect(result);
                    client.ReceiveTimeout = timeoutMs;
                    client.SendTimeout = timeoutMs;

                    using (SslStream ssl = new SslStream(client.GetStream(), false,
                        delegate { return true; }))
                    {
                        ssl.AuthenticateAsClient(host, null, SslProtocols.Tls12, false);
                        string key = Convert.ToBase64String(Guid.NewGuid().ToByteArray());
                        string request = "GET /ws HTTP/1.1\r\n" +
                            "Host: " + host + ":" + port.ToString(CultureInfo.InvariantCulture) + "\r\n" +
                            "Upgrade: websocket\r\n" +
                            "Connection: Upgrade\r\n" +
                            "Sec-WebSocket-Key: " + key + "\r\n" +
                            "Sec-WebSocket-Version: 13\r\n" +
                            "Origin: https://" + host + ":" + port.ToString(CultureInfo.InvariantCulture) + "\r\n\r\n";
                        byte[] payload = Encoding.ASCII.GetBytes(request);
                        ssl.Write(payload, 0, payload.Length);
                        ssl.Flush();

                        byte[] buffer = new byte[2048];
                        int read = ssl.Read(buffer, 0, buffer.Length);
                        if (read <= 0) { error = "o servidor fechou a conexao"; return false; }
                        string response = Encoding.ASCII.GetString(buffer, 0, read);
                        if (response.StartsWith("HTTP/1.1 101", StringComparison.OrdinalIgnoreCase)) return true;
                        int lineEnd = response.IndexOf("\r\n", StringComparison.Ordinal);
                        error = lineEnd > 0 ? response.Substring(0, lineEnd) : "resposta invalida do WebSocket";
                        return false;
                    }
                }
            }
            catch (Exception ex)
            {
                error = ex.Message;
                return false;
            }
        }

        public static int ReadTimeoutSeconds(string name, int fallback)
        {
            try
            {
                string value = Environment.GetEnvironmentVariable(name);
                int parsed;
                if (!String.IsNullOrEmpty(value) && Int32.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out parsed))
                {
                    if (parsed < 20) parsed = 20;
                    if (parsed > 900) parsed = 900;
                    return parsed;
                }
            }
            catch { }
            return fallback;
        }
    }
}
