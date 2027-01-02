//! Microsoft 正版登录（OAuth2 PKCE loopback / 设备代码流 → Xbox Live → XSTS → Minecraft Services）、
//! 离线登录、令牌刷新与皮肤头像缓存。

use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use super::config::{self, offline_uuid, Account, AccountView, AccountsFile};
use super::config::{now_ms, upsert_account};

const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const DEVICECODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const SCOPE: &str = "XboxLive.signin offline_access";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthState {
    /// idle | waiting | exchanging | success | error
    pub status: String,
    /// browser | device
    pub flow: String,
    pub url: String,
    pub user_code: String,
    pub verification_uri: String,
    pub message: String,
    pub error: String,
    pub account_id: String,
}

static AUTH_STATE: LazyLock<Mutex<AuthState>> = LazyLock::new(|| {
    Mutex::new(AuthState {
        status: "idle".to_string(),
        ..Default::default()
    })
});
static AUTH_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThirdPartyProfile {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThirdPartyLoginOutcome {
    /// `success` 或 `select`
    pub status: String,
    pub account: Option<AccountView>,
    pub profiles: Vec<ThirdPartyProfile>,
}

#[derive(Clone, Debug)]
struct PendingThirdParty {
    auth_server: String,
    username: String,
    access_token: String,
    profiles: Vec<ThirdPartyProfile>,
}

static PENDING_THIRD_PARTY: LazyLock<Mutex<Option<PendingThirdParty>>> =
    LazyLock::new(|| Mutex::new(None));

pub fn clear_pending_third_party() {
    if let Ok(mut cur) = PENDING_THIRD_PARTY.lock() {
        *cur = None;
    }
}

pub fn auth_state() -> AuthState {
    AUTH_STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

fn set_auth(app: Option<&crate::host::AppContext>, state: AuthState) {
    if let Ok(mut cur) = AUTH_STATE.lock() {
        *cur = state.clone();
    }
    if let Some(app) = app {
        let _ = app.emit("mc-auth", state);
    }
}

pub fn cancel_auth(app: Option<&crate::host::AppContext>) -> AuthState {
    AUTH_GEN.fetch_add(1, Ordering::SeqCst);
    clear_pending_third_party();
    let state = AuthState {
        status: "idle".to_string(),
        ..Default::default()
    };
    set_auth(app, state.clone());
    state
}

fn auth_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("NexBox/{} (Minecraft Launcher)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn generate_verifier() -> String {
    let mut bytes = [0u8; 48];
    rand::thread_rng().fill_bytes(&mut bytes);
    b64url(&bytes)
}

pub fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    b64url(&digest)
}

#[derive(Clone, Debug, Deserialize, Default)]
struct OAuthToken {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    #[allow(dead_code)]
    expires_in: u64,
}

#[derive(Debug, Deserialize, Default)]
struct OAuthError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}

#[derive(Debug, Deserialize, Default)]
struct DeviceCodeResponse {
    #[serde(default)]
    device_code: String,
    #[serde(default)]
    user_code: String,
    #[serde(default)]
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    interval: u64,
}

fn oauth_error_message(err: &OAuthError) -> String {
    match err.error.as_str() {
        "access_denied" => "用户取消了 Microsoft 登录授权".to_string(),
        "invalid_client" | "unauthorized_client" => {
            "Microsoft 客户端 ID 无效或未配置正确的重定向 URI（请检查 MC 设置中的客户端 ID）".to_string()
        }
        "invalid_grant" => "授权已失效，请重新登录".to_string(),
        "expired_token" => "登录代码已过期，请重新发起登录".to_string(),
        _ => {
            if err.error_description.is_empty() {
                format!("Microsoft 登录失败: {}", err.error)
            } else {
                format!("Microsoft 登录失败: {}", err.error_description)
            }
        }
    }
}

async fn post_form_json<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    url: &str,
    form: &[(&str, &str)],
) -> Result<T, String> {
    let resp = client
        .post(url)
        .header("Accept", "application/json")
        .form(form)
        .send()
        .await
        .map_err(|e| format!("连接 Microsoft 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取响应失败: {e}"))?;
    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<OAuthError>(&text) {
            if !err.error.is_empty() {
                return Err(oauth_error_message(&err));
            }
        }
        return Err(format!("Microsoft 服务返回 HTTP {}", status.as_u16()));
    }
    serde_json::from_str(&text).map_err(|e| format!("解析响应失败: {e}"))
}

/// 发起正版登录：仅保留设备代码流，设备代码获取后自动复制到剪贴板。
pub async fn begin_login(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    client_id: String,
    _mode: &str,
) -> Result<AuthState, String> {
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("未配置 Microsoft 客户端 ID".to_string());
    }
    begin_device(app, data_dir, client_id).await
}

