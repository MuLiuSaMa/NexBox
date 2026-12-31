//! 网站加速（参考图吧工具箱 tubatools / Watt Toolkit 的本地反向代理方案）
//!
//! 工作原理：
//! 1. 本地根 CA（P-256 ECDSA，私钥经 Windows DPAPI 按当前用户保护落盘）信任到 CurrentUser\Root。
//! 2. 对所选服务的监听域名签发短期叶子证书（内存缓存），在本机 127.0.0.1 监听 80（301 跳 HTTPS）与 443（TLS）。
//! 3. Hosts 写入受控标记块 `127.0.0.1 <domain>`，把浏览器流量交给本地反向代理。
//! 4. 上游连接绕过 Hosts 中的 127.0.0.1：通过 DoH（阿里/腾讯/Cloudflare）解析公网 IPv4 后直连，
//!    支持自定义 SNI / 上游目的域（ForwardDomainNames）、路径优先级路由、资源重定向（302）、200/403 规则、
//!    User-Agent 模板（${origin}）与按域名并发连接实时流量统计。
//!
//! 安全与兜底：
//! - 上游证书默认做完整链校验，且证书域名需匹配 Host / Forward 目标 / SNI 之一（非全局关闭校验）；
//!   仅 Watt 规则显式标注 IgnoreSSLCertVerification 的 CDN 镜像规则放宽上游链校验（握手签名仍校验）。
//! - 上游仅连接公网 IP，绝不连 127.0.0.1，避免代理自循环；非监听域名一律返回 421，不做开放代理。
//! - 写 Hosts 前先写恢复日志 active.json 并启动监听器；正常停止 / 退出先还原 Hosts 再关监听器。
//!   异常退出（崩溃/强杀）遗留的 Hosts 块会在下次启动时根据恢复日志自动清理并刷新 DNS。

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::Ipv4Addr;
use std::pin::Pin;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http::{HeaderMap, HeaderValue, StatusCode, Uri};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use parking_lot::Mutex as ParkingMutex;
use rcgen::{
    date_time_ymd, BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, SerialNumber, PKCS_ECDSA_P256_SHA256,
};
use rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::{DigitallySignedStruct, RootCertStore, SignatureScheme};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

const BEGIN_MARK: &str = "# NexBox Web Acceleration BEGIN";
const END_MARK: &str = "# NexBox Web Acceleration END";
const ROOT_CN: &str = "NexBox Local Website Accelerator";
const CATALOG_JSON: &str = include_str!("../resources/website_accel/watt-projectgroups.json");

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn run_hidden(cmd: &str, args: &[&str]) -> io::Result<std::process::Output> {
    let mut c = Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c.output()
}

// ─── 目录与恢复日志路径 ───

fn data_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("NexBox")
        .join("WebsiteAcceleration")
}

fn journal_path() -> std::path::PathBuf {
    data_dir().join("active.json")
}

fn hosts_path() -> std::path::PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    std::path::PathBuf::from(root).join("System32").join("drivers").join("etc").join("hosts")
}

// ─── 规则目录 ───

#[derive(Clone, Debug)]
struct AccelRule {
    id: String,
    name: String,
    category: String,
    domains: Vec<String>,
    forward: String,
    sni: String,
    match_patterns: Vec<String>,
    user_agent: String,
    ignore_ssl: bool,
    order: i32,
    proxy_type: i32,
    available: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AccelRuleDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub domains: Vec<String>,
    pub forward: String,
    pub sni: String,
    pub proxy_type: i32,
    pub available: bool,
    pub default_selected: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AccelGroupDto {
    pub category: String,
    pub rules: Vec<AccelRuleDto>,
}

struct Catalog {
    groups: Vec<(String, Vec<Arc<AccelRule>>)>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn is_valid_listen_domain(d: &str) -> bool {
    !d.is_empty()
        && !d.contains('*')
        && !d.contains(':')
        && !d.chars().any(|c| c.is_whitespace())
        && d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && d.contains('.')
}

fn get_catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        let root: serde_json::Value =
            serde_json::from_str(CATALOG_JSON).expect("内嵌网站加速规则 JSON 损坏");
        let arr = root.get("🦓").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let mut groups = Vec::new();
        let mut used_ids = HashSet::new();
        for group in arr {
            let category = group.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut rules = Vec::new();
            fn walk(
                items: &serde_json::Value,
                category: &str,
                rules: &mut Vec<Arc<AccelRule>>,
                used_ids: &mut HashSet<String>,
            ) {
                let Some(items) = items.as_array() else { return };
                for r in items {
                    let text = |k: &str| -> String {
                        r.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
                    };
                    let name = text("Name");
                    let domains: Vec<String> = text("ListenDomainNames")
                        .split(';')
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| is_valid_listen_domain(s))
                        .collect::<Vec<_>>()
                        .into_iter()
                        .fold(Vec::new(), |mut acc, d| {
                            if !acc.contains(&d) {
                                acc.push(d);
                            }
                            acc
                        });
                    let proxy_type = r.get("ProxyType").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    if !domains.is_empty() {
                        let raw_id = text("Id");
                        let base_id = if raw_id.is_empty() {
                            format!("{}::{}", category, name)
                        } else {
                            raw_id
                        };
                        let mut id = base_id.clone();
                        let mut suffix = 1u32;
                        while !used_ids.insert(id.clone()) {
                            suffix += 1;
                            id = format!("{}#{}", base_id, suffix);
                        }
                        let available = proxy_type != 4;
                        let default_selected = available
                            && (category.contains("Steam") || category.eq_ignore_ascii_case("Github"))
                            && !name.contains("解锁")
                            && !name.contains("IPv6");
                        let match_patterns = text("MatchDomainNames")
                            .split(';')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        rules.push(Arc::new(AccelRule {
                            id,
                            name: if name.is_empty() { domains[0].clone() } else { name },
                            category: category.to_string(),
                            domains,
                            forward: text("ForwardDomainNames"),
                            sni: text("FakeServerName"),
                            match_patterns,
                            user_agent: text("FakeUserAgent"),
                            ignore_ssl: r
                                .get("IgnoreSSLCertVerification")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false),
                            order: r.get("Order").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            proxy_type,
                            available,
                        }));
                        // 保留 default_selected 在 DTO 计算处按规则内容推导，避免字段冗余
                        let _ = default_selected;
                    }
                    if let Some(children) = r.get("Items") {
                        walk(children, category, rules, used_ids);
                    }
                }
            }
            walk(group.get("Items").unwrap_or(&serde_json::Value::Null), &category, &mut rules, &mut used_ids);
            if !rules.is_empty() {
                groups.push((category, rules));
            }
        }
        Catalog { groups }
    })
}

fn rule_default_selected(r: &AccelRule) -> bool {
    r.available
        && (r.category.contains("Steam") || r.category.eq_ignore_ascii_case("Github"))
        && !r.name.contains("解锁")
        && !r.name.contains("IPv6")
}

pub fn website_acceleration_get_catalog() -> Vec<AccelGroupDto> {
    get_catalog()
        .groups
        .iter()
        .map(|(cat, rules)| AccelGroupDto {
            category: cat.clone(),
            rules: rules
                .iter()
                .map(|r| AccelRuleDto {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    category: r.category.clone(),
                    domains: r.domains.clone(),
                    forward: r.forward.clone(),
                    sni: r.sni.clone(),
                    proxy_type: r.proxy_type,
                    available: r.available,
                    default_selected: rule_default_selected(r),
                })
                .collect(),
        })
        .collect()
}

pub fn website_acceleration_is_admin() -> bool {
    crate::optimization::is_admin()
}

// ─── Hosts 管理（只动标记块，块外字节逐字节保留） ───

fn remove_owned_block(input: &[u8]) -> Result<Vec<u8>, String> {
    let needle = BEGIN_MARK.as_bytes();
    let Some(start) = input.windows(needle.len()).position(|w| w == needle) else {
        return Ok(input.to_vec());
    };
    let rest = &input[start + needle.len()..];
    let Some(tail_rel) = rest.windows(END_MARK.len()).position(|w| w == END_MARK.as_bytes()) else {
        return Err("Hosts 文件中加速器的起止标记不完整，请先手动检查 Hosts 后重试。".to_string());
    };
    let mut end = start + needle.len() + tail_rel + END_MARK.len();
    if end < input.len() && input[end] == b'\r' {
        end += 1;
    }
    if end < input.len() && input[end] == b'\n' {
        end += 1;
    }
    let mut out = Vec::with_capacity(input.len() - (end - start));
    out.extend_from_slice(&input[..start]);
    out.extend_from_slice(&input[end..]);
    Ok(out)
}

#[cfg(windows)]
fn flush_dns() {
    #[link(name = "dnsapi")]
    unsafe extern "system" {
        fn DnsFlushResolverCache() -> i32;
    }
    unsafe {
        DnsFlushResolverCache();
    }
}

#[cfg(not(windows))]
fn flush_dns() {}

fn write_hosts(domains: &HashSet<String>) -> Result<(), String> {
    let path = hosts_path();
    let original = std::fs::read(&path).map_err(|e| format!("读取 Hosts 失败：{}", e))?;
    let clean = remove_owned_block(&original)?;
    let mut sorted: Vec<&String> = domains.iter().collect();
    sorted.sort();
    let mut append = format!("\r\n{}\r\n", BEGIN_MARK);
    for d in sorted {
        append.push_str(&format!("127.0.0.1 {}\r\n", d));
    }
    append.push_str(&format!("{}\r\n", END_MARK));
    let mut all = clean;
    all.extend_from_slice(append.as_bytes());
    std::fs::write(&path, all).map_err(|e| format!("写入 Hosts 失败：{}", e))?;
    flush_dns();
    Ok(())
}

