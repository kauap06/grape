//! Local certificate authority, TLS configuration and Windows trust.
//!
//! Grape keeps the previous model: the host owns a small root CA, the HTTPS
//! server uses a certificate signed by it, and guests install that same root
//! once. The CA is stored under %LOCALAPPDATA%\Grape\certs and survives
//! restarts, so trust stays valid after the app is updated.

use anyhow::{anyhow, Context, Result};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use sha1::{Digest, Sha1};
use std::io::Cursor;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

use crate::config::Paths;
use crate::util;

pub const CA_NAME: &str = "Grape Root CA";
pub const CA_SUBJECT: &str = "CN=Grape Root CA, O=Grape";
pub const SERVER_NAME: &str = "Grape Local Server";

#[derive(Clone, Debug)]
pub struct CertBundle {
    pub ca_pem: String,
    pub ca_der: Vec<u8>,
    pub server_cert_pem: String,
    pub server_key_pem: String,
    pub thumbprint: String,
    pub expires_at: i64,
    pub cert_path: PathBuf,
}

pub struct TrustStatus {
    pub installed: bool,
    pub stores: Vec<&'static str>,
    pub thumbprint: String,
    pub name: String,
    pub subject: String,
    pub expires_at: String,
    pub expired: bool,
}

pub fn init_crypto() {
    // The ring provider is intentionally used to keep the build free of CMake
    // and NASM requirements. The deprecation note only concerns post-quantum
    // key exchange, which is not negotiated by this private, local CA.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
}

fn make_ca() -> Result<(CertificateParams, KeyPair, rcgen::Certificate)> {
    let key = KeyPair::generate().context("gerar chave da CA")?;
    let mut params = CertificateParams::new(Vec::new()).context("parâmetros da CA")?;
    params.distinguished_name.push(DnType::CommonName, CA_NAME);
    params
        .distinguished_name
        .push(DnType::OrganizationName, "Grape");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(3650);
    let cert = params
        .self_signed(&key)
        .context("assinar certificado da CA")?;
    Ok((params, key, cert))
}

fn ca_params_for_issuer() -> Result<CertificateParams> {
    let mut params = CertificateParams::new(Vec::new())?;
    params.distinguished_name.push(DnType::CommonName, CA_NAME);
    params
        .distinguished_name
        .push(DnType::OrganizationName, "Grape");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    Ok(params)
}

fn make_server(ca_pem: &str, ca_key_pem: &str) -> Result<(String, String, i64)> {
    let ca_key = KeyPair::from_pem(ca_key_pem).context("carregar chave da CA")?;
    let issuer = Issuer::new(ca_params_for_issuer()?, ca_key);

    let mut names: Vec<String> = vec!["localhost".into(), "127.0.0.1".into()];
    if let Ok(computer) = std::env::var("COMPUTERNAME") {
        let computer = computer.trim().to_lowercase();
        if !computer.is_empty() {
            names.push(computer);
        }
    }
    for adapter in crate::networking::enumerate() {
        names.push(adapter.address);
    }
    let mut unique = Vec::new();
    for name in names {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }

    let mut params = CertificateParams::new(unique).context("SANs do servidor")?;
    params
        .distinguished_name
        .push(DnType::CommonName, SERVER_NAME);
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(397);
    let expires = params.not_after.unix_timestamp();

    let key = KeyPair::generate().context("gerar chave do servidor")?;
    let cert = params
        .signed_by(&key, &issuer)
        .context("assinar certificado do servidor")?;
    let _ = params;
    let cert_pem = format!("{}{}", cert.pem(), ca_pem);
    Ok((cert_pem, key.serialize_pem(), expires))
}