async fn begin_device(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    client_id: String,
) -> Result<AuthState, String> {
    let client = auth_client()?;
    let resp = client
        .post(DEVICECODE_URL)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id.as_str()), ("scope", SCOPE)])
        .send()
        .await
        .map_err(|e| format!("连接 Microsoft 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取响应失败: {e}"))?;
    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<OAuthError>(&text) {
            if !err.error.is_empty() {
                return Err(oauth_error_message(&err));
            }
        }
        return Err(format!("获取设备代码失败: HTTP {}", status.as_u16()));
    }
    let dc: DeviceCodeResponse = serde_json::from_str(&text).map_err(|e| format!("解析设备代码失败: {e}"))?;
    if dc.device_code.is_empty() || dc.user_code.is_empty() {
        return Err("设备代码响应无效".to_string());
    }
    let verification_uri = if !dc.verification_uri_complete.is_empty() {
        dc.verification_uri_complete.clone()
    } else if dc.verification_uri.is_empty() {
        "https://microsoft.com/link".to_string()
    } else {
        dc.verification_uri.clone()
    };
    let _ = app.clipboard().write_text(dc.user_code.clone());
    let _ = crate::downloader::open_system_browser(verification_uri.clone());
    let gen = AUTH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let initial = AuthState {
        status: "waiting".to_string(),
        flow: "device".to_string(),
        url: verification_uri.clone(),
        user_code: dc.user_code.clone(),
        verification_uri,
        ..Default::default()
    };
    set_auth(Some(&app), initial.clone());

    let app2 = app.clone();
    tokio::spawn(async move {
        let mut interval = dc.interval.max(2).min(30);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(dc.expires_in.max(60).min(1800));
        loop {
            if AUTH_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            if tokio::time::Instant::now() >= deadline {
                set_auth(
                    Some(&app2),
                    AuthState {
                        status: "error".to_string(),
                        flow: "device".to_string(),
                        error: "设备代码已过期，请重新发起登录".to_string(),
                        message: "设备代码已过期，请重新发起登录".to_string(),
                        ..Default::default()
                    },
                );
                return;
            }
            tokio::time::sleep(Duration::from_secs(interval)).await;
            if AUTH_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let Ok(client) = auth_client() else { continue };
            let res = client
                .post(TOKEN_URL)
                .header("Accept", "application/json")
                .form(&[
                    ("client_id", client_id.as_str()),
                    ("device_code", dc.device_code.as_str()),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ])
                .send()
                .await;
            let Ok(resp) = res else { continue };
            let ok = resp.status().is_success();
            let text = resp.text().await.unwrap_or_default();
            if ok {
                match serde_json::from_str::<OAuthToken>(&text) {
                    Ok(token) if !token.access_token.is_empty() => {
                        if let Err(e) = complete_login(&app2, &data_dir, &client_id, token, gen).await {
                            if AUTH_GEN.load(Ordering::SeqCst) == gen {
                                set_auth(
                                    Some(&app2),
                                    AuthState {
                                        status: "error".to_string(),
                                        flow: "device".to_string(),
                                        error: e.clone(),
                                        message: e,
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                        return;
                    }
                    _ => continue,
                }
            }
            if let Ok(err) = serde_json::from_str::<OAuthError>(&text) {
                match err.error.as_str() {
                    "authorization_pending" => continue,
                    "slow_down" => {
                        interval = (interval + 5).min(60);
                        continue;
                    }
                    _ => {
                        set_auth(
                            Some(&app2),
                            AuthState {
                                status: "error".to_string(),
                                flow: "device".to_string(),
                                error: oauth_error_message(&err),
                                message: oauth_error_message(&err),
                                ..Default::default()
                            },
                        );
                        return;
                    }
                }
            }
        }
    });
    Ok(initial)
}

async fn complete_login(
    app: &crate::host::AppContext,
    data_dir: &Path,
    client_id: &str,
    oauth: OAuthToken,
    gen: u64,
) -> Result<Account, String> {
    let _ = client_id;
    set_auth(
        Some(app),
        AuthState {
            status: "exchanging".to_string(),
            flow: auth_state().flow,
            message: "正在验证 Xbox Live 账号...".to_string(),
            ..Default::default()
        },
    );
    let xbl = xbox_authenticate(&oauth.access_token).await?;
    if AUTH_GEN.load(Ordering::SeqCst) != gen {
        return Err("登录已取消".to_string());
    }
    set_auth(
        Some(app),
        AuthState {
            status: "exchanging".to_string(),
            flow: auth_state().flow,
            message: "正在获取 XSTS 授权...".to_string(),
            ..Default::default()
        },
    );
    let xsts = xsts_authorize(&xbl.token).await?;
    let uhs = if xsts.uhs.is_empty() { xbl.uhs.clone() } else { xsts.uhs.clone() };
    set_auth(
        Some(app),
        AuthState {
            status: "exchanging".to_string(),
            flow: auth_state().flow,
            message: "正在登录 Minecraft 服务...".to_string(),
            ..Default::default()
        },
    );
    let mc = minecraft_login(&uhs, &xsts.token).await?;
    let _ = check_entitlements(&mc.access_token).await?;
    let profile = fetch_profile(&mc.access_token).await?;
    let mut account = Account {
        id: profile.id.clone(),
        kind: "microsoft".to_string(),
        name: profile.name.clone(),
        uuid: profile.id.clone(),
        access_token: mc.access_token.clone(),
        refresh_token: oauth.refresh_token.clone(),
        expires_at: now_ms() + (mc.expires_in.max(60) as i64) * 1000,
        xuid: xbl.xuid.clone(),
        skin_url: profile.skin_url.clone(),
        avatar_path: String::new(),
        added_at: now_ms(),
        auth_server: String::new(),
        auth_account: String::new(),
    };
    if let Some(path) = download_avatar(data_dir, &account.uuid, &account.skin_url).await {
        account.avatar_path = path;
    }
    upsert_account(data_dir, account.clone(), true)?;
    set_auth(
        Some(app),
        AuthState {
            status: "success".to_string(),
            flow: auth_state().flow,
            message: format!("已登录：{}", account.name),
            account_id: account.id.clone(),
            ..Default::default()
        },
    );
    Ok(account)
}

struct XboxToken {
    token: String,
    uhs: String,
    xuid: String,
}

async fn xbox_authenticate(ms_access_token: &str) -> Result<XboxToken, String> {
    let client = auth_client()?;
    let body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let resp = client
        .post(XBL_AUTH_URL)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 Xbox Live 失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取 Xbox 响应失败: {e}"))?;
    if !status.is_success() {
        return Err(format!("Xbox Live 验证失败: HTTP {}", status.as_u16()));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("解析 Xbox 响应失败: {e}"))?;
    let token = v.get("Token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let uhs = v
        .pointer("/DisplayClaims/xui/0/uhs")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let xuid = v
        .pointer("/DisplayClaims/xui/0/xid")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if token.is_empty() || uhs.is_empty() {
        return Err("Xbox Live 返回了无效令牌".to_string());
    }
    Ok(XboxToken { token, uhs, xuid })
}

fn xsts_error_message(code: i64) -> String {
    match code {
        2148916233 => "该 Microsoft 账号还没有 Xbox 账号，请先在 xbox.com 创建 Xbox 个人资料后再登录".to_string(),
        2148916235 => "该 Microsoft 账号所在地区无法使用 Xbox Live 服务".to_string(),
        2148916236 | 2148916237 => "该 Microsoft 账号需要完成成人验证后才能登录".to_string(),
        2148916238 => "该 Microsoft 账号是未成年人账号，需要被加入 Microsoft 家庭组后才能登录".to_string(),
        other => format!("XSTS 授权失败（错误码 {other}）"),
    }
}

async fn xsts_authorize(xbl_token: &str) -> Result<XboxToken, String> {
    let client = auth_client()?;
    let body = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let resp = client
        .post(XSTS_AUTH_URL)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 XSTS 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取 XSTS 响应失败: {e}"))?;
    if !status.is_success() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(code) = v.get("XErr").and_then(|x| x.as_i64()) {
                return Err(xsts_error_message(code));
            }
        }
        return Err(format!("XSTS 授权失败: HTTP {}", status.as_u16()));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("解析 XSTS 响应失败: {e}"))?;
    let token = v.get("Token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let uhs = v
        .pointer("/DisplayClaims/xui/0/uhs")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if token.is_empty() {
        return Err("XSTS 返回了无效令牌".to_string());
    }
    Ok(XboxToken {
        token,
        uhs,
        xuid: String::new(),
    })
}

struct McToken {
    access_token: String,
    expires_in: u64,
}

async fn minecraft_login(uhs: &str, xsts_token: &str) -> Result<McToken, String> {
    let client = auth_client()?;
    let body = json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") });
    let resp = client
        .post(MC_LOGIN_URL)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 Minecraft 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取 Minecraft 响应失败: {e}"))?;
    if !status.is_success() {
        if status.as_u16() == 403 || text.to_lowercase().contains("invalid app registration") {
            return Err("Minecraft 服务拒绝了此应用的登录请求（Invalid app registration）：新注册的 Azure 应用需要先通过 Mojang 审核（aka.ms/mce-reviewappid）".to_string());
        }
        return Err(format!("Minecraft 登录失败: HTTP {} {}", status.as_u16(), text.chars().take(200).collect::<String>()));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("解析 Minecraft 响应失败: {e}"))?;
    let access_token = v.get("access_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let expires_in = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(86400);
    if access_token.is_empty() {
        return Err("Minecraft 未返回访问令牌".to_string());
    }
    Ok(McToken { access_token, expires_in })
}

async fn check_entitlements(mc_access_token: &str) -> Result<(), String> {
    let client = auth_client()?;
    let resp = client
        .get(MC_ENTITLEMENTS_URL)
        .header("Authorization", format!("Bearer {mc_access_token}"))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("连接 Minecraft 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.as_u16() == 401 {
        return Err("Minecraft 登录令牌无效，请重新登录".to_string());
    }
    if !status.is_success() {
        return Err(format!("查询游戏拥有状态失败: HTTP {}", status.as_u16()));
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let items = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    if items.is_empty() {
        return Err("该 Microsoft 账号未拥有 Minecraft Java 版（未检测到游戏授权）".to_string());
    }
    Ok(())
}

struct McProfile {
    id: String,
    name: String,
    skin_url: String,
}

async fn fetch_profile(mc_access_token: &str) -> Result<McProfile, String> {
    let client = auth_client()?;
    let resp = client
        .get(MC_PROFILE_URL)
        .header("Authorization", format!("Bearer {mc_access_token}"))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("连接 Minecraft 服务失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.as_u16() == 404 {
        return Err("该账号没有 Minecraft 角色档案（可能未购买游戏，或尚未创建角色名）".to_string());
    }
    if !status.is_success() {
        return Err(format!("获取 Minecraft 档案失败: HTTP {}", status.as_u16()));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("解析档案失败: {e}"))?;
    let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if id.is_empty() || name.is_empty() {
        return Err("Minecraft 档案数据不完整".to_string());
    }
    let mut skin_url = String::new();
    if let Some(skins) = v.get("skins").and_then(|x| x.as_array()) {
        for skin in skins {
            let state = skin.get("state").and_then(|x| x.as_str()).unwrap_or("");
            let url = skin.get("url").and_then(|x| x.as_str()).unwrap_or("");
            if url.is_empty() {
                continue;
            }
            if state == "ACTIVE" || skin_url.is_empty() {
                skin_url = url.to_string();
            }
        }
    }
    Ok(McProfile { id, name, skin_url })
}

const AVATAR_SIZE: usize = 192;

/// 把任意分辨率的皮肤规范化为 64×64 RGBA（兼容 64×32 旧皮肤与高清倍数），
/// 并按 skinview-utils 的规则清理全不透明旧皮肤的外层帽子区域。
fn normalize_skin_for_avatar(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let (w_us, h_us) = (w as usize, h as usize);
    if w_us < 32 || h_us < 16 {
        return None;
    }
    let src = rgba.as_raw();
    let mut out = vec![0u8; 64 * 64 * 4];
    let scale = if w_us % 64 == 0 && (h_us == 32 * (w_us / 64) || h_us == 64 * (w_us / 64)) {
        w_us / 64
    } else {
        0
    };
    let mut legacy = false;
    if scale > 0 {
        legacy = h_us < 64 * scale;
        let rows = if legacy { 32 } else { 64 };
        for oy in 0..rows {
            for ox in 0..64 {
                let si = ((oy * scale) * w_us + ox * scale) * 4;
                let di = (oy * 64 + ox) * 4;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    } else {
        for oy in 0..64 {
            for ox in 0..64 {
                let sx = (ox * w_us / 64).min(w_us - 1);
                let sy = (oy * h_us / 64).min(h_us - 1);
                let si = (sy * w_us + sx) * 4;
                let di = (oy * 64 + ox) * 4;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
    let rows = if legacy { 32 } else { 64 };
    let has_transparency = (0..rows).any(|y| (0..64).any(|x| out[(y * 64 + x) * 4 + 3] != 255));
    if !has_transparency {
        const HAT_CLEAR: &[(usize, usize, usize, usize)] = &[
            (40, 0, 8, 8),
            (48, 0, 8, 8),
            (32, 8, 8, 8),
            (40, 8, 8, 8),
            (48, 8, 8, 8),
            (56, 8, 8, 8),
        ];
        for &(x, y, w, h) in HAT_CLEAR {
            for yy in y..y + h {
                let start = (yy * 64 + x) * 4;
                out[start..start + w * 4].fill(0);
            }
        }
    }
    Some(out)
}

fn render_3d_avatar(skin: &[u8]) -> Option<image::RgbaImage> {
    let mut renderer = nx_walker::Renderer::new(AVATAR_SIZE, AVATAR_SIZE);
    let mut buf = Vec::new();
    renderer.render_avatar_into(skin, &mut buf);
    image::RgbaImage::from_raw(AVATAR_SIZE as u32, AVATAR_SIZE as u32, buf)
}

/// 下载皮肤并渲染正面 3D 皮肤头像（含外层头发/头饰），保存到 `minecraft/avatars/<uuid>-avatar3d.png`。
pub async fn download_avatar(data_dir: &Path, uuid: &str, skin_url: &str) -> Option<String> {
    if skin_url.trim().is_empty() || uuid.trim().is_empty() {
        return None;
    }
    let client = auth_client().ok()?;
    let bytes = client.get(skin_url).send().await.ok()?.bytes().await.ok()?;
    let skin = normalize_skin_for_avatar(&bytes)?;
    let avatar = render_3d_avatar(&skin)?;
    let dir = config::avatars_dir(data_dir);
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{uuid}-avatar3d.png"));
    avatar.save(&path).ok()?;
    Some(path.to_string_lossy().to_string())
}

/// 把旧版本缓存的 2D 头像升级成 3D 头像；返回是否有账号被更新。
pub async fn upgrade_legacy_avatars(data_dir: &Path) -> bool {
    let mut file = config::load_accounts(data_dir);
    let mut changed = false;
    for account in file.accounts.iter_mut() {
        if account.kind == "offline" || account.skin_url.trim().is_empty() {
            continue;
        }
        let is_3d = account.avatar_path.ends_with("-avatar3d.png")
            && Path::new(&account.avatar_path).is_file();
        if is_3d {
            continue;
        }
        if let Some(path) = download_avatar(data_dir, &account.uuid, &account.skin_url).await {
            account.avatar_path = path;
            changed = true;
        }
    }
    if changed {
        let _ = config::save_accounts(data_dir, &file);
    }
    changed
}

/// 用 refresh_token 换新令牌并重新走 Xbox → Minecraft 流程。
pub async fn refresh_microsoft(
    app: Option<&crate::host::AppContext>,
    data_dir: &Path,
    client_id: &str,
    account: &Account,
) -> Result<Account, String> {
    if account.refresh_token.is_empty() {
        return Err("登录已过期，请重新登录 Microsoft 账号".to_string());
    }
    let client = auth_client()?;
    let token: OAuthToken = post_form_json(
        &client,
        TOKEN_URL,
        &[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", account.refresh_token.as_str()),
            ("scope", SCOPE),
        ],
    )
    .await
    .map_err(|e| format!("{e}（请重新登录 Microsoft 账号）"))?;
    if token.access_token.is_empty() {
        return Err("刷新 Microsoft 令牌失败，请重新登录".to_string());
    }
    let xbl = xbox_authenticate(&token.access_token).await?;
    let xsts = xsts_authorize(&xbl.token).await?;
    let uhs = if xsts.uhs.is_empty() { xbl.uhs.clone() } else { xsts.uhs.clone() };
    let mc = minecraft_login(&uhs, &xsts.token).await?;
    let profile = fetch_profile(&mc.access_token).await?;
    let mut updated = account.clone();
    updated.access_token = mc.access_token.clone();
    if !token.refresh_token.is_empty() {
        updated.refresh_token = token.refresh_token;
    }
    updated.expires_at = now_ms() + (mc.expires_in.max(60) as i64) * 1000;
    updated.xuid = xbl.xuid.clone();
    updated.name = profile.name.clone();
    updated.skin_url = profile.skin_url.clone();
    if let Some(path) = download_avatar(data_dir, &updated.uuid, &updated.skin_url).await {
        updated.avatar_path = path;
    }
    upsert_account(data_dir, updated.clone(), false)?;
    let _ = app;
    Ok(updated)
}

fn auth_server_url(server: &str) -> String {
    let trimmed = server.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        config::LITTLESKIN_AUTH_SERVER.to_string()
    } else {
        trimmed.to_string()
    }
}

fn yggdrasil_error(prefix: &str, status: reqwest::StatusCode, text: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(text).ok();
    let raw = parsed
        .as_ref()
        .and_then(|v| v.get("errorMessage"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let lower = raw.to_lowercase();
    if lower.contains("invalid credentials")
        || lower.contains("invalid username or password")
        || lower.contains("账号或密码")
    {
        return format!("{prefix}：账号或密码错误");
    }
    if lower.contains("invalid token")
        || lower.contains("expired")
        || (status.as_u16() == 403 && lower.contains("token"))
    {
        return format!("{prefix}：登录已过期，请重新登录");
    }
    if !raw.is_empty() {
        return format!("{prefix}：{raw}");
    }
    match status.as_u16() {
        403 => format!("{prefix}：账号或密码错误或登录已过期"),
        _ => format!("{prefix}：HTTP {}", status.as_u16()),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(default)]
struct YggdrasilProfile {
    id: String,
    name: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct YggdrasilSession {
    access_token: String,
    #[allow(dead_code)]
    client_token: String,
    selected_profile: Option<YggdrasilProfile>,
    available_profiles: Vec<YggdrasilProfile>,
}

async fn yggdrasil_authenticate(
    client: &reqwest::Client,
    server: &str,
    username: &str,
    password: &str,
) -> Result<YggdrasilSession, String> {
    let server = auth_server_url(server);
    let resp = client
        .post(format!("{server}/authserver/authenticate"))
        .header("Accept", "application/json")
        .json(&json!({
            "username": username,
            "password": password,
            "agent": { "name": "Minecraft", "version": 1 }
        }))
        .send()
        .await
        .map_err(|e| format!("连接 LittleSkin 失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(yggdrasil_error("LittleSkin 登录失败", status, &text));
    }
    serde_json::from_str::<YggdrasilSession>(&text)
        .map_err(|e| format!("解析 LittleSkin 登录响应失败: {e}"))
}

async fn yggdrasil_refresh(
    client: &reqwest::Client,
    server: &str,
    access_token: &str,
    bind: Option<(&str, &str)>,
) -> Result<YggdrasilSession, String> {
    let server = auth_server_url(server);
    let mut body = json!({ "accessToken": access_token });
    if let Some((id, name)) = bind {
        body["selectedProfile"] = json!({ "id": id, "name": name });
    }
    let resp = client
        .post(format!("{server}/authserver/refresh"))
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 LittleSkin 失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(yggdrasil_error("刷新 LittleSkin 登录失败", status, &text));
    }
    let session: YggdrasilSession = serde_json::from_str(&text)
        .map_err(|e| format!("解析 LittleSkin 刷新响应失败: {e}"))?;
    if session.access_token.trim().is_empty() {
        return Err("LittleSkin 未返回新的访问令牌".to_string());
    }
    Ok(session)
}

async fn yggdrasil_validate(
    client: &reqwest::Client,
    server: &str,
    access_token: &str,
) -> Result<bool, String> {
    let server = auth_server_url(server);
    let resp = client
        .post(format!("{server}/authserver/validate"))
        .header("Accept", "application/json")
        .json(&json!({ "accessToken": access_token }))
        .send()
        .await
        .map_err(|e| format!("连接 LittleSkin 失败: {e}"))?;
    Ok(resp.status().is_success())
}

async fn fetch_yggdrasil_profile(
    client: &reqwest::Client,
    server: &str,
    id: &str,
) -> Result<McProfile, String> {
    let server = auth_server_url(server);
    let resp = client
        .get(format!("{server}/sessionserver/session/minecraft/profile/{}", id.trim()))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("连接 LittleSkin 失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.as_u16() == 204 || status.as_u16() == 404 {
        return Err("LittleSkin 未找到该游戏角色".to_string());
    }
    if !status.is_success() {
        return Err(yggdrasil_error("获取 LittleSkin 角色档案失败", status, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("解析角色档案失败: {e}"))?;
    let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    if id.is_empty() || name.is_empty() {
        return Err("LittleSkin 角色档案数据不完整".to_string());
    }
    let mut skin_url = String::new();
    if let Some(props) = v.get("properties").and_then(|x| x.as_array()) {
        for prop in props {
            if prop.get("name").and_then(|x| x.as_str()) != Some("textures") {
                continue;
            }
            let Some(value) = prop.get("value").and_then(|x| x.as_str()) else { continue };
            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(value) else { continue };
            let Ok(decoded) = String::from_utf8(bytes) else { continue };
            let Ok(textures) = serde_json::from_str::<serde_json::Value>(&decoded) else { continue };
            if let Some(url) = textures.pointer("/textures/SKIN/url").and_then(|x| x.as_str()) {
                if !url.trim().is_empty() {
                    skin_url = url.to_string();
                    break;
                }
            }
        }
    }
    Ok(McProfile { id, name, skin_url })
}

async fn finalize_littleskin_account(
    data_dir: &Path,
    server: &str,
    username: &str,
    access_token: &str,
    profile_id: &str,
) -> Result<Account, String> {
    let server = auth_server_url(server);
    let client = auth_client()?;
    let profile = fetch_yggdrasil_profile(&client, &server, profile_id).await?;
    let mut account = Account {
        id: format!("littleskin:{}", profile.id),
        kind: "littleskin".to_string(),
        name: profile.name.clone(),
        uuid: profile.id.clone(),
        access_token: access_token.to_string(),
        refresh_token: String::new(),
        expires_at: 0,
        xuid: String::new(),
        skin_url: profile.skin_url.clone(),
        avatar_path: String::new(),
        added_at: now_ms(),
        auth_server: server,
        auth_account: username.to_string(),
    };
    if let Some(path) = download_avatar(data_dir, &account.uuid, &account.skin_url).await {
        account.avatar_path = path;
    }
    upsert_account(data_dir, account.clone(), true)?;
    Ok(account)
}

/// LittleSkin（Yggdrasil）账号密码登录。多角色时返回候选列表等待选择。
pub async fn littleskin_login(
    data_dir: &Path,
    username: &str,
    password: &str,
) -> Result<ThirdPartyLoginOutcome, String> {
    let username = username.trim();
    if username.is_empty() {
        return Err("请输入 LittleSkin 邮箱或角色名".to_string());
    }
    if password.is_empty() {
        return Err("请输入 LittleSkin 密码".to_string());
    }
    clear_pending_third_party();
    let server = config::LITTLESKIN_AUTH_SERVER.to_string();
    let client = auth_client()?;
    let session = yggdrasil_authenticate(&client, &server, username, password).await?;
    let access_token = session.access_token;
    if access_token.trim().is_empty() {
        return Err("LittleSkin 未返回访问令牌".to_string());
    }
    if let Some(selected) = session.selected_profile.filter(|p| !p.id.trim().is_empty()) {
        let account = finalize_littleskin_account(data_dir, &server, username, &access_token, &selected.id).await?;
        return Ok(ThirdPartyLoginOutcome {
            status: "success".to_string(),
            account: Some(account.view(true)),
            profiles: Vec::new(),
        });
    }
    let profiles: Vec<ThirdPartyProfile> = session
        .available_profiles
        .into_iter()
        .filter(|p| !p.id.trim().is_empty() && !p.name.trim().is_empty())
        .map(|p| ThirdPartyProfile { id: p.id, name: p.name })
        .collect();
    if profiles.is_empty() {
        return Err("该 LittleSkin 账号下没有可用的游戏角色".to_string());
    }
    if profiles.len() == 1 {
        let p = profiles[0].clone();
        let bound = yggdrasil_refresh(&client, &server, &access_token, Some((&p.id, &p.name)))
            .await
            .map_err(|e| format!("{e}（绑定角色失败，请重试）"))?;
        let account = finalize_littleskin_account(data_dir, &server, username, &bound.access_token, &p.id).await?;
        return Ok(ThirdPartyLoginOutcome {
            status: "success".to_string(),
            account: Some(account.view(true)),
            profiles: Vec::new(),
        });
    }
    if let Ok(mut cur) = PENDING_THIRD_PARTY.lock() {
        *cur = Some(PendingThirdParty {
            auth_server: server,
            username: username.to_string(),
            access_token,
            profiles: profiles.clone(),
        });
    }
    Ok(ThirdPartyLoginOutcome {
        status: "select".to_string(),
        account: None,
        profiles,
    })
}

/// 完成 LittleSkin 多角色选择：绑定所选角色并保存账号。
pub async fn littleskin_select(data_dir: &Path, profile_id: &str) -> Result<Account, String> {
    let pending = PENDING_THIRD_PARTY
        .lock()
        .ok()
        .and_then(|g| g.as_ref().cloned())
        .ok_or_else(|| "登录会话已过期，请重新登录 LittleSkin".to_string())?;
    let profile = pending
        .profiles
        .iter()
        .find(|p| p.id == profile_id || p.id.eq_ignore_ascii_case(profile_id))
        .cloned()
        .ok_or_else(|| "所选 LittleSkin 角色不存在".to_string())?;
    let client = auth_client()?;
    let bound = yggdrasil_refresh(
        &client,
        &pending.auth_server,
        &pending.access_token,
        Some((&profile.id, &profile.name)),
    )
    .await?;
    let account = finalize_littleskin_account(
        data_dir,
        &pending.auth_server,
        &pending.username,
        &bound.access_token,
        &profile.id,
    )
    .await?;
    clear_pending_third_party();
    Ok(account)
}

/// 刷新 LittleSkin 账号令牌与角色档案。
pub async fn refresh_littleskin(data_dir: &Path, account: &Account) -> Result<Account, String> {
    let server = auth_server_url(&account.auth_server);
    if account.access_token.trim().is_empty() {
        return Err("LittleSkin 登录已过期，请在账户页重新登录".to_string());
    }
    let client = auth_client()?;
    let session = yggdrasil_refresh(&client, &server, &account.access_token, None)
        .await
        .map_err(|e| format!("{e}（请在账户页重新登录 LittleSkin 账号）"))?;
    let profile_id = session
        .selected_profile
        .as_ref()
        .map(|p| p.id.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| account.uuid.clone());
    let profile = fetch_yggdrasil_profile(&client, &server, &profile_id).await?;
    let mut updated = account.clone();
    updated.access_token = session.access_token;
    updated.auth_server = server;
    updated.uuid = profile.id.clone();
    updated.name = profile.name.clone();
    updated.skin_url = profile.skin_url.clone();
    updated.expires_at = 0;
    if let Some(path) = download_avatar(data_dir, &updated.uuid, &updated.skin_url).await {
        updated.avatar_path = path;
    }
    upsert_account(data_dir, updated.clone(), false)?;
    Ok(updated)
}

/// 启动前确保账号令牌有效；离线账号直接返回。
pub async fn ensure_account_token(
    app: &crate::host::AppContext,
    data_dir: &Path,
    client_id: &str,
    account: &Account,
) -> Result<Account, String> {
    if account.kind == "microsoft" {
        let expiring = account.access_token.is_empty() || account.expires_at - now_ms() < 5 * 60 * 1000;
        return if expiring {
            refresh_microsoft(Some(app), data_dir, client_id, account).await
        } else {
            Ok(account.clone())
        };
    }
    if account.kind == "littleskin" {
        if account.access_token.trim().is_empty() {
            return refresh_littleskin(data_dir, account).await;
        }
        let client = auth_client()?;
        let server = auth_server_url(&account.auth_server);
        let valid = match yggdrasil_validate(&client, &server, &account.access_token).await {
            Ok(valid) => valid,
            Err(_) => true,
        };
        return if valid {
            Ok(account.clone())
        } else {
            refresh_littleskin(data_dir, account).await
        };
    }
    Ok(account.clone())
}

pub fn validate_offline_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("请输入离线用户名".to_string());
    }
    if !(1..=16).contains(&name.chars().count()) {
        return Err("离线用户名长度需为 1-16 个字符".to_string());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("离线用户名只能包含字母、数字和下划线".to_string());
    }
    Ok(name.to_string())
}

pub fn offline_login(data_dir: &Path, name: &str) -> Result<Account, String> {
    let name = validate_offline_name(name)?;
    let uuid = offline_uuid(&name);
    let account = Account {
        id: uuid.clone(),
        kind: "offline".to_string(),
        name,
        uuid,
        access_token: "0".to_string(),
        refresh_token: String::new(),
        expires_at: 0,
        xuid: String::new(),
        skin_url: String::new(),
        avatar_path: String::new(),
        added_at: now_ms(),
        auth_server: String::new(),
        auth_account: String::new(),
    };
    upsert_account(data_dir, account.clone(), true)?;
    Ok(account)
}

pub fn account_views(data_dir: &Path) -> (Vec<AccountView>, String) {
    let file: AccountsFile = config::load_accounts(data_dir);
    let views = file
        .accounts
        .iter()
        .map(|a| {
            let mut view = a.view(a.id == file.active_id);
            if !view.avatar_path.is_empty() && !view.avatar_path.ends_with("-avatar3d.png") {
                view.avatar_path.clear();
            }
            view
        })
        .collect();
    (views, file.active_id)
}

const AUTHLIB_LATEST_URLS: [&str; 2] = [
    "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/artifact/latest.json",
    "https://authlib-injector.yushi.moe/artifact/latest.json",
];

/// 确保 authlib-injector 已缓存到 `minecraft/cache/authlib-injector.jar`。
pub async fn ensure_authlib_injector(data_dir: &Path) -> Result<PathBuf, String> {
    let dir = config::cache_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建缓存目录失败: {e}"))?;
    let path = dir.join("authlib-injector.jar");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 100_000 {
            return Ok(path);
        }
    }
    let client = auth_client()?;
    let mut last_err = String::new();
    for meta_url in AUTHLIB_LATEST_URLS {
        let meta_resp = match client.get(meta_url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("获取版本信息失败: HTTP {}", r.status().as_u16());
                continue;
            }
            Err(e) => {
                last_err = format!("获取版本信息失败: {e}");
                continue;
            }
        };
        let meta: serde_json::Value = match meta_resp.json().await {
            Ok(v) => v,
            Err(e) => {
                last_err = format!("解析版本信息失败: {e}");
                continue;
            }
        };
        let download_url = meta
            .get("download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if download_url.is_empty() {
            last_err = "缺少 authlib-injector 下载地址".to_string();
            continue;
        }
        let expected_sha = meta
            .pointer("/checksums/sha256")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let resp = match client.get(&download_url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("下载 authlib-injector 失败: HTTP {}", r.status().as_u16());
                continue;
            }
            Err(e) => {
                last_err = format!("下载 authlib-injector 失败: {e}");
                continue;
            }
        };
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                last_err = format!("读取 authlib-injector 失败: {e}");
                continue;
            }
        };
        if bytes.len() < 100_000 {
            last_err = "authlib-injector 文件无效".to_string();
            continue;
        }
        if !expected_sha.is_empty() {
            let digest = Sha256::digest(&bytes[..]);
            let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            if actual != expected_sha {
                last_err = "authlib-injector 校验失败".to_string();
                continue;
            }
        }
        let tmp = dir.join("authlib-injector.jar.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("保存 authlib-injector 失败: {e}"))?;
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        std::fs::rename(&tmp, &path).map_err(|e| format!("保存 authlib-injector 失败: {e}"))?;
        return Ok(path);
    }
    Err(format!("下载 authlib-injector 失败：{last_err}"))
}

/// 获取认证服务器元数据（用于 `-Dauthlibinjector.yggdrasil.prefetched`），失败时回退本地缓存。
pub async fn fetch_auth_server_metadata(data_dir: &Path, server: &str) -> Result<String, String> {
    let server = auth_server_url(server);
    let cache_path = config::cache_dir(data_dir).join("authlib-metadata.json");
    let client = auth_client()?;
    let fetched: Result<String, String> = async {
        let resp = client
            .get(&server)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("连接认证服务器失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("认证服务器返回 HTTP {}", resp.status().as_u16()));
        }
        let text = resp
            .text()
            .await
            .map_err(|e| format!("读取认证服务器信息失败: {e}"))?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("解析认证服务器信息失败: {e}"))?;
        serde_json::to_string(&value).map_err(|e| format!("序列化认证服务器信息失败: {e}"))
    }
    .await;
    match fetched {
        Ok(meta) => {
            if let Some(parent) = cache_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&cache_path, &meta);
            Ok(meta)
        }
        Err(e) => {
            if let Ok(cached) = std::fs::read_to_string(&cache_path) {
                if !cached.trim().is_empty() {
                    return Ok(cached);
                }
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_base64url() {
        // RFC 7636 附录 B 示例
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(pkce_challenge(verifier), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(!generate_verifier().is_empty());
    }

    #[test]
    fn offline_name_validation() {
        assert_eq!(validate_offline_name(" Steve_01 ").unwrap(), "Steve_01");
        assert!(validate_offline_name("").is_err());
        assert!(validate_offline_name("a b").is_err());
        assert!(validate_offline_name("12345678901234567").is_err());
        assert!(offline_login(&std::env::temp_dir().join(format!("nexbox-mc-off-{}", uuid::Uuid::new_v4())), "Steve_01").is_ok());
    }

    #[test]
    fn xsts_error_messages_are_readable() {
        assert!(xsts_error_message(2148916233).contains("Xbox"));
        assert!(xsts_error_message(2148916238).contains("家庭组"));
        assert!(xsts_error_message(123).contains("123"));
    }
}