fn recover_hosts_sync() {
    static LOCK: StdMutex<()> = StdMutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let journal = journal_path();
    let has_block = std::fs::read(hosts_path())
        .map(|b| b.windows(BEGIN_MARK.len()).any(|w| w == BEGIN_MARK.as_bytes()))
        .unwrap_or(false);
    if !journal.exists() && !has_block {
        return;
    }
    match std::fs::read(hosts_path()) {
        Ok(bytes) => match remove_owned_block(&bytes) {
            Ok(clean) => {
                if clean != bytes {
                    match std::fs::write(hosts_path(), clean) {
                        Ok(()) => {
                            flush_dns();
                            log::info!("[网站加速] 已还原 Hosts 中的加速标记块");
                        }
                        Err(e) => log::warn!("[网站加速] 还原 Hosts 写入失败: {}", e),
                    }
                } else {
                    flush_dns();
                }
            }
            Err(e) => log::warn!("[网站加速] 清理 Hosts 标记块跳过: {}", e),
        },
        Err(e) => log::warn!("[网站加速] 读取 Hosts 失败: {}", e),
    }
    let _ = std::fs::remove_file(journal);
}

/// 应用启动时后台调用：清理上次异常退出遗留的 Hosts 重定向。
pub fn init_recover() {
    std::thread::spawn(recover_hosts_sync);
}

/// 应用退出时同步调用：先还原 Hosts，再中止本地监听器任务。
pub fn shutdown() {
    recover_hosts_sync();
    let runtime = runtime_slot().lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rt) = runtime {
        let handles = rt.handles.lock().unwrap_or_else(|e| e.into_inner());
        for h in handles.iter() {
            h.abort();
        }
        rt.traffic.sample();
        *last_status_text().lock().unwrap_or_else(|e| e.into_inner()) =
            "加速已停止（程序退出）".to_string();
    }
}

// ─── 根证书与 DPAPI ───

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        input: *const DataBlob,
        desc: *const u16,
        entropy: *const core::ffi::c_void,
        reserved: *const core::ffi::c_void,
        prompt: *const core::ffi::c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const DataBlob,
        desc: *mut *mut u16,
        entropy: *const core::ffi::c_void,
        reserved: *const core::ffi::c_void,
        prompt: *const core::ffi::c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

fn dpapi_transform(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    let mut input = DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_ptr() as *mut u8,
    };
    let mut output = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &mut input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &mut input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err("无法访问证书密钥（DPAPI 加解密失败）".to_string());
    }
    let result = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(output.pb_data as *mut core::ffi::c_void);
    }
    Ok(result)
}

#[derive(Serialize, Deserialize)]
struct RootMeta {
    serial_hex: String,
}

struct RootAuthority {
    key_pair: KeyPair,
    cert: Certificate,
    /// 已安装到系统根存储的根证书 DER；跨启动保持字节不变，保证 thumbprint 稳定。
    der: Vec<u8>,
}

fn build_root_params(meta: &RootMeta) -> CertificateParams {
    let mut params = CertificateParams::default();
    params.distinguished_name = DistinguishedName::new();
    params.distinguished_name.push(DnType::CommonName, ROOT_CN);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    // 固定有效期与序列号：同私钥重签时除 ECDSA 签名字节外其余字段一致，证书本体以落盘 DER 为准复用。
    params.not_before = date_time_ymd(2025, 1, 1);
    params.not_after = date_time_ymd(2035, 1, 1);
    let serial = hex::decode(&meta.serial_hex).unwrap_or_else(|_| vec![1, 2, 3, 4]);
    params.serial_number = Some(SerialNumber::from_slice(&serial));
    params
}

fn ensure_root() -> Result<RootAuthority, String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建证书目录失败：{}", e))?;
    let meta_path = dir.join("root-meta.json");
    let key_path = dir.join("root-key.dpapi");
    let cert_path = dir.join("root-cert.cer");

    if meta_path.exists() && key_path.exists() {
        if let Ok(meta_str) = std::fs::read_to_string(&meta_path) {
            if let Ok(meta) = serde_json::from_str::<RootMeta>(&meta_str) {
                if let Ok(protected) = std::fs::read(&key_path) {
                    if let Ok(raw) = dpapi_transform(&protected, false) {
                        if let Ok(kp) = KeyPair::from_pkcs8_der_and_sign_algo(
                            &rustls::pki_types::PrivatePkcs8KeyDer::from(raw.as_slice()),
                            &PKCS_ECDSA_P256_SHA256,
                        ) {
                            let params = build_root_params(&meta);
                            if let Ok(cert) = params.self_signed(&kp) {
                                // rcgen 的 ECDSA 签名使用随机数，每次 self_signed 生成的 DER 签名字节都不同，
                                // 不能拿它当可复用证书；根证书必须沿用首次落盘的 DER，否则 thumbprint 每启动变化，
                                // 会反复触发系统安装确认并在根存储里堆积重复证书。
                                let der = match std::fs::read(&cert_path) {
                                    Ok(persisted) if !persisted.is_empty() => persisted,
                                    _ => {
                                        let fresh = cert.der().as_ref().to_vec();
                                        let _ = std::fs::write(&cert_path, &fresh);
                                        fresh
                                    }
                                };
                                return Ok(RootAuthority { key_pair: kp, cert, der });
                            }
                        }
                    }
                }
            }
        }
    }

    let mut serial_bytes = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut serial_bytes);
    let meta = RootMeta { serial_hex: hex::encode(serial_bytes) };
    let params = build_root_params(&meta);
    let key_pair = KeyPair::generate().map_err(|e| format!("生成根证书密钥失败：{}", e))?;
    let cert = params.self_signed(&key_pair).map_err(|e| format!("签发根证书失败：{}", e))?;
    let protected = dpapi_transform(&key_pair.serialize_der(), true)?;
    std::fs::write(&key_path, protected).map_err(|e| format!("保存根密钥失败：{}", e))?;
    std::fs::write(
        &meta_path,
        serde_json::to_string(&meta).unwrap_or_default(),
    )
    .map_err(|e| format!("保存根证书元数据失败：{}", e))?;
    let der = cert.der().as_ref().to_vec();
    std::fs::write(&cert_path, &der).map_err(|e| format!("保存根证书失败：{}", e))?;
    Ok(RootAuthority { key_pair, cert, der })
}

fn cert_thumbprint_hex(der: &[u8]) -> String {
    let digest = Sha1::digest(der);
    digest.iter().map(|b| format!("{:02X}", b)).collect()
}

fn load_trusted_thumbprints() -> Vec<String> {
    std::fs::read_to_string(data_dir().join("thumbprints.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_trusted_thumbprints(list: &[String]) {
    let _ = std::fs::write(
        data_dir().join("thumbprints.json"),
        serde_json::to_string(list).unwrap_or_default(),
    );
}

fn ensure_root_trusted(der: &[u8]) -> Result<String, String> {
    let thumbprint = cert_thumbprint_hex(der);
    // certutil 查询时接受带或不带 0x 的指纹；用纯 hex 更兼容
    let query = run_hidden("certutil", &["-user", "-store", "Root", &thumbprint])
        .map_err(|e| format!("调用 certutil 失败：{}", e))?;
    if !query.status.success() {
        let cert_file = data_dir().join("root-cert.cer");
        std::fs::write(&cert_file, der).map_err(|e| format!("导出根证书失败：{}", e))?;
        let file_str = cert_file.to_string_lossy().to_string();
        let add = run_hidden("certutil", &["-user", "-addstore", "-f", "Root", &file_str])
            .map_err(|e| format!("安装根证书失败：{}", e))?;
        if !add.status.success() {
            let stderr = String::from_utf8_lossy(&add.stderr);
            let stdout = String::from_utf8_lossy(&add.stdout);
            return Err(format!(
                "证书信任未完成（需在当前用户根证书存储中信任本机加速证书，请在系统安全弹窗点击「是」）。详情：{} {}",
                stderr.trim(),
                stdout.trim()
            ));
        }
    }
    // 清理旧版本因根证书每次重签而堆积的重复根证书，只保留当前有效的一张
    let known = load_trusted_thumbprints();
    for tp in known.iter().filter(|tp| tp.as_str() != thumbprint.as_str()) {
        if tp.len() == 40 && tp.chars().all(|c| c.is_ascii_hexdigit()) {
            let _ = run_hidden("certutil", &["-user", "-delstore", "Root", tp]);
        }
    }
    save_trusted_thumbprints(&[thumbprint.clone()]);
    Ok(thumbprint)
}

// ─── 本地动态叶子证书签发（SNI 匹配） ───

struct DynamicCertResolver {
    domains: Arc<HashSet<String>>,
    root: Arc<RootAuthority>,
    cache: ParkingMutex<HashMap<String, Arc<rustls::sign::CertifiedKey>>>,
}

impl std::fmt::Debug for DynamicCertResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DynamicCertResolver").finish()
    }
}

impl ResolvesServerCert for DynamicCertResolver {
    fn resolve(&self, client_hello: ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        let server_name = client_hello.server_name()?.to_ascii_lowercase();
        if !self.domains.contains(&server_name) {
            return None;
        }
        if let Some(hit) = self.cache.lock().get(&server_name) {
            return Some(hit.clone());
        }
        let cert_key = (|| -> Option<Arc<rustls::sign::CertifiedKey>> {
            let mut params = CertificateParams::new(vec![server_name.clone()]).ok()?;
            params.distinguished_name = DistinguishedName::new();
            params.distinguished_name.push(DnType::CommonName, &server_name);
            params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
            // 与图吧一致签发短期（7 天）叶子证书，避免浏览器对超长有效期服务端证书的策略限制
            let now = time::OffsetDateTime::now_utc();
            params.not_before = now - time::Duration::hours(1);
            params.not_after = now + time::Duration::days(7);
            let kp = KeyPair::generate().ok()?;
            let leaf = params.signed_by(&kp, &self.root.cert, &self.root.key_pair).ok()?;
            let key_der: PrivateKeyDer<'static> =
                rustls::pki_types::PrivatePkcs8KeyDer::from(kp.serialize_der()).into();
            let signer = rustls::crypto::ring::sign::any_supported_type(&key_der).ok()?;
            Some(Arc::new(rustls::sign::CertifiedKey::new(
                vec![leaf.der().clone()],
                signer,
            )))
        })();
        if let Some(ck) = &cert_key {
            self.cache.lock().insert(server_name, ck.clone());
        }
        cert_key
    }
}

// ─── 上游证书校验器 ───

#[derive(Debug)]
struct UpstreamVerifier {
    inner: Arc<WebPkiServerVerifier>,
    candidate_names: Vec<String>,
    ignore_ssl: bool,
}

