//! Image loading & caching on Rune's `ImageCache` (off-thread decode + GPU page cache).
//! Bounded both by entry count and by retained decoded pixel bytes so browsing many
//! covers/wallpapers cannot pin hundreds of megabytes in the process.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine;
use rune::{Image, ImageCache, Pixels, Waker};

/// Maximum retained entries (covers many small icons cheaply).
const MAX_ENTRIES: usize = 160;
/// Maximum retained decoded RGBA pixel bytes (CPU-side `Pixels` kept alive by cached `Image`s).
const MAX_BYTES: usize = 48 * 1024 * 1024;

struct Store {
    map: HashMap<String, Image>,
    sizes: HashMap<String, usize>,
    order: Vec<String>,
    total_bytes: usize,
}

pub struct ImgCache {
    cache: ImageCache,
    store: Mutex<Store>,
    inflight: Mutex<HashMap<String, bool>>,
    waker: Waker,
}

static GLOBAL: OnceLock<Arc<ImgCache>> = OnceLock::new();
static HTTP_CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();

fn http_client() -> Option<&'static reqwest::Client> {
    HTTP_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .user_agent("Mozilla/5.0")
                .build()
                .ok()
        })
        .as_ref()
}

impl ImgCache {
    pub fn global() -> Option<Arc<ImgCache>> {
        GLOBAL.get().cloned()
    }

    pub fn init(waker: Waker) -> Arc<ImgCache> {
        if let Some(existing) = GLOBAL.get() {
            return existing.clone();
        }
        let cache = Arc::new(Self {
            cache: ImageCache::new(waker.clone()),
            store: Mutex::new(Store {
                map: HashMap::new(),
                sizes: HashMap::new(),
                order: Vec::new(),
                total_bytes: 0,
            }),
            inflight: Mutex::new(HashMap::new()),
            waker,
        });
        let _ = GLOBAL.set(cache.clone());
        cache
    }

    fn insert(&self, key: &str, img: Image) -> Pixels {
        let px = img.pixels().clone();
        let (w, h) = px.size();
        let bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        let mut evicted: Vec<Image> = Vec::new();
        {
            let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(old) = st.map.remove(key) {
                evicted.push(old);
            }
            if let Some(old_sz) = st.sizes.remove(key) {
                st.total_bytes = st.total_bytes.saturating_sub(old_sz);
            }
            st.order.retain(|k| k != key);
            st.map.insert(key.to_string(), img);
            st.sizes.insert(key.to_string(), bytes);
            st.order.push(key.to_string());
            st.total_bytes = st.total_bytes.saturating_add(bytes);

            while st.order.len() > 1 && (st.order.len() > MAX_ENTRIES || st.total_bytes > MAX_BYTES) {
                let old_key = st.order.remove(0);
                if let Some(old_img) = st.map.remove(&old_key) {
                    evicted.push(old_img);
                }
                if let Some(sz) = st.sizes.remove(&old_key) {
                    st.total_bytes = st.total_bytes.saturating_sub(sz);
                }
            }
        }
        drop(evicted);
        px
    }

    /// 隐藏/最小化时放弃本地/内嵌大图的已解码缓存（壁纸、preset、data URI 等），释放 CPU `Pixels` 与 Rune 图集；
    /// `url:` 远程图保留，避免恢复窗口时重新走网络下载。
    pub fn clear_local_retained(&self) {
        let mut evicted: Vec<Image> = Vec::new();
        if let Ok(mut st) = self.store.lock() {
            let keep_keys: Vec<String> = st
                .order
                .iter()
                .filter(|k| k.starts_with("url:"))
                .cloned()
                .collect();
            let mut keep_map = HashMap::new();
            let mut keep_sizes = HashMap::new();
            let mut total = 0usize;
            for key in keep_keys {
                if let Some(img) = st.map.remove(&key) {
                    let sz = st.sizes.remove(&key).unwrap_or(0);
                    total += sz;
                    keep_map.insert(key.clone(), img);
                    keep_sizes.insert(key, sz);
                }
            }
            evicted.extend(st.map.drain().map(|(_, v)| v));
            st.sizes.clear();
            st.map = keep_map;
            st.sizes = keep_sizes;
            st.order.retain(|k| k.starts_with("url:"));
            st.total_bytes = total;
        }
        drop(evicted);
    }

