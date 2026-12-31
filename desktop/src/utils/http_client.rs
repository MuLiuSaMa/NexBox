use std::sync::Mutex;

/// 当前系统代理配置指纹。来源与 reqwest 0.11 系统代理优先级一致：
/// 环境变量优先，其次 Windows 注册表 Internet Settings。
pub fn system_proxy_fingerprint() -> String {
    let mut fingerprint = String::new();
    for key in [
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            fingerprint.push_str(key);
            fingerprint.push('=');
            fingerprint.push_str(&value);
            fingerprint.push('\n');
        }
    }
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        if let Ok(inet) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        {
            let enabled: u32 = inet.get_value("ProxyEnable").unwrap_or(0);
            let server: String = inet.get_value("ProxyServer").unwrap_or_default();
            let bypass: String = inet.get_value("ProxyOverride").unwrap_or_default();
            fingerprint.push_str(&format!("win={enabled}|{server}|{bypass}"));
        }
    }
    fingerprint
}

/// 按系统代理状态缓存可克隆的 HTTP 客户端：代理开关变化后自动用新系统代理重建。
/// 常驻复用的客户端（OnceLock/静态字段）不会随新建 Client 重新读取系统代理，
/// 关闭代理后若不重建会继续连接已失效的代理端口（os error 10061）。
pub struct ProxyAwareClient<T: Clone + Send + 'static> {
    inner: Mutex<Option<(String, T)>>,
    build: fn() -> T,
}

impl<T: Clone + Send + 'static> ProxyAwareClient<T> {
    pub const fn new(build: fn() -> T) -> Self {
        Self {
            inner: Mutex::new(None),
            build,
        }
    }

    pub fn get(&self) -> T {
        let fingerprint = system_proxy_fingerprint();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_fingerprint, client)) = guard.as_ref() {
            if *cached_fingerprint == fingerprint {
                return client.clone();
            }
        }
        let client = (self.build)();
        *guard = Some((fingerprint, client.clone()));
        client
    }
}