impl ServerCertVerifier for UpstreamVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if self.ignore_ssl {
            return Ok(ServerCertVerified::assertion());
        }
        let mut last_err = None;
        for name in &self.candidate_names {
            if let Ok(sn) = ServerName::try_from(name.clone()) {
                match self
                    .inner
                    .verify_server_cert(end_entity, intermediates, &sn, ocsp_response, now)
                {
                    Ok(_) => return Ok(ServerCertVerified::assertion()),
                    Err(e) => last_err = Some(e),
                }
            }
        }
        Err(last_err.unwrap_or(rustls::Error::InvalidCertificate(
            rustls::CertificateError::NotValidForName,
        )))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

// ─── 路由匹配（复刻 tubatools 的优先级 + 通配符规则） ───

/// Windows FileSystemName.MatchesSimpleExpression 语义（* 任意串，? 单字符）
fn wildcard_match(pattern: &str, text: &str, ignore_case: bool) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let eq = |a: char, b: char| -> bool {
        if ignore_case { a.eq_ignore_ascii_case(&b) } else { a == b }
    };
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || eq(p[pi], t[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = pi;
            star_t = ti;
            pi += 1;
        } else if star_p != usize::MAX {
            star_t += 1;
            ti = star_t;
            pi = star_p + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn non_wildcard_len(s: &str) -> i32 {
    s.chars().filter(|c| *c != '*' && *c != '?').count() as i32
}

fn rule_match_specificity(rule: &AccelRule, host: &str, path: &str) -> i32 {
    if rule.match_patterns.is_empty() {
        return 0;
    }
    let mut best = -1;
    for pattern in &rule.match_patterns {
        if let Some(scheme) = pattern.find("://") {
            let rest = &pattern[scheme + 3..];
            let (domain, url_path) = match rest.find('/') {
                Some(slash) => (&rest[..slash], &rest[slash..]),
                None => (rest, "/"),
            };
            let sub_pattern = format!("{}/*", url_path.trim_end_matches('/'));
            let path_match = wildcard_match(url_path, path, false)
                || (!url_path.ends_with('*') && wildcard_match(&sub_pattern, path, false));
            if wildcard_match(domain, host, true) && path_match {
                best = best.max(1 + non_wildcard_len(url_path));
            }
        } else if wildcard_match(pattern, host, true)
            || (pattern.starts_with("*.") && host.eq_ignore_ascii_case(&pattern[2..]))
        {
            // `*.example.com` 同时覆盖根域 example.com（路由回退匹配）
            best = best.max(0);
        } else if pattern.contains('/') {
            let full = format!("{}{}", host, path);
            if wildcard_match(pattern, &full, false) {
                best = best.max(1 + non_wildcard_len(pattern));
            }
        }
    }
    best
}

fn select_route(rules: &[Arc<AccelRule>], host: &str, path: &str) -> Option<Arc<AccelRule>> {
    rules
        .iter()
        .filter(|r| {
            r.available
                && r.domains.iter().any(|d| d.eq_ignore_ascii_case(host))
        })
        .filter_map(|r| {
            let spec = rule_match_specificity(r, host, path);
            if spec >= 0 {
                Some((r.clone(), spec))
            } else {
                None
            }
        })
        .min_by(|(ra, sa), (rb, sb)| {
            sb.cmp(sa)
                .then(ra.order.cmp(&rb.order))
                .then(ra.id.cmp(&rb.id))
        })
        .map(|(r, _)| r)
}

// ─── 流量统计 ───

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TrafficPoint {
    pub time_ms: u64,
    pub upload_rate: f64,
    pub download_rate: f64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionDto {
    pub id: u64,
    pub host: String,
    pub endpoint: String,
    pub upload: u64,
    pub download: u64,
}

struct ConnStat {
    id: u64,
    host: String,
    endpoint: String,
    up: AtomicU64,
    down: AtomicU64,
}

struct TrafficState {
    started_ms: u64,
    up: AtomicU64,
    down: AtomicU64,
    requests: AtomicU64,
    failures: AtomicU64,
    next_conn_id: AtomicU64,
    conns: ParkingMutex<HashMap<u64, Arc<ConnStat>>>,
    inner: StdMutex<TrafficInner>,
}

struct TrafficInner {
    prev_up: u64,
    prev_down: u64,
    last_sample: Instant,
    up_rate: f64,
    down_rate: f64,
    history: Vec<TrafficPoint>,
}

impl TrafficState {
    fn new() -> Self {
        Self {
            started_ms: now_ms(),
            up: AtomicU64::new(0),
            down: AtomicU64::new(0),
            requests: AtomicU64::new(0),
            failures: AtomicU64::new(0),
            next_conn_id: AtomicU64::new(0),
            conns: ParkingMutex::new(HashMap::new()),
            inner: StdMutex::new(TrafficInner {
                prev_up: 0,
                prev_down: 0,
                last_sample: Instant::now(),
                up_rate: 0.0,
                down_rate: 0.0,
                history: Vec::new(),
            }),
        }
    }

    fn sample(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let secs = inner.last_sample.elapsed().as_secs_f64();
        if secs <= 0.2 {
            return;
        }
        let up = self.up.load(Ordering::Relaxed);
        let down = self.down.load(Ordering::Relaxed);
        let up_rate = (up.saturating_sub(inner.prev_up)) as f64 / secs;
        let down_rate = (down.saturating_sub(inner.prev_down)) as f64 / secs;
        inner.up_rate = up_rate;
        inner.down_rate = down_rate;
        inner.prev_up = up;
        inner.prev_down = down;
        inner.last_sample = Instant::now();
        inner.history.push(TrafficPoint {
            time_ms: now_ms(),
            upload_rate: up_rate,
            download_rate: down_rate,
        });
        while inner.history.len() > 60 {
            inner.history.remove(0);
        }
    }

    fn register_conn(&self, host: &str, endpoint: &str) -> Arc<ConnStat> {
        let id = self.next_conn_id.fetch_add(1, Ordering::Relaxed) + 1;
        let stat = Arc::new(ConnStat {
            id,
            host: host.to_string(),
            endpoint: endpoint.to_string(),
            up: AtomicU64::new(0),
            down: AtomicU64::new(0),
        });
        self.conns.lock().insert(id, stat.clone());
        stat
    }

    fn remove_conn(&self, id: u64) {
        self.conns.lock().remove(&id);
    }
}

struct MeteredStream<S> {
    inner: S,
    conn: Arc<ConnStat>,
    traffic: Arc<TrafficState>,
}

impl<S> Drop for MeteredStream<S> {
    fn drop(&mut self) {
        self.traffic.remove_conn(self.conn.id);
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for MeteredStream<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let me = self.get_mut();
        match Pin::new(&mut me.inner).poll_read(cx, buf) {
            Poll::Ready(Ok(())) => {
                let n = buf.filled().len() - before;
                me.traffic.down.fetch_add(n as u64, Ordering::Relaxed);
                me.conn.down.fetch_add(n as u64, Ordering::Relaxed);
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for MeteredStream<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let me = self.get_mut();
        match Pin::new(&mut me.inner).poll_write(cx, buf) {
            Poll::Ready(Ok(n)) => {
                me.traffic.up.fetch_add(n as u64, Ordering::Relaxed);
                me.conn.up.fetch_add(n as u64, Ordering::Relaxed);
                Poll::Ready(Ok(n))
            }
            other => other,
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

// ─── 代理运行状态 ───

struct AccelRuntime {
    domains: Arc<HashSet<String>>,
    rules: Vec<Arc<AccelRule>>,
    fallbacks: HashMap<String, Arc<AccelRule>>,
    traffic: Arc<TrafficState>,
    last_failure: StdMutex<String>,
    handles: StdMutex<Vec<tokio::task::JoinHandle<()>>>,
    doh_client: reqwest::Client,
    dns_cache: ParkingMutex<HashMap<String, (Instant, Vec<Ipv4Addr>)>>,
    webpki_verifier: Arc<WebPkiServerVerifier>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AccelStatusDto {
    pub running: bool,
    pub status_text: String,
    pub active_rule_ids: Vec<String>,
    pub domain_count: usize,
    pub started_ms: u64,
    pub upload_total: u64,
    pub download_total: u64,
    pub upload_rate: f64,
    pub download_rate: f64,
    pub active_connections: usize,
    pub request_count: u64,
    pub failure_count: u64,
    pub last_failure: String,
    pub history: Vec<TrafficPoint>,
    pub connections: Vec<ConnectionDto>,
}

static RUNTIME: OnceLock<StdMutex<Option<Arc<AccelRuntime>>>> = OnceLock::new();
static START_GATE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static LAST_STATUS_TEXT: OnceLock<StdMutex<String>> = OnceLock::new();

fn runtime_slot() -> &'static StdMutex<Option<Arc<AccelRuntime>>> {
    RUNTIME.get_or_init(|| StdMutex::new(None))
}

fn start_gate() -> &'static tokio::sync::Mutex<()> {
    START_GATE.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn last_status_text() -> &'static StdMutex<String> {
    LAST_STATUS_TEXT.get_or_init(|| StdMutex::new("加速未开启".to_string()))
}

fn is_public_ipv4(ip: &Ipv4Addr) -> bool {
    let o = ip.octets();
    !matches!(o[0], 0 | 10 | 127)
        && !(o[0] == 172 && (16..=31).contains(&o[1]))
        && !(o[0] == 192 && o[1] == 168)
        && !(o[0] == 169 && o[1] == 254)
        && o[0] < 224
}

async fn resolve_public_ips(rt: &AccelRuntime, host: &str) -> Result<Vec<Ipv4Addr>, String> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok(if is_public_ipv4(&ip) { vec![ip] } else { Vec::new() });
    }
    {
        let cache = rt.dns_cache.lock();
        if let Some((exp, ips)) = cache.get(host) {
            if *exp > Instant::now() {
                return Ok(ips.clone());
            }
        }
    }

    for server in [
        "https://dns.alidns.com/resolve",
        "https://doh.pub/dns-query",
        "https://cloudflare-dns.com/dns-query",
    ] {
        let url = format!("{}?name={}&type=A", server, urlencoding::encode(host));
        let req = rt
            .doh_client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/dns-json");
        if let Ok(resp) = req.send().await {
            if let Ok(body) = resp.bytes().await {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&body) {
                    if let Some(answers) = json.get("Answer").and_then(|a| a.as_array()) {
                        let ips: Vec<Ipv4Addr> = answers
                            .iter()
                            .filter(|a| a.get("type").and_then(|t| t.as_u64()) == Some(1))
                            .filter_map(|a| a.get("data").and_then(|d| d.as_str()))
                            .filter_map(|ip| ip.parse::<Ipv4Addr>().ok())
                            .filter(is_public_ipv4)
                            .collect();
                        if !ips.is_empty() {
                            rt.dns_cache.lock().insert(
                                host.to_string(),
                                (Instant::now() + Duration::from_secs(180), ips.clone()),
                            );
                            return Ok(ips);
                        }
                    }
                }
            }
        }
    }

    // 兜底系统 DNS：必须过滤掉公网以外的地址（Hosts 中的 127.0.0.1 绝不能连，否则死循环）
    if let Ok(addrs) = tokio::net::lookup_host((host, 443)).await {
        let ips: Vec<Ipv4Addr> = addrs
            .filter_map(|s| match s.ip() {
                std::net::IpAddr::V4(v4) if is_public_ipv4(&v4) => Some(v4),
                _ => None,
            })
            .collect();
        if !ips.is_empty() {
            return Ok(ips);
        }
    }
    Err(format!("安全 DNS 解析失败：{}", host))
}

struct UpstreamCandidate {
    destination: String,
    ip: Ipv4Addr,
    sni: String,
}

impl UpstreamCandidate {
    fn desc(&self) -> String {
        format!("{} ({}) @ {}", self.destination, self.sni, self.ip)
    }
}

/// 按「目标域 → 解析 IP → SNI」顺序惰性产出候选上游，供建连阶段与转发失败重试共用。
struct UpstreamCandidates {
    destinations: Vec<String>,
    dest_idx: usize,
    queue: VecDeque<UpstreamCandidate>,
    last_err: String,
}

impl UpstreamCandidates {
    fn new(host: &str, rule: &AccelRule) -> Self {
        let mut destinations: Vec<String> = rule
            .forward
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !destinations.iter().any(|d| d.eq_ignore_ascii_case(host)) {
            destinations.push(host.to_string());
        }
        destinations.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Self {
            destinations,
            dest_idx: 0,
            queue: VecDeque::new(),
            last_err: String::from("无可用上游地址"),
        }
    }

    async fn next(&mut self, rt: &AccelRuntime, host: &str, rule: &AccelRule) -> Option<UpstreamCandidate> {
        loop {
            if let Some(cand) = self.queue.pop_front() {
                return Some(cand);
            }
            let dest = self.destinations.get(self.dest_idx)?.clone();
            self.dest_idx += 1;
            let ips = match resolve_public_ips(rt, &dest).await {
                Ok(ips) if !ips.is_empty() => ips,
                Ok(_) => {
                    self.last_err = format!("{} 未解析到公网 IPv4", dest);
                    continue;
                }
                Err(e) => {
                    self.last_err = e;
                    continue;
                }
            };
            for ip in ips {
                let primary_sni = if dest.eq_ignore_ascii_case(host) {
                    host.to_string()
                } else if rule.sni.eq_ignore_ascii_case("@domain") || rule.sni.is_empty() {
                    host.to_string()
                } else {
                    rule.sni.clone()
                };
                let mut sni_list = Vec::new();
                for s in [primary_sni, ip.to_string(), dest.clone(), host.to_string()] {
                    if !s.trim().is_empty() && !sni_list.contains(&s) {
                        sni_list.push(s);
                    }
                }
                for sni in sni_list {
                    self.queue.push_back(UpstreamCandidate {
                        destination: dest.clone(),
                        ip,
                        sni,
                    });
                }
            }
        }
    }
}

async fn connect_candidate(
    rt: &AccelRuntime,
    host: &str,
    rule: &AccelRule,
    cand: &UpstreamCandidate,
) -> Result<MeteredStream<tokio_rustls::client::TlsStream<TcpStream>>, String> {
    let ip = cand.ip;
    let tcp = match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect((ip, 443))).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => return Err(format!("TCP 连接 {} 失败: {}", ip, e)),
        Err(_) => return Err(format!("连接 {} 超时", ip)),
    };
    let _ = tcp.set_nodelay(true);

    let mut names = vec![cand.sni.clone(), cand.destination.clone(), host.to_string()];
    names.retain(|n| !n.trim().is_empty());
    names.dedup();
    let verifier = UpstreamVerifier {
        inner: rt.webpki_verifier.clone(),
        candidate_names: names,
        ignore_ssl: rule.ignore_ssl,
    };
    let mut cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("TLS 版本配置错误: {}", e))?
    .dangerous()
    .with_custom_certificate_verifier(Arc::new(verifier))
    .with_no_client_auth();
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];

    let server_name = match ServerName::try_from(cand.sni.clone()) {
        Ok(sn) => sn,
        Err(_) => return Err(format!("无效的上游 SNI: {}", cand.sni)),
    };
    let connector = TlsConnector::from(Arc::new(cfg));
    match tokio::time::timeout(Duration::from_secs(6), connector.connect(server_name, tcp)).await {
        Ok(Ok(tls)) => {
            let conn = rt.traffic.register_conn(host, &format!("{}:443", ip));
            Ok(MeteredStream {
                inner: tls,
                conn,
                traffic: rt.traffic.clone(),
            })
        }
        Ok(Err(e)) => Err(format!("TLS 握手失败 ({} / {}): {}", ip, cand.sni, e)),
        Err(_) => Err(format!("TLS 握手超时 ({} / {})", ip, cand.sni)),
    }
}