    pub fn cached(&self, key: &str) -> Option<Pixels> {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let px = st.map.get(key).map(|img| img.pixels().clone())?;
        if let Some(pos) = st.order.iter().position(|k| k == key) {
            if pos + 1 != st.order.len() {
                let k = st.order.remove(pos);
                st.order.push(k);
            }
        }
        Some(px)
    }

    pub fn file(&self, path: &str, size_pt: f32) -> Option<Pixels> {
        if path.is_empty() {
            return None;
        }
        let clean = path.strip_prefix("file:///").unwrap_or(path).replace('/', "\\");
        let clean = if clean.len() > 3 && clean.starts_with('\\') && clean.chars().nth(1) == Some(':') {
            clean[1..].to_string()
        } else {
            clean
        };
        let key = format!("file:{}:{}", clean.to_lowercase(), size_pt as u32);
        if let Some(px) = self.cached(&key) {
            return Some(px);
        }
        let img = self.cache.file(&clean, size_pt.max(16.0), 2.0);
        Some(self.insert(&key, img))
    }

    pub fn bytes(&self, key: &str, bytes: impl Into<Arc<[u8]>>, size_pt: f32) -> Option<Pixels> {
        if let Some(px) = self.cached(key) {
            return Some(px);
        }
        let bytes = bytes.into();
        if bytes.is_empty() {
            return None;
        }
        let img = self.cache.load_scaled(bytes, size_pt.max(16.0), 2.0);
        Some(self.insert(key, img))
    }

    pub fn svg_bytes(&self, key: &str, bytes: impl Into<Arc<[u8]>>, size_pt: f32) -> Option<Pixels> {
        if let Some(px) = self.cached(key) {
            return Some(px);
        }
        let img = self.cache.svg(bytes.into(), size_pt.max(16.0), 2.0);
        Some(self.insert(key, img))
    }

    /// Loads from a local path, `file://`, `data:image/...;base64,...`, or remote `http(s)://` URL.
    /// Returns `Some(Pixels)` immediately for local/cached content; for uncached remote URLs starts
    /// an async fetch and wakes the UI when decoded.
    pub fn resolve(&self, src: &str, size_pt: f32) -> Option<Pixels> {
        if src.is_empty() {
            return None;
        }
        if let Some(b64) = src.strip_prefix("data:image/").and_then(|s| s.split_once(";base64,").map(|x| x.1)) {
            let key = format!("data:{}:{}", hash_str(src), size_pt as u32);
            if let Some(px) = self.cached(&key) {
                return Some(px);
            }
            if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) {
                return self.bytes(&key, raw, size_pt);
            }
            return None;
        }
        if src.starts_with("http://") || src.starts_with("https://") {
            let key = format!("url:{}:{}", src, size_pt as u32);
            if let Some(px) = self.cached(&key) {
                return Some(px);
            }
            let mut inflight = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            if inflight.contains_key(&key) {
                return None;
            }
            inflight.insert(key.clone(), true);
            drop(inflight);
            let waker = self.waker.clone();
            let src_owned = src.to_string();
            nexbox_lib::host::enter_tokio_runtime();
            tokio::spawn(async move {
                let fetched = match http_client() {
                    Some(client) => match client.get(src_owned).send().await {
                        Ok(resp) => resp.bytes().await.ok().map(|b| b.to_vec()),
                        Err(_) => None,
                    },
                    None => None,
                };
                if let Some(global) = GLOBAL.get() {
                    if let Some(bytes) = fetched {
                        let img = global.cache.load_scaled(Arc::<[u8]>::from(bytes), size_pt.max(16.0), 2.0);
                        global.insert(&key, img);
                    }
                    global.inflight.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                    (waker)();
                }
            });
            return None;
        }
        self.file(src, size_pt)
    }
}

fn hash_str(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