pub fn load_or_create(paths: &Paths) -> Result<CertBundle> {
    init_crypto();
    paths.ensure()?;

    let ca_cert_path = paths.certificate_pem();
    let ca_key_path = paths.ca_key_pem();
    let ca_der_path = paths.certificate_der();
    let server_cert_path = paths.server_cert_pem();
    let server_key_path = paths.server_key_pem();
    let meta_path = paths.certs.join("ca-meta.json");

    let existing: Option<(String, Vec<u8>, String, i64)> = (|| {
        if !ca_cert_path.exists() || !ca_key_path.exists() || !ca_der_path.exists() {
            return None;
        }
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_path).ok()?).ok()?;
        let expiry = meta.get("expiresAtUnix")?.as_i64()?;
        let ca_pem = std::fs::read_to_string(&ca_cert_path).ok()?;
        let ca_der = std::fs::read(&ca_der_path).ok()?;
        let ca_key_pem = std::fs::read_to_string(&ca_key_path).ok()?;
        if ca_der.is_empty() || KeyPair::from_pem(&ca_key_pem).is_err() {
            return None;
        }
        let mut reader = Cursor::new(ca_pem.as_bytes());
        let certs = rustls_pemfile::certs(&mut reader)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if certs.is_empty() || expiry < util::now_secs() {
            return None;
        }
        Some((ca_pem, ca_der, ca_key_pem, expiry))
    })();

    let (ca_pem, ca_der, ca_key_pem, ca_expiry) = match existing {
        Some(found) => found,
        None => generate_ca(paths)?,
    };

    // The leaf is regenerated on every start so new interfaces (including a
    // Radmin VPN adapter that came up after install) are present in its SANs.
    let (server_cert_pem, server_key_pem, _leaf_expiry) = make_server(&ca_pem, &ca_key_pem)?;
    std::fs::write(&server_cert_path, &server_cert_pem)
        .context("gravar certificado do servidor")?;
    std::fs::write(&server_key_path, &server_key_pem).context("gravar chave do servidor")?;

    let ca_thumbprint = thumbprint(&ca_der);
    Ok(CertBundle {
        ca_pem,
        ca_der,
        server_cert_pem,
        server_key_pem,
        thumbprint: ca_thumbprint,
        expires_at: ca_expiry,
        cert_path: ca_cert_path,
    })
}

fn generate_ca(paths: &Paths) -> Result<(String, Vec<u8>, String, i64)> {
    let (params, key, cert) = make_ca()?;
    let ca_pem = cert.pem();
    let ca_key_pem = key.serialize_pem();
    let ca_der = cert.der().to_vec();
    std::fs::write(paths.certificate_pem(), &ca_pem).context("gravar CA PEM")?;
    std::fs::write(paths.certificate_der(), &ca_der).context("gravar CA DER")?;
    std::fs::write(paths.ca_key_pem(), &ca_key_pem).context("gravar chave da CA")?;
    let expiry = params.not_after.unix_timestamp();
    write_ca_meta(paths, &ca_der, expiry)?;
    Ok((ca_pem, ca_der, ca_key_pem, expiry))
}

fn write_ca_meta(paths: &Paths, der: &[u8], ca_expiry: i64) -> Result<()> {
    let meta = serde_json::json!({
        "name": CA_NAME,
        "subject": CA_SUBJECT,
        "thumbprint": thumbprint(der),
        "expiresAt": util::format_iso(ca_expiry),
        "expiresAtUnix": ca_expiry,
    });
    let raw = serde_json::to_vec_pretty(&meta)?;
    crate::config::write_atomic(&paths.certs.join("ca-meta.json"), &raw)
}

pub fn thumbprint(der: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(der);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{:02X}", byte))
        .collect()
}

pub fn server_config(bundle: &CertBundle) -> Result<Arc<rustls::ServerConfig>> {
    init_crypto();
    let certs: Vec<CertificateDer<'static>> =
        rustls_pemfile::certs(&mut Cursor::new(bundle.server_cert_pem.as_bytes()))
            .collect::<Result<_, _>>()
            .context("ler certificado do servidor")?;
    let key: PrivateKeyDer<'static> =
        rustls_pemfile::private_key(&mut Cursor::new(bundle.server_key_pem.as_bytes()))?
            .ok_or_else(|| anyhow!("chave privada do servidor ausente"))?;
    let mut config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("configurar TLS")?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

pub fn install_ca(der: &[u8]) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::Security::Cryptography::{
            CertAddEncodedCertificateToStore, CertCloseStore, CertOpenSystemStoreW,
            CERT_STORE_ADD_REPLACE_EXISTING, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
        };
        unsafe {
            let store = CertOpenSystemStoreW(None, w!("ROOT"))
                .context("abrir repositório de raízes do usuário")?;
            let encoding = windows::Win32::Security::Cryptography::CERT_QUERY_ENCODING_TYPE(
                X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0,
            );
            let result = CertAddEncodedCertificateToStore(
                Some(store),
                encoding,
                der,
                CERT_STORE_ADD_REPLACE_EXISTING,
                None,
            );
            let _ = CertCloseStore(Some(store), 0);
            result.context("adicionar CA ao repositório do usuário")?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = der;
        Err(anyhow!(
            "instalação automática da CA disponível apenas no Windows"
        ))
    }
}