enum OpenFail {
    Connect(String),
    Handshake,
}

/// hyper 的 Display 只有 "connection error" 这类分类名，把底层 cause 链一并展开才可定位。
fn hyper_error_detail(e: &hyper::Error) -> String {
    let mut out = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(cause) = src {
        let msg = cause.to_string();
        if !msg.is_empty() && !out.contains(&msg) {
            out.push_str(": ");
            out.push_str(&msg);
        }
        src = std::error::Error::source(cause);
    }
    out
}

/// 未收到有效响应头前连接就被关闭/重置/返回非法响应，换候选上游重试才有意义；下游取消或无请求体错误不重试。
fn is_connection_level_error(e: &hyper::Error) -> bool {
    e.is_closed()
        || e.is_incomplete_message()
        || e.is_canceled()
        || e.is_parse()
        || std::error::Error::source(e).is_some_and(|s| s.downcast_ref::<io::Error>().is_some())
}

// ─── HTTP 请求处理与反向代理转发 ───

type BoxErr = Box<dyn std::error::Error + Send + Sync>;
type ProxyBody = http_body_util::combinators::BoxBody<Bytes, BoxErr>;

fn empty_body() -> ProxyBody {
    Full::new(Bytes::new())
        .map_err(|never| -> BoxErr { match never {} })
        .boxed()
}

fn text_response(code: StatusCode, text: &str) -> http::Response<ProxyBody> {
    let body: ProxyBody = Full::new(Bytes::from(text.to_string()))
        .map_err(|never| -> BoxErr { match never {} })
        .boxed();
    http::Response::builder()
        .status(code)
        .header("Content-Type", "text/plain; charset=utf-8")
        .body(body)
        .unwrap_or_else(|_| http::Response::new(empty_body()))
}

fn redirect_response(location: &str) -> http::Response<ProxyBody> {
    let mut builder = http::Response::builder()
        .status(StatusCode::FOUND)
        .header("Cache-Control", "no-store");
    if let Ok(val) = HeaderValue::from_str(location) {
        builder = builder.header("Location", val);
    }
    builder
        .body(empty_body())
        .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "Invalid redirect"))
}

fn is_hop_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
    )
}

fn clean_hop_headers(headers: &mut HeaderMap, is_request: bool) {
    let mut named = Vec::new();
    if let Some(conn_vals) = headers.get("connection") {
        if let Ok(s) = conn_vals.to_str() {
            for tok in s.split(',') {
                let t = tok.trim().to_ascii_lowercase();
                if !t.is_empty() {
                    named.push(t);
                }
            }
        }
    }
    let mut filtered = HeaderMap::with_capacity(headers.len());
    for (k, v) in headers.iter() {
        let ks = k.as_str().to_ascii_lowercase();
        if is_hop_header(&ks) || named.contains(&ks) {
            continue;
        }
        if is_request
            && matches!(
                ks.as_str(),
                "x-forwarded-for" | "x-forwarded-host" | "x-forwarded-proto" | "x-forwarded-prefix"
            )
        {
            continue;
        }
        filtered.append(k.clone(), v.clone());
    }
    *headers = filtered;
    // 响应/请求透传长度不变，去掉 transfer-encoding 让 hyper 根据 body size_hint 重新分帧
    headers.remove("transfer-encoding");
}

fn extract_host(req: &http::Request<Incoming>) -> String {
    let raw = req
        .headers()
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_string()))
        .unwrap_or_default();
    // 去掉可能的端口号（非 IPv6 字面量场景）
    let h = if raw.starts_with('[') {
        raw.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        raw.split(':').next().unwrap_or("")
    };
    h.trim().to_ascii_lowercase()
}

fn path_and_query(req_uri: &Uri) -> String {
    req_uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".to_string())
}

fn first_forward(forward: &str) -> Option<String> {
    forward
        .split(';')
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
}

async fn handle_plain_request(
    req: http::Request<Incoming>,
    rt: Arc<AccelRuntime>,
) -> Result<http::Response<ProxyBody>, std::convert::Infallible> {
    let host = extract_host(&req);
    if host.is_empty() || !rt.domains.contains(&host) {
        return Ok(text_response(StatusCode::MISDIRECTED_REQUEST, "Misdirected Request"));
    }
    rt.traffic.requests.fetch_add(1, Ordering::Relaxed);
    Ok(redirect_response(&format!(
        "https://{}{}",
        host,
        path_and_query(req.uri())
    )))
}

async fn handle_tls_request(
    mut req: http::Request<Incoming>,
    rt: Arc<AccelRuntime>,
) -> Result<http::Response<ProxyBody>, std::convert::Infallible> {
    let host = extract_host(&req);
    if host.is_empty() || !rt.domains.contains(&host) {
        return Ok(text_response(StatusCode::MISDIRECTED_REQUEST, "Misdirected Request"));
    }
    rt.traffic.requests.fetch_add(1, Ordering::Relaxed);

    let path = req.uri().path().to_string();
    let pq = path_and_query(req.uri());
    let route = select_route(&rt.rules, &host, &path)
        .or_else(|| rt.fallbacks.get(&host).cloned());
    let Some(rule) = route else {
        return Ok(text_response(StatusCode::MISDIRECTED_REQUEST, "Misdirected Request"));
    };

    match rule.proxy_type {
        2 => return Ok(text_response(StatusCode::OK, "")),
        3 => return Ok(text_response(StatusCode::FORBIDDEN, "")),
        1 => {
            if let Some(fwd) = first_forward(&rule.forward) {
                let url = format!("https://{}{}", fwd, pq);
                return Ok(redirect_response(&url));
            }
        }
        _ => {}
    }

    // 本地反向代理主流程（HTTP/1.1 流式转发，不缓冲整文件）
    // WebSocket / Upgrade 隧道支持（如 Twitch IRC wss 等）：预先取出 OnUpgrade 句柄，保留升级头
    let is_upgrade = req.headers().contains_key("upgrade");
    let mut down_upgrade = if is_upgrade {
        Some(hyper::upgrade::on(&mut req))
    } else {
        None
    };
    // 仅无请求体的 GET/HEAD 可在转发阶段连接级失败后切换候选上游重试（Incoming 请求体不可重放）
    let content_length_zero = req
        .headers()
        .get(http::header::CONTENT_LENGTH)
        .map(|v| v.to_str().map(|s| s.trim() == "0").unwrap_or(false))
        .unwrap_or(true);
    let bodyless = (req.method() == http::Method::GET || req.method() == http::Method::HEAD)
        && content_length_zero
        && !req.headers().contains_key(http::header::TRANSFER_ENCODING);

    let (mut parts, body) = req.into_parts();
    let original_ua = parts
        .headers
        .get("User-Agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let upgrade_header_val = if is_upgrade {
        parts.headers.get("upgrade").cloned()
    } else {
        None
    };
    clean_hop_headers(&mut parts.headers, true);
    if is_upgrade {
        if let Some(uval) = upgrade_header_val.as_ref() {
            parts.headers.insert("upgrade", uval.clone());
            parts.headers.insert("connection", HeaderValue::from_static("upgrade"));
        }
    }
    if let Ok(hv) = HeaderValue::from_str(&host) {
        parts.headers.insert(http::header::HOST, hv);
    }
    if !rule.user_agent.trim().is_empty() {
        let ua = rule.user_agent.replace("${origin}", &original_ua);
        if let Ok(hv) = HeaderValue::from_str(&ua) {
            parts.headers.insert(http::header::USER_AGENT, hv);
        }
    }
    parts.uri = pq.parse::<Uri>().unwrap_or_else(|_| Uri::from_static("/"));
    parts.version = http::Version::HTTP_11;

    let mut body_opt = if bodyless {
        None
    } else {
        Some(body.map_err(|e| -> BoxErr { Box::new(e) }).boxed())
    };
    let mut candidates = UpstreamCandidates::new(&host, &rule);
    let mut last_open_fail = OpenFail::Connect(String::new());
    let mut forward_retries = 3u32;

    loop {
        // 建立上游 HTTP/1.1 连接；TCP/TLS/HTTP 握手失败自动尝试下一个候选
        let (mut sender, cand) = loop {
            let next_cand = candidates.next(&rt, &host, &rule).await;
            let Some(cand) = next_cand else {
                rt.traffic.failures.fetch_add(1, Ordering::Relaxed);
                let (failure_text, body_text) = match &last_open_fail {
                    OpenFail::Handshake => (
                        format!("{} · 上游 HTTP 连接握手失败", host),
                        "Bad Gateway: upstream handshake failed",
                    ),
                    OpenFail::Connect(detail) => {
                        let detail = if detail.is_empty() { &candidates.last_err } else { detail };
                        (
                            format!("{} · 上游连接失败 · {}", host, detail),
                            "Bad Gateway: upstream connect failed",
                        )
                    }
                };
                *rt.last_failure.lock().unwrap_or_else(|e| e.into_inner()) = failure_text;
                return Ok(text_response(StatusCode::BAD_GATEWAY, body_text));
            };
            let tls = match connect_candidate(&rt, &host, &rule, &cand).await {
                Ok(t) => t,
                Err(e) => {
                    last_open_fail = OpenFail::Connect(e);
                    continue;
                }
            };
            let handshake_res = tokio::time::timeout(
                Duration::from_secs(10),
                hyper::client::conn::http1::handshake::<_, ProxyBody>(TokioIo::new(tls)),
            )
            .await;
            match handshake_res {
                Ok(Ok((sender, conn))) => {
                    tokio::spawn(async move {
                        let _ = conn.with_upgrades().await;
                    });
                    break (sender, cand);
                }
                _ => last_open_fail = OpenFail::Handshake,
            }
        };

        let out_req = match body_opt.take() {
            Some(body) => http::Request::from_parts(parts.clone(), body),
            None => http::Request::from_parts(parts.clone(), empty_body()),
        };
        let send_res = tokio::time::timeout(Duration::from_secs(120), sender.send_request(out_req)).await;
        match send_res {
            Ok(Ok(mut res)) => {
                // 101 Switching Protocols：建立双向字节隧道
                if is_upgrade && res.status() == StatusCode::SWITCHING_PROTOCOLS {
                    let up_upgrade = hyper::upgrade::on(&mut res);
                    let status = res.status();
                    let mut res_headers = res.headers().clone();
                    clean_hop_headers(&mut res_headers, false);
                    let mut uhv = res_headers.get("upgrade").cloned();
                    if uhv.is_none() {
                        uhv = upgrade_header_val.clone();
                    }
                    let mut builder = http::Response::builder().status(status);
                    for (k, v) in res_headers.iter() {
                        if k != "connection" {
                            builder = builder.header(k, v);
                        }
                    }
                    if let Some(u) = uhv {
                        builder = builder.header("upgrade", u);
                    }
                    builder = builder.header("connection", "upgrade");
                    if let Some(down_fut) = down_upgrade.take() {
                        let traffic = rt.traffic.clone();
                        tokio::spawn(async move {
                            if let Ok(Ok((down_io, up_io))) = tokio::time::timeout(
                                Duration::from_secs(30),
                                async { tokio::try_join!(down_fut, up_upgrade) },
                            )
                            .await
                            {
                                let mut d = TokioIo::new(down_io);
                                let mut u = TokioIo::new(up_io);
                                if let Ok((c2s, s2c)) = tokio::io::copy_bidirectional(&mut d, &mut u).await {
                                    traffic.up.fetch_add(c2s, Ordering::Relaxed);
                                    traffic.down.fetch_add(s2c, Ordering::Relaxed);
                                }
                            }
                        });
                    }
                    return Ok(builder.body(empty_body()).unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "upgrade error")));
                }
                let (mut res_parts, res_body) = res.into_parts();
                clean_hop_headers(&mut res_parts.headers, false);
                let out = http::Response::from_parts(
                    res_parts,
                    res_body.map_err(|e| -> BoxErr { Box::new(e) }).boxed(),
                );
                return Ok(out);
            }
            Ok(Err(e)) => {
                let detail = hyper_error_detail(&e);
                if bodyless && forward_retries > 0 && is_connection_level_error(&e) {
                    forward_retries -= 1;
                    log::warn!(
                        "[网站加速] {} 经上游 {} 转发失败（{}），切换候选上游重试",
                        host,
                        cand.desc(),
                        detail
                    );
                    continue;
                }
                rt.traffic.failures.fetch_add(1, Ordering::Relaxed);
                let reason = format!("上游转发失败: {}", detail);
                *rt.last_failure.lock().unwrap_or_else(|e| e.into_inner()) =
                    format!("{} · {} · {}", host, reason, cand.desc());
                return Ok(text_response(StatusCode::BAD_GATEWAY, &format!("Bad Gateway: {}", reason)));
            }
            Err(_) => {
                rt.traffic.failures.fetch_add(1, Ordering::Relaxed);
                let reason = "上游响应超时".to_string();
                *rt.last_failure.lock().unwrap_or_else(|e| e.into_inner()) =
                    format!("{} · {}", host, reason);
                return Ok(text_response(StatusCode::BAD_GATEWAY, &format!("Bad Gateway: {}", reason)));
            }
        }
    }
}

async fn run_plain_listener(listener: TcpListener, rt: Arc<AccelRuntime>) {
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(pair) => pair,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let rt_c = rt.clone();
        tokio::spawn(async move {
            let builder = hyper::server::conn::http1::Builder::new();
            let svc = service_fn(move |req| handle_plain_request(req, rt_c.clone()));
            let _ = builder.serve_connection(TokioIo::new(stream), svc).with_upgrades().await;
        });
    }
}

async fn run_tls_listener(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    rt: Arc<AccelRuntime>,
) {
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(pair) => pair,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let rt_c = rt.clone();
        let acceptor_c = acceptor.clone();
        tokio::spawn(async move {
            let Ok(tls) = tokio::time::timeout(Duration::from_secs(10), acceptor_c.accept(stream)).await else {
                return;
            };
            let Ok(tls) = tls else { return };
            let builder = hyper::server::conn::http1::Builder::new();
            let svc = service_fn(move |req| handle_tls_request(req, rt_c.clone()));
            let _ = builder.serve_connection(TokioIo::new(tls), svc).with_upgrades().await;
        });
    }
}

// ─── 启动 / 停止 ───

fn stop_internal() {
    recover_hosts_sync();
    let rt = runtime_slot().lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rt) = rt {
        for h in rt.handles.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            h.abort();
        }
    }
    *last_status_text().lock().unwrap_or_else(|e| e.into_inner()) =
        "加速已暂停，Hosts 已还原 · 信任证书保持有效".to_string();
}