/// Batch file that a guest can run to trust this host's CA. The DER is
/// embedded so a single file is enough, matching the original Grape flow.
pub fn guest_installer_script(der: &[u8]) -> String {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(der);
    format!(
        "@echo off\r\nsetlocal EnableExtensions\r\nif /i \"%~1\"==\"/silent\" set \"SILENT=1\"\r\n\
set \"TMP_CRT=%TEMP%\\grape-ca-%RANDOM%%RANDOM%.cer\"\r\n\
set \"GRAPE_CA_B64={encoded}\"\r\n\
> \"%TMP_CRT%\" echo -----BEGIN CERTIFICATE-----\r\n\
>> \"%TMP_CRT%\" echo %GRAPE_CA_B64%\r\n\
>> \"%TMP_CRT%\" echo -----END CERTIFICATE-----\r\n\
if \"%SILENT%\"==\"0\" echo Instalando o certificado HTTPS do Grape neste PC...\r\n\
certutil -decode \"%TMP_CRT%\" \"%TMP_CRT%.der\" >nul 2>&1\r\n\
if errorlevel 1 goto :erro\r\n\
certutil -user -addstore -f ROOT \"%TMP_CRT%.der\" >nul 2>&1\r\n\
if errorlevel 1 goto :erro\r\n\
del \"%TMP_CRT%\" \"%TMP_CRT%.der\" >nul 2>&1\r\n\
echo Pronto! Este PC agora confia no certificado do Grape.\r\n\
echo Feche e reabra o navegador e abra novamente o link HTTPS da sala.\r\n\
if \"%SILENT%\"==\"1\" exit /b 0\r\n\
pause\r\nexit /b 0\r\n\
:erro\r\ndel \"%TMP_CRT%\" \"%TMP_CRT%.der\" >nul 2>&1\r\n\
echo ERRO: nao foi possivel instalar o certificado.\r\n\
echo Importe manualmente o arquivo grape-root.crt em Autoridades de Certificacao Raiz Confiaveis.\r\n\
if \"%SILENT%\"==\"0\" pause\r\nexit /b 1\r\n"
    )
}

pub fn write_guest_installer(bundle: &CertBundle) -> Result<PathBuf> {
    let Some(dir) = bundle.cert_path.parent() else {
        return Err(anyhow!("pasta do certificado ausente"));
    };
    let path = dir.join("install-ca.bat");
    std::fs::write(&path, guest_installer_script(&bundle.ca_der).as_bytes())
        .with_context(|| format!("escrever {}", path.display()))?;
    Ok(path)
}

pub fn store_has_thumbprint(hive: &str, thumb: &str) -> bool {
    let path = format!(
        "{}\\SOFTWARE\\Microsoft\\SystemCertificates\\Root\\Certificates\\{}",
        hive, thumb
    );
    let mut command = Command::new("reg");
    command.args(["query", &path]);
    command.stdout(std::process::Stdio::null());
    command.stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub fn trust_status(bundle: &CertBundle) -> TrustStatus {
    let mut stores = Vec::new();
    if store_has_thumbprint("HKCU", &bundle.thumbprint) {
        stores.push("usuário atual");
    }
    if store_has_thumbprint("HKLM", &bundle.thumbprint) {
        stores.push("computador");
    }
    let now = util::now_secs();
    TrustStatus {
        installed: !stores.is_empty(),
        stores,
        thumbprint: bundle.thumbprint.clone(),
        name: CA_NAME.to_string(),
        subject: CA_SUBJECT.to_string(),
        expires_at: util::format_iso(bundle.expires_at),
        expired: bundle.expires_at < now,
    }
}

pub fn status_json(bundle: &CertBundle) -> serde_json::Value {
    let trust = trust_status(bundle);
    serde_json::json!({
        "platform": "Windows",
        "certPath": bundle.cert_path.to_string_lossy(),
        "installerPath": bundle.cert_path.parent().map(|dir| dir.join("install-ca.bat").to_string_lossy().to_string()),
        "thumbprint": trust.thumbprint,
        "name": trust.name,
        "subject": trust.subject,
        "expiresAt": trust.expires_at,
        "expired": trust.expired,
        "installed": trust.installed,
        "stores": trust.stores,
        "checkAvailable": true,
    })
}

pub fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .unwrap_or_else(|_| "localhost".to_string())
        .trim()
        .to_lowercase()
}

#[derive(Debug)]
struct NoVerifier;

impl ServerCertVerifier for NoVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::ED25519,
        ]
    }
}

/// Used only by the room availability probe, which carries no credentials and
/// must work before a guest has installed the host CA. The normal browser
/// connection continues to use full certificate verification.
pub fn probe_client_config() -> Arc<rustls::ClientConfig> {
    init_crypto();
    let config = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NoVerifier))
        .with_no_client_auth();
    Arc::new(config)
}

pub fn san_preview() -> Vec<String> {
    let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string(), hostname()];
    names.extend(
        crate::networking::enumerate()
            .into_iter()
            .map(|a| a.address),
    );
    names
}

pub fn ipv4_sans() -> Vec<Ipv4Addr> {
    crate::networking::enumerate()
        .into_iter()
        .filter_map(|adapter| adapter.address.parse().ok())
        .collect()
}