/// 找出占用指定本地端口的监听进程（名称 + PID），用于把「端口绑定失败」解释清楚。
#[cfg(windows)]
fn port_owner_desc(port: u16) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let mut size: u32 = 0;
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if size == 0 {
            return None;
        }
        let mut buf: Vec<u32> = vec![0; (size as usize).div_ceil(4)];
        if GetExtendedTcpTable(
            buf.as_mut_ptr() as *mut _,
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        ) != 0
        {
            return None;
        }
        let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if u16::from_be((row.dwLocalPort & 0xFFFF) as u16) != port {
                continue;
            }
            let pid = row.dwOwningPid;
            if pid == 0 {
                continue;
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return Some(format!("PID {}", pid));
            }
            let mut wbuf = [0u16; 1024];
            let mut len = wbuf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, wbuf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok != 0 && len > 0 {
                let path = String::from_utf16_lossy(&wbuf[..len as usize]);
                let name = path.rsplit(['\\', '/']).next().unwrap_or("");
                if !name.is_empty() {
                    return Some(format!("{}（PID {}）", name, pid));
                }
            }
            return Some(format!("PID {}", pid));
        }
        None
    }
}

#[cfg(not(windows))]
fn port_owner_desc(_port: u16) -> Option<String> {
    None
}

pub async fn website_acceleration_start(selected_ids: Vec<String>) -> Result<AccelStatusDto, String> {
    let _guard = start_gate().lock().await;
    stop_internal();
    recover_hosts_sync();

    let catalog = get_catalog();
    let mut selected: Vec<Arc<AccelRule>> = Vec::new();
    for (_, rules) in &catalog.groups {
        for r in rules {
            if r.available && selected_ids.contains(&r.id) {
                selected.push(r.clone());
            }
        }
    }
    if selected.is_empty() {
        return Err("请至少选择一项可用的加速服务。".to_string());
    }
    let mut domains: HashSet<String> = HashSet::new();
    for r in &selected {
        for d in &r.domains {
            domains.insert(d.to_ascii_lowercase());
        }
    }
    if domains.is_empty() {
        return Err("所选服务中没有可加速的域名。".to_string());
    }

    // 根证书准备与信任（信任环节可能弹出系统证书确认框，放阻塞线程执行不卡异步运行时）
    let root = tokio::task::spawn_blocking(|| -> Result<RootAuthority, String> {
        let root = ensure_root()?;
        ensure_root_trusted(&root.der)?;
        Ok(root)
    })
    .await
    .map_err(|e| format!("证书准备任务异常: {}", e))??;

    // 先绑定监听端口（任一失败则全部释放，不碰 Hosts）
    let listener_80 = match TcpListener::bind(("127.0.0.1", 80)).await {
        Ok(l) => l,
        Err(e) => {
            return Err(match port_owner_desc(80) {
                Some(owner) => format!("本机 80 端口被 {} 占用，请先关闭该程序后重试：{}", owner, e),
                None => format!("本机 80 端口绑定失败（可能被其他加速器、代理工具或 IIS 占用）：{}", e),
            });
        }
    };
    let listener_443 = match TcpListener::bind(("127.0.0.1", 443)).await {
        Ok(l) => l,
        Err(e) => {
            drop(listener_80);
            return Err(match port_owner_desc(443) {
                Some(owner) => format!("本机 443 端口被 {} 占用，请先关闭该程序后重试：{}", owner, e),
                None => format!("本机 443 端口绑定失败（可能被其他加速器、代理工具或防火墙占用）：{}", e),
            });
        }
    };

    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let root_store = Arc::new(root_store);
    let webpki_verifier = WebPkiServerVerifier::builder_with_provider(
        root_store,
        Arc::new(rustls::crypto::ring::default_provider()),
    )
    .build()
    .map_err(|e| format!("构建上游证书校验器失败: {}", e))?;

    let doh_client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| format!("初始化 DoH 客户端失败: {}", e))?;

    let domains_arc = Arc::new(domains.clone());
    let resolver = DynamicCertResolver {
        domains: domains_arc.clone(),
        root: Arc::new(root),
        cache: ParkingMutex::new(HashMap::new()),
    };
    let mut tls_cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("TLS 协议版本配置失败: {}", e))?
    .with_no_client_auth()
    .with_cert_resolver(Arc::new(resolver));
    tls_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    let acceptor = TlsAcceptor::from(Arc::new(tls_cfg));

    let mut fallbacks: HashMap<String, Arc<AccelRule>> = HashMap::new();
    for d in &domains {
        fallbacks.insert(
            d.clone(),
            Arc::new(AccelRule {
                id: format!("fallback:{}", d),
                name: d.clone(),
                category: String::new(),
                domains: vec![d.clone()],
                forward: String::new(),
                sni: String::new(),
                match_patterns: Vec::new(),
                user_agent: String::new(),
                ignore_ssl: false,
                order: 0,
                proxy_type: 0,
                available: true,
            }),
        );
    }

    let traffic = Arc::new(TrafficState::new());
    let rt = Arc::new(AccelRuntime {
        domains: domains_arc,
        rules: selected,
        fallbacks,
        traffic: traffic.clone(),
        last_failure: StdMutex::new(String::new()),
        handles: StdMutex::new(Vec::new()),
        doh_client,
        dns_cache: ParkingMutex::new(HashMap::new()),
        webpki_verifier,
    });

    let h1 = tokio::spawn(run_plain_listener(listener_80, rt.clone()));
    let h2 = tokio::spawn(run_tls_listener(listener_443, acceptor, rt.clone()));
    rt.handles.lock().unwrap_or_else(|e| e.into_inner()).push(h1);
    rt.handles.lock().unwrap_or_else(|e| e.into_inner()).push(h2);

    // 监听器就绪后：先落盘恢复日志，再写 Hosts（写失败则立刻关掉监听器并清理现场）
    let journal_body = serde_json::json!({ "version": 1, "startedAt": now_ms() }).to_string();
    if let Err(e) = std::fs::write(journal_path(), journal_body) {
        for h in rt.handles.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            h.abort();
        }
        return Err(format!("写入恢复日志失败：{}", e));
    }
    if let Err(e) = write_hosts(&domains) {
        for h in rt.handles.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            h.abort();
        }
        recover_hosts_sync();
        let hint = if !crate::optimization::is_admin()
            || e.contains("拒绝访问")
            || e.contains("os error 5")
            || e.to_ascii_lowercase().contains("access")
        {
            "当前缺少写入 Hosts 的管理员权限，请右键以管理员身份运行 NexBox 后重试；"
        } else {
            "请确认杀毒软件未锁定 Hosts 文件；"
        };
        return Err(format!("开启加速失败：{}{}", hint, e));
    }

    *last_status_text().lock().unwrap_or_else(|e| e.into_inner()) =
        format!("加速运行中 · {} 个域名 · 本地反向代理", domains.len());
    *runtime_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(rt);
    Ok(website_acceleration_get_status())
}

pub async fn website_acceleration_stop() -> Result<AccelStatusDto, String> {
    let _guard = start_gate().lock().await;
    stop_internal();
    Ok(website_acceleration_get_status())
}

pub fn website_acceleration_get_status() -> AccelStatusDto {
    let rt = runtime_slot().lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(rt) = rt else {
        let status_text = last_status_text().lock().unwrap_or_else(|e| e.into_inner()).clone();
        return AccelStatusDto {
            running: false,
            status_text,
            active_rule_ids: Vec::new(),
            domain_count: 0,
            started_ms: 0,
            upload_total: 0,
            download_total: 0,
            upload_rate: 0.0,
            download_rate: 0.0,
            active_connections: 0,
            request_count: 0,
            failure_count: 0,
            last_failure: String::new(),
            history: Vec::new(),
            connections: Vec::new(),
        };
    };

    rt.traffic.sample();
    let mut conns: Vec<ConnectionDto> = rt
        .traffic
        .conns
        .lock()
        .values()
        .map(|c| ConnectionDto {
            id: c.id,
            host: c.host.clone(),
            endpoint: c.endpoint.clone(),
            upload: c.up.load(Ordering::Relaxed),
            download: c.down.load(Ordering::Relaxed),
        })
        .collect();
    conns.sort_by(|a, b| b.id.cmp(&a.id));
    conns.truncate(120);

    let (up_rate, down_rate, history) = {
        let inner = rt.traffic.inner.lock().unwrap_or_else(|e| e.into_inner());
        (inner.up_rate, inner.down_rate, inner.history.clone())
    };
    let status_text = last_status_text().lock().unwrap_or_else(|e| e.into_inner()).clone();
    let last_failure = rt.last_failure.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let active_connections = conns.len();
    AccelStatusDto {
        running: true,
        status_text,
        active_rule_ids: rt.rules.iter().map(|r| r.id.clone()).collect(),
        domain_count: rt.domains.len(),
        started_ms: rt.traffic.started_ms,
        upload_total: rt.traffic.up.load(Ordering::Relaxed),
        download_total: rt.traffic.down.load(Ordering::Relaxed),
        upload_rate: up_rate,
        download_rate: down_rate,
        active_connections,
        request_count: rt.traffic.requests.load(Ordering::Relaxed),
        failure_count: rt.traffic.failures.load(Ordering::Relaxed),
        last_failure,
        history,
        connections: conns,
    }
}

// ─── 连通性检测 / 移除信任证书 ───

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProbeItemDto {
    pub host: String,
    pub ok: bool,
    pub status_code: u16,
    pub latency_ms: u64,
}

pub async fn website_acceleration_probe() -> Vec<ProbeItemDto> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .build();
    let Ok(client) = client else { return Vec::new() };
    let targets = ["github.com", "steamcommunity.com", "store.steampowered.com"];
    let futs = targets.into_iter().map(|host| {
        let client = client.clone();
        async move {
            let start = Instant::now();
            let url = format!("https://{}", host);
            match client.get(&url).send().await {
                Ok(resp) => ProbeItemDto {
                    host: host.to_string(),
                    ok: resp.status().is_success(),
                    status_code: resp.status().as_u16(),
                    latency_ms: start.elapsed().as_millis() as u64,
                },
                Err(_) => ProbeItemDto {
                    host: host.to_string(),
                    ok: false,
                    status_code: 0,
                    latency_ms: start.elapsed().as_millis() as u64,
                },
            }
        }
    });
    futures_util::future::join_all(futs).await
}

pub async fn website_acceleration_remove_certificate() -> Result<String, String> {
    {
        let _guard = start_gate().lock().await;
        stop_internal();
    }
    let mut thumbprints = load_trusted_thumbprints();
    if let Ok(cer) = std::fs::read(data_dir().join("root-cert.cer")) {
        let tp = cert_thumbprint_hex(&cer);
        if !thumbprints.contains(&tp) {
            thumbprints.push(tp);
        }
    }
    for tp in &thumbprints {
        if tp.len() == 40 && tp.chars().all(|c| c.is_ascii_hexdigit()) {
            let _ = run_hidden("certutil", &["-user", "-delstore", "Root", tp]);
        }
    }
    let dir = data_dir();
    for f in ["root-key.dpapi", "root-meta.json", "root-cert.cer", "thumbprints.json"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    Ok("已卸载加速根证书信任并清理本地密钥文件，Hosts 已还原。".to_string())
}

// ─── 环境体检：VPN/TUN 检测与外部加速器残留劫持清理 ───

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HostsEnvDto {
    pub vpn_adapters: Vec<String>,
    pub foreign_hijack_domains: Vec<String>,
    pub foreign_hijack_total: usize,
    pub foreign_port_owner: Option<String>,
    pub can_clean: bool,
    pub scan_blocked: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CleanHostsResultDto {
    pub removed_entries: usize,
    pub backup_path: String,
}

/// VPN/TUN 检测的网卡描述关键词（ASCII，小写比较）
#[cfg(windows)]
const VPN_ADAPTER_KEYWORDS: [&str; 15] = [
    "tun", "tap", "vpn", "wireguard", "wintun", "warp", "clash", "mihomo", "singbox",
    "sing-box", "openvpn", "tailscale", "zerotier", "easytier", "netch",
];

/// PPP(23) 与隧道(53)类型的虚拟网卡基本是 VPN/TUN；再按描述词兜底识别改名工具。
#[cfg(windows)]
fn detect_vpn_adapters() -> Vec<String> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersInfo, IP_ADAPTER_INFO};

    unsafe {
        let mut size: u32 = 0;
        // 首次传空缓冲拿所需大小（返回非 0 的 ERROR_BUFFER_OVERFLOW 属预期）
        let _ = GetAdaptersInfo(std::ptr::null_mut(), &mut size);
        if size == 0 {
            return Vec::new();
        }
        let mut buf: Vec<u64> = vec![0; (size as usize).div_ceil(8)];
        let head = buf.as_mut_ptr() as *mut IP_ADAPTER_INFO;
        if GetAdaptersInfo(head, &mut size) != 0 {
            return Vec::new();
        }
        let mut out: Vec<String> = Vec::new();
        let mut cur = head;
        while !cur.is_null() {
            let info = &*cur;
            let desc_len = info
                .Description
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(info.Description.len());
            let raw: Vec<u8> = info.Description[..desc_len].iter().map(|&b| b as u8).collect();
            // 描述是 ANSI 编码，只保留 ASCII 可读部分，避免中文系统下 UI 乱码
            let label: String = String::from_utf8_lossy(&raw)
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '/' | '.'))
                .collect();
            let label = label.trim().to_string();
            let lower = label.to_ascii_lowercase();
            let type_hit = matches!(info.Type, 23 | 53);
            let name_hit = VPN_ADAPTER_KEYWORDS.iter().any(|k| lower.contains(k));
            if (type_hit || name_hit) && !lower.contains("loopback") {
                let shown = if label.is_empty() { "TUN/VPN".to_string() } else { label };
                if !out.contains(&shown) {
                    out.push(shown);
                }
            }
            cur = info.Next;
        }
        out
    }
}

#[cfg(not(windows))]
fn detect_vpn_adapters() -> Vec<String> {
    Vec::new()
}

enum HostsLineKind {
    Comment,
    /// 活动 `127.0.0.1 <域名>` 劫持行（排除 localhost）
    Hijack(String),
    Other,
}

fn contains_word(bytes: &[u8], word: &[u8]) -> bool {
    word.len() <= bytes.len() && bytes.windows(word.len()).any(|w| w == word)
}

fn classify_hosts_line(line: &[u8]) -> HostsLineKind {
    let mut idx = 0usize;
    while idx < line.len() && line[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if idx >= line.len() || line[idx] == b'#' {
        return HostsLineKind::Comment;
    }
    let mut tokens: [&[u8]; 2] = [&b""[..], &b""[..]];
    let mut count = 0usize;
    while idx < line.len() && count < 2 {
        while idx < line.len() && line[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= line.len() {
            break;
        }
        let s = idx;
        while idx < line.len() && !line[idx].is_ascii_whitespace() {
            idx += 1;
        }
        tokens[count] = &line[s..idx];
        count += 1;
    }
    if count == 2 && tokens[0] == &b"127.0.0.1"[..] {
        let host = String::from_utf8_lossy(tokens[1])
            .trim()
            .trim_matches('.')
            .to_ascii_lowercase();
        if host.contains('.') && host != "localhost" {
            return HostsLineKind::Hijack(host);
        }
    }
    HostsLineKind::Other
}

struct ForeignHijackScan {
    /// 按位置升序、互不重叠的待删字节区间（含行尾换行）
    ranges: Vec<(usize, usize)>,
    /// 将被删除的域名（去重）
    domains: Vec<String>,
    entries: usize,
    /// 本应用标记块存在但不完整（无法安全区分内外），放弃判定
    blocked_by_own_block: bool,
}

fn normalize_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_by_key(|r| (r.0, std::cmp::Reverse(r.1)));
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        match out.last_mut() {
            Some((_, pe)) if s <= *pe => {
                if e > *pe {
                    *pe = e;
                }
            }
            _ => out.push((s, e)),
        }
    }
    out
}

/// 找出 Hosts 中「非本应用写入」的 127.0.0.1 劫持：
/// - 标记块外的散行劫持（含未配对标记块内的劫持行，标记注释行保留）；
/// - 其它工具 `# xxx BEGIN/END` 成对标记块：块内活动行全部是劫持（或为空）才整块删除，
///   混有用户条目的块一律不动。只认活动行，注释与本应用标记块不受影响。
fn collect_foreign_hijack_removals(input: &[u8]) -> ForeignHijackScan {
    let begin_needle = BEGIN_MARK.as_bytes();
    let end_needle = END_MARK.as_bytes();
    let our_begin = input.windows(begin_needle.len()).position(|w| w == begin_needle);
    let our_end = input.windows(end_needle.len()).rposition(|w| w == end_needle);
    let our_span = match (our_begin, our_end) {
        (Some(s), Some(e)) if e >= s => Some((s, e + end_needle.len())),
        (Some(_), _) => {
            return ForeignHijackScan {
                ranges: Vec::new(),
                domains: Vec::new(),
                entries: 0,
                blocked_by_own_block: true,
            };
        }
        _ => None,
    };

    let mut line_ranges: Vec<(usize, usize, usize)> = Vec::new(); // (start, content_end, next_start)
    let mut kinds: Vec<HostsLineKind> = Vec::new();
    let mut i = 0usize;
    while i < input.len() {
        let nl = input[i..].iter().position(|&b| b == b'\n').map(|p| i + p);
        let (content_end, next) = match nl {
            Some(p) => (p, p + 1),
            None => (input.len(), input.len()),
        };
        let kind = classify_hosts_line(&input[i..content_end]);
        line_ranges.push((i, content_end, next));
        kinds.push(kind);
        i = next;
    }

    let inside_our_block = |idx: usize| -> bool {
        match our_span {
            Some((s, e)) => {
                let (ls, _, ln) = line_ranges[idx];
                ls < e && ln > s
            }
            None => false,
        }
    };

    // 外部 BEGIN/END 标记行（成对则整块处理，未配对则只处理其中劫持行）
    let mut events: Vec<(usize, bool)> = Vec::new();
    for (idx, kind) in kinds.iter().enumerate() {
        if inside_our_block(idx) || !matches!(kind, HostsLineKind::Comment) {
            continue;
        }
        let (ls, le, _) = line_ranges[idx];
        let bytes = &input[ls..le];
        if contains_word(bytes, b"BEGIN") {
            events.push((idx, true));
        }
        if contains_word(bytes, b"END") {
            events.push((idx, false));
        }
    }
    events.sort_by_key(|(idx, is_begin)| (*idx, if *is_begin { 0u8 } else { 1u8 }));
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    {
        let mut open: Vec<usize> = Vec::new();
        for (idx, is_begin) in events {
            if is_begin {
                open.push(idx);
            } else if let Some(b) = open.pop() {
                pairs.push((b, idx));
            }
        }
    }

    let mut span_removals: Vec<(usize, usize)> = Vec::new();
    let mut protected_lines: HashSet<usize> = HashSet::new();
    for (b, e) in &pairs {
        let mut all_hijack = true;
        for idx in b + 1..*e {
            if matches!(kinds[idx], HostsLineKind::Other) {
                all_hijack = false;
                break;
            }
        }
        if all_hijack {
            let (bs, _, _) = line_ranges[*b];
            let (_, _, enext) = line_ranges[*e];
            span_removals.push((bs, enext));
        } else {
            for idx in b + 1..*e {
                if matches!(kinds[idx], HostsLineKind::Hijack(_)) {
                    protected_lines.insert(idx);
                }
            }
        }
    }

    let mut ranges: Vec<(usize, usize)> = span_removals.clone();
    let mut domains: Vec<String> = Vec::new();
    let mut entries = 0usize;
    for &(bs, be) in &span_removals {
        for idx in 0..kinds.len() {
            let (ls, _, ln) = line_ranges[idx];
            if ls >= bs && ln <= be {
                if let HostsLineKind::Hijack(d) = &kinds[idx] {
                    entries += 1;
                    if !domains.contains(d) {
                        domains.push(d.clone());
                    }
                }
            }
        }
    }
    for idx in 0..kinds.len() {
        if inside_our_block(idx) || protected_lines.contains(&idx) {
            continue;
        }
        if let HostsLineKind::Hijack(d) = &kinds[idx] {
            let (ls, _, ln) = line_ranges[idx];
            if span_removals.iter().any(|(s, e)| ls >= *s && ln <= *e) {
                continue;
            }
            entries += 1;
            if !domains.contains(d) {
                domains.push(d.clone());
            }
            ranges.push((ls, ln));
        }
    }
    ForeignHijackScan {
        ranges: normalize_ranges(ranges),
        domains,
        entries,
        blocked_by_own_block: false,
    }
}

fn apply_removals(input: &[u8], ranges: &[(usize, usize)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut pos = 0usize;
    for (s, e) in ranges {
        out.extend_from_slice(&input[pos..*s]);
        pos = *e;
    }
    out.extend_from_slice(&input[pos..]);
    out
}

pub fn website_acceleration_check_environment() -> HostsEnvDto {
    let vpn_adapters = detect_vpn_adapters();
    let running = runtime_slot().lock().unwrap_or_else(|e| e.into_inner()).is_some();
    let hosts_bytes = std::fs::read(hosts_path()).unwrap_or_default();
    let scan = collect_foreign_hijack_removals(&hosts_bytes);
    let foreign_port_owner = if running {
        None
    } else {
        port_owner_desc(443).or_else(|| port_owner_desc(80))
    };
    let can_clean = !running
        && !scan.blocked_by_own_block
        && scan.entries > 0
        && foreign_port_owner.is_none();
    HostsEnvDto {
        vpn_adapters,
        foreign_hijack_domains: scan.domains.into_iter().take(12).collect(),
        foreign_hijack_total: scan.entries,
        foreign_port_owner,
        can_clean,
        scan_blocked: scan.blocked_by_own_block,
    }
}

/// 一键清理 Hosts 中其它加速器写入的 127.0.0.1 劫持残留（先备份，再按字节精确删除，其它内容不动）。
pub async fn website_acceleration_clean_foreign_hosts() -> Result<CleanHostsResultDto, String> {
    let _guard = start_gate().lock().await;
    if runtime_slot().lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err("网站加速正在运行，请先停止加速后再清理。".to_string());
    }
    let path = hosts_path();
    let original = std::fs::read(&path).map_err(|e| format!("读取 Hosts 失败：{}", e))?;
    let scan = collect_foreign_hijack_removals(&original);
    if scan.blocked_by_own_block {
        return Err("Hosts 中的加速标记块不完整，请先手动检查 Hosts 文件后重试。".to_string());
    }
    if scan.ranges.is_empty() {
        return Err("没有发现可清理的残留劫持条目。".to_string());
    }
    if let Some(owner) = port_owner_desc(443).or_else(|| port_owner_desc(80)) {
        return Err(format!(
            "本机 443/80 端口被 {} 占用（可能有加速工具正在运行），请先关闭它再清理。",
            owner
        ));
    }
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{}", e))?;
    let backup_path = dir.join(format!("hosts-backup-{}.txt", now_ms()));
    std::fs::write(&backup_path, &original).map_err(|e| format!("备份 Hosts 失败：{}", e))?;
    let cleaned = apply_removals(&original, &scan.ranges);
    if let Err(e) = std::fs::write(&path, &cleaned) {
        let hint = if !crate::optimization::is_admin()
            || e.kind() == std::io::ErrorKind::PermissionDenied
            || e.raw_os_error() == Some(5)
        {
            "当前缺少写入 Hosts 的管理员权限，请右键以管理员身份运行 NexBox 后重试；"
        } else {
            "请确认杀毒软件未锁定 Hosts 文件；"
        };
        return Err(format!("清理失败：{}{}", hint, e));
    }
    flush_dns();
    log::info!(
        "[网站加速] 已清理 Hosts 中 {} 条外部劫持残留（备份：{}）",
        scan.entries,
        backup_path.display()
    );
    Ok(CleanHostsResultDto {
        removed_entries: scan.entries,
        backup_path: backup_path.to_string_lossy().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_block_removal_preserves_other_bytes() {
        let base = b"# user hosts\r\n1.2.3.4 example.com\r\n";
        let mut with_block = base.to_vec();
        with_block.extend_from_slice(b"# NexBox Web Acceleration BEGIN\r\n127.0.0.1 a.com\r\n127.0.0.1 b.com\r\n# NexBox Web Acceleration END\r\n");
        let cleaned = remove_owned_block(&with_block).unwrap();
        assert_eq!(cleaned, base.to_vec());

        // 标记块前紧接无换行内容时也不误删相邻行
        let mut tricky = base.to_vec();
        tricky.extend_from_slice(b"# NexBox Web Acceleration BEGIN\n127.0.0.1 c.com\n# NexBox Web Acceleration END\n# tail\r\n");
        let cleaned2 = remove_owned_block(&tricky).unwrap();
        assert_eq!(cleaned2, b"# user hosts\r\n1.2.3.4 example.com\r\n# tail\r\n");
    }

    #[test]
    fn wildcard_and_route_priority() {
        assert!(wildcard_match("*.fandom.com", "wiki.fandom.com", true));
        assert!(!wildcard_match("*.fandom.com", "fandom.com", true));
        assert!(wildcard_match("https://steamcommunity.com/*/discussions", "steamcommunity.com", false) == false);
        assert!(wildcard_match(
            "https://steamcommunity.com/*/discussions".split("://").nth(1).unwrap(),
            "steamcommunity.com/workshop/discussions",
            false
        ));

        let r1 = Arc::new(AccelRule {
            id: "b".into(), name: "b".into(), category: "c".into(),
            domains: vec!["steamcommunity.com".into()], forward: "".into(), sni: "".into(),
            match_patterns: vec!["*.steamcommunity.com".into()], user_agent: "".into(),
            ignore_ssl: false, order: 1, proxy_type: 0, available: true,
        });
        let r2 = Arc::new(AccelRule {
            id: "a".into(), name: "a".into(), category: "c".into(),
            domains: vec!["steamcommunity.com".into()], forward: "".into(), sni: "".into(),
            match_patterns: vec!["https://steamcommunity.com/app/*".into()], user_agent: "".into(),
            ignore_ssl: false, order: 2, proxy_type: 2, available: true,
        });
        let rules = vec![r1, r2];
        assert_eq!(select_route(&rules, "steamcommunity.com", "/app/123").unwrap().proxy_type, 2);
        assert_eq!(select_route(&rules, "steamcommunity.com", "/other").unwrap().proxy_type, 0);
    }

    #[test]
    fn embedded_catalog_parses_cleanly() {
        let cat = get_catalog();
        assert!(cat.groups.len() >= 8);
        let all: Vec<&Arc<AccelRule>> = cat.groups.iter().flat_map(|(_, rs)| rs.iter()).collect();
        assert!(all.len() >= 50);
        assert!(all.iter().any(|r| r.name.contains("Github") && r.available));
        // 内置默认勾选不应包含需 Watt 授权（ProxyType=4）的项
        assert!(all.iter().filter(|r| rule_default_selected(r)).all(|r| r.proxy_type != 4));
    }

    #[test]
    fn foreign_hijack_scan_and_cleanup() {
        let mut input: Vec<u8> = Vec::new();
        input.extend_from_slice(b"# user hosts\r\n1.2.3.4 example.com\r\n");
        input.extend_from_slice(b"# TubaSteamAcceleration BEGIN\r\n127.0.0.1 github.com\r\n127.0.0.1 api.steampowered.com\r\n# TubaSteamAcceleration END\r\n");
        input.extend_from_slice(b"127.0.0.1 stray.example.org\r\n");
        input.extend_from_slice(b"127.0.0.1 localhost\r\n");
        input.extend_from_slice(b"# NexBox Web Acceleration BEGIN\r\n127.0.0.1 ours.example.net\r\n# NexBox Web Acceleration END\r\n");

        let scan = collect_foreign_hijack_removals(&input);
        assert!(!scan.blocked_by_own_block);
        assert_eq!(scan.entries, 3);
        assert!(scan.domains.contains(&"github.com".to_string()));
        assert!(scan.domains.contains(&"api.steampowered.com".to_string()));
        assert!(scan.domains.contains(&"stray.example.org".to_string()));

        let cleaned = apply_removals(&input, &scan.ranges);
        let text = String::from_utf8_lossy(&cleaned);
        assert!(text.contains("1.2.3.4 example.com"));
        assert!(text.contains("127.0.0.1 localhost"));
        assert!(text.contains("ours.example.net"));
        assert!(text.contains("# NexBox Web Acceleration BEGIN"));
        assert!(!text.contains("github.com"));
        assert!(!text.contains("api.steampowered.com"));
        assert!(!text.contains("stray.example.org"));
        assert!(!text.contains("TubaSteamAcceleration"));
    }

    #[test]
    fn foreign_mixed_block_is_untouched() {
        let mut input: Vec<u8> = Vec::new();
        input.extend_from_slice(b"start\r\n");
        input.extend_from_slice(b"# SomeTool BEGIN\r\n1.2.3.4 keep.example.com\r\n127.0.0.1 drop.example.com\r\n# SomeTool END\r\n");
        input.extend_from_slice(b"end\r\n");
        let scan = collect_foreign_hijack_removals(&input);
        assert!(scan.ranges.is_empty());
        assert_eq!(scan.entries, 0);
        let removed = apply_removals(&input, &scan.ranges);
        let text = String::from_utf8_lossy(&removed);
        assert!(text.contains("1.2.3.4 keep.example.com"));
        assert!(text.contains("127.0.0.1 drop.example.com"));
        assert!(text.contains("# SomeTool BEGIN"));
    }

    #[test]
    fn incomplete_own_block_blocks_scan() {
        let mut input: Vec<u8> = Vec::new();
        input.extend_from_slice(b"# user\r\n");
        input.extend_from_slice(b"# NexBox Web Acceleration BEGIN\r\n127.0.0.1 a.example.com\r\n");
        let scan = collect_foreign_hijack_removals(&input);
        assert!(scan.blocked_by_own_block);
        assert!(scan.ranges.is_empty());
    }
}
