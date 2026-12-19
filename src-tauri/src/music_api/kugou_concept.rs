//! 酷狗概念版（platform=lite）登录、设备与签到/VIP 领取。
//!
//! 协议对照 MoeKoeMusic 使用的 `MakcRe/KuGouMusicApi@43136d7`：
//! - lite appid=3116 / clientver=11440，Android/Web 签名盐与标准版不同；
//! - 登录接口含手机验证码、账号密码、扫码；登录返回 secu_params 需用本次 AES key 解密；
//! - 福利接口为 /youth/v1/* 与 kugouvip /v1/get_union_vip?busi_type=concept。
//! 搜索/歌单/播放等复用 `kugou.rs`，仅 cookie 来自本平台。

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aes::{Aes128, Aes256};
use base64::Engine;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use num_bigint::BigUint;
use rand::Rng;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use super::cookie;
use super::kugou;
use super::models::{LoginInfo, Playlist, Song, SongUrlResult};
use super::{cached_profile, load_provider_cookie, remember_profile, set_provider_cookie};

const PROVIDER: &str = "kugou_concept";
const LITE_APPID: &str = "3116";
const LITE_CLIENTVER: &str = "11440";
const SRCAPPID: &str = "2919";
const ANDROID_SALT_LITE: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
const WEB_SALT: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";
const DEFAULT_UA: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";
const MAC_FIXED: &str = "02:00:00:00:00:00";

// cryptoAesEncrypt 参数加密用的固定 key/iv（概念版登录）
const LITE_T2_KEY: &str = "fd14b35e3f81af3817a20ae7adae7020";
const LITE_T2_IV: &str = "17a20ae7adae7020";
const LITE_T1_KEY: &str = "5e4ef500e9597fe004bd09a46d8add98";
const LITE_T1_IV: &str = "04bd09a46d8add98";

// 账号密码登录的固定 t1/t2/t3
const PWD_T1: &str = "562a6f12a6e803453647d16a08f5f0c2ff7eee692cba2ab74cc4c8ab47fc467561a7c6b586ce7dc46a63613b246737c03a1dc8f8d162d8ce1d2c71893d19f1d4b797685a4c6d3d81341cbde65e488c4829a9b4d42ef2df470eb102979fa5adcdd9b4eecfea8b909ff7599abeb49867640f10c3c70fc444effca9d15db44a9a6c907731e2bb0f22cd9b3536380169995693e5f0e2424e3378097d3813186e3fe96bbe7023808a0981b4e2b6135a76faac";
const PWD_T2: &str = "31c4daf4cf480169ccea1cb7d4a209295865a9d2b788510301694db229b87807469ea0d41b4d4b9173c2151da7294aeebfc9738df154bbdf11a4e117bb5dff6a3af8ce5ce333e681c1f29a44038f27567d58992eb81283e080778ac77db1400fdf49b7cf7e26be2e5af4da7830cc3be4";
const PWD_T3: &str = "MCwwLDAsMCwwLDAsMCwwLDA=";

// 概念版 RSA 公钥（DER 解析后的 modulus / exponent）
const LITE_RSA_N: &str = "C40A2D0DA76511F3BB1CC2BBD3AFBD8BEA83B4D6B05B6C13EB8920C53F1AF7679B32BA0D0EDB843240EF1B836EFED3EE240734C14C1399FD6594D16AF22F52525D14D72E0155C6DCC8638D4F7BB94F3A0B1F4C29F991972F2A160A25EB0A9E724336BE7F69BBD319FFAB1C6DD8470B021DC434F3FABA89F4A2A01B33BDBDD08B";
const LITE_RSA_E: u32 = 65537;

// ============================================================
//  基础工具 / 加密
// ============================================================

fn md5_hex(data: &[u8]) -> String {
    use md5::{Digest, Md5};
    let mut h = Md5::new();
    h.update(data);
    format!("{:x}", h.finalize())
}

fn md5_hex_str(s: &str) -> String {
    md5_hex(s.as_bytes())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn random_from_chars(len: usize, chars: &[u8]) -> String {
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| chars[rng.gen_range(0..chars.len())] as char)
        .collect()
}

/// 对应 kugoumusicapi util.randomString：大写字母 + 数字
fn random_string(len: usize) -> String {
    random_from_chars(len, b"1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ")
}

fn random_string_lower(len: usize) -> String {
    random_from_chars(len, b"0123456789abcdefghijklmnopqrstuvwxyz")
}

fn calculate_mid(guid: &str) -> String {
    let digest = md5_hex_str(guid);
    BigUint::parse_bytes(digest.as_bytes(), 16)
        .map(|n| n.to_str_radix(10))
        .unwrap_or_else(|| digest)
}

type Aes256CbcEnc = cbc::Encryptor<Aes256>;
type Aes256CbcDec = cbc::Decryptor<Aes256>;
type Aes128CbcEnc = cbc::Encryptor<Aes128>;
type Aes128CbcDec = cbc::Decryptor<Aes128>;

fn aes128_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Result<Vec<u8>, String> {
    let enc = Aes128CbcEnc::new_from_slices(key, iv).map_err(|e| format!("AES 初始化失败: {e}"))?;
    Ok(enc.encrypt_padded_vec_mut::<Pkcs7>(plain))
}

fn aes128_cbc_decrypt(key: &[u8], iv: &[u8], ct: &[u8]) -> Result<Vec<u8>, String> {
    let dec = Aes128CbcDec::new_from_slices(key, iv).map_err(|e| format!("AES 初始化失败: {e}"))?;
    dec.decrypt_padded_vec_mut::<Pkcs7>(ct)
        .map_err(|_| "AES 解密失败".to_string())
}

/// 对应 playlistAesEncrypt：key = 6 位小写字母数字，MD5(key) 前后 16 位分别作 AES-128-CBC key/iv，输出 Base64
fn playlist_aes_encrypt(data: &str) -> Result<(String, String), String> {
    let key = random_from_chars(6, b"0123456789abcdefghijklmnopqrstuvwxyz");
    let md = md5_hex_str(&key);
    let k = &md.as_bytes()[..16];
    let iv = &md.as_bytes()[16..32];
    let ct = aes128_cbc_encrypt(k, iv, data.as_bytes())?;
    Ok((base64::engine::general_purpose::STANDARD.encode(ct), key))
}

fn playlist_aes_decrypt(b64: &str, key: &str) -> Result<String, String> {
    let md = md5_hex_str(key);
    let k = &md.as_bytes()[..16];
    let iv = &md.as_bytes()[16..32];
    let ct = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Base64 解码失败: {e}"))?;
    let pt = aes128_cbc_decrypt(k, iv, &ct)?;
    String::from_utf8(pt).map_err(|e| format!("解密结果非 UTF-8: {e}"))
}

// ============================================================
//  风控行为指纹（sid/edt，对照 kugoumusicapi generate_simulate）
// ============================================================

const FP_RSA_N: &str = "A16DBE625A3C00B78F4904CFD31045945984387BC10FDB52FACEC30657CA12EDD1CF3BD94DA5F526D61B5F8F80554AA3E80473F0833E08A072A8616F6C737F5BAE17C4D23EABBCF7E9A8C22F75532765B91BD302262B5CEA819B8AB7B83507E1684AB49C2FA1C41590BC26C815F940D88B6B2D46D253BCF56C703F6BE8E5426E0E5AF63E20A9D3AF23894CFB93D7234E5636C9F3004B2B2D83810AFDA4FA963E6110B46A51E4833D57C29AA3A3DA49D29839619B5F78B6F91CC82A1BD9531C6D2707556EA3E50CF956F61E3FC4805CE7A2E0BEBE1A225F2716DC1B8F85095544C5B86AECD2D63D1FFB57BD9DB675408AB86C56FE05BB645FA05F3EAF1ED61AAD";

fn sha256_bytes(data: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).to_vec()
}

fn mgf1_sha256(seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 32);
    let mut counter: u32 = 0;
    while out.len() < len {
        let mut input = seed.to_vec();
        input.extend_from_slice(&counter.to_be_bytes());
        out.extend_from_slice(&sha256_bytes(&input));
        counter += 1;
    }
    out.truncate(len);
    out
}

fn rsa_oaep_sha256_encrypt(n_hex: &str, msg: &[u8]) -> Result<Vec<u8>, String> {
    let n = BigUint::parse_bytes(n_hex.as_bytes(), 16).ok_or("OAEP 公钥无效")?;
    let k = (n.bits() as usize + 7) / 8;
    let hlen = 32usize;
    if msg.len() + 2 * hlen + 2 > k {
        return Err("OAEP 明文过长".into());
    }
    let lhash = sha256_bytes(b"");
    let mut db = Vec::with_capacity(k - hlen - 1);
    db.extend_from_slice(&lhash);
    db.resize(k - msg.len() - hlen - 1, 0);
    db.push(0x01);
    db.extend_from_slice(msg);
    let mut seed = [0u8; 32];
    for b in seed.iter_mut() {
        *b = rand::thread_rng().gen();
    }
    let db_mask = mgf1_sha256(&seed, k - hlen - 1);
    let masked_db: Vec<u8> = db.iter().zip(db_mask.iter()).map(|(a, b)| a ^ b).collect();
    let seed_mask = mgf1_sha256(&masked_db, hlen);
    let masked_seed: Vec<u8> = seed.iter().zip(seed_mask.iter()).map(|(a, b)| a ^ b).collect();
    let mut em = Vec::with_capacity(k);
    em.push(0x00);
    em.extend_from_slice(&masked_seed);
    em.extend_from_slice(&masked_db);
    let m = BigUint::from_bytes_be(&em);
    let c = m.modpow(&BigUint::from(LITE_RSA_E), &n);
    let mut bytes = c.to_bytes_be();
    if bytes.len() < k {
        let mut padded = vec![0u8; k - bytes.len()];
        padded.extend_from_slice(&bytes);
        bytes = padded;
    }
    Ok(bytes)
}

fn ri(min: i64, max: i64) -> i64 {
    if max <= min {
        return min;
    }
    rand::thread_rng().gen_range(min..=max)
}

fn generate_edt_data(start_x: i64, start_y: i64, end_x: i64, end_y: i64, mouse_points: i64) -> String {
    let sentinel: i64 = 0xffff_ffffi64 - ri(0, 19);
    let mut entries: Vec<String> = Vec::new();
    let f3 = |t: i64, i: i64, x: i64, y: i64| format!("3,{t},{i},{x},{y}");
    let f5 = |t: i64, i: i64| format!("5,{t},{i}");
    let f6 = |t: i64, i: i64, x: i64, y: i64| format!("6,{t},{i},{x},{y}");
    let fs3 = |i: i64, x: i64, y: i64| format!("3,{sentinel},{i},{x},{y}");
    let fs5 = |i: i64| format!("5,{sentinel},{i}");
    let fs6 = |i: i64, x: i64, y: i64| format!("6,{sentinel},{i},{x},{y}");
    let mut ts: i64 = 0;
    let mut ei: i64 = 0;
    entries.push(f5(0, 0));
    entries.push(fs5(0));
    entries.push(f5(0, 0));
    entries.push(fs5(0));
    ts += ri(5, 20);
    entries.push(f6(ts, ei, 750, 500));
    entries.push(fs6(ei, 750, 500));
    ei += 1;
    for _ in 0..3 {
        ts += ri(80, 600);
        entries.push(f5(ts, ei));
        entries.push(fs5(ei));
        ei += 1;
    }
    // 三阶贝塞尔轨迹
    let (sx, sy, ex, ey, n) = (
        start_x as f64,
        start_y as f64,
        end_x as f64,
        end_y as f64,
        mouse_points.max(1) as f64,
    );
    let c1x = sx + (ex - sx) * 0.3 + ri(-80, 80) as f64;
    let c1y = sy + (ey - sy) * 0.2 + ri(-60, 60) as f64;
    let c2x = sx + (ex - sx) * 0.7 + ri(-60, 60) as f64;
    let c2y = sy + (ey - sy) * 0.8 + ri(-40, 40) as f64;
    let mut si: i64 = 0;
    let steps = mouse_points.max(1);
    for i in 0..=steps {
        let t = i as f64 / n;
        let u = 1.0 - t;
        let x = u * u * u * sx + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * ex;
        let y = u * u * u * sy + 3.0 * u * u * t * c1y + 3.0 * u * t * t * c2y + t * t * t * ey;
        let jitter = (3.0 - t * 2.5).max(0.5);
        let xj = x + (rand::thread_rng().gen::<f64>() - 0.5) * jitter;
        let yj = y + (rand::thread_rng().gen::<f64>() - 0.5) * jitter;
        ts += ri(8, 50);
        let xi = xj.round() as i64;
        let yi = yj.round() as i64;
        entries.push(f3(ts, si, xi, yi));
        entries.push(fs3(si, xi, yi));
        if i > 0 && i % 12 == 0 {
            ts += ri(20, 60);
            entries.push(f5(ts, ei));
            entries.push(fs5(ei));
            ei += 1;
        }
        si = (si + 1) % 2;
    }
    ts += ri(5, 30);
    let tx = (end_x + ri(-5, 5)) as f64;
    let ty = (end_y + ri(-5, 5)) as f64;
    entries.push(f3(ts, 1, tx.round() as i64, ty.round() as i64));
    entries.push(fs3(1, end_x, end_y));
    entries.join(":")
}

fn generate_simulate(mid: &str, userid: &str, dfid: &str, webgl: &str) -> Result<(String, String), String> {
    let key = md5_hex_str(&random_string(16))[..16].to_string();
    let points = ri(30, 60);
    let start_x = ri(200, 600);
    let start_y = ri(200, 500);
    let end_x = ri(500, 700);
    let end_y = ri(80, 150);
    let data = generate_edt_data(start_x, start_y, end_x, end_y, points);
    let ts = now_ms();
    let mid = if mid.is_empty() { "0" } else { mid };
    let userid = if userid.is_empty() { "0" } else { userid };
    let dfid = if dfid.is_empty() { "0" } else { dfid };
    let webgl = if webgl.is_empty() { "0" } else { webgl };
    let plain = format!(
        "mid={mid};userid={userid};dfid={dfid};webgl={webgl};webdriver=0;ts={ts};data={data}"
    );
    let ct = aes128_cbc_encrypt(key.as_bytes(), b"kugousecurity123", plain.as_bytes())?;
    let edt = base64::engine::general_purpose::STANDARD.encode(ct);
    let sid_bytes = rsa_oaep_sha256_encrypt(FP_RSA_N, key.as_bytes())?;
    let sid = base64::engine::general_purpose::STANDARD.encode(sid_bytes);
    Ok((edt, sid))
}

fn risk_event_id(body: &Value) -> String {
    for key in ["ssaCode", "ssa_code"] {
        if let Some(s) = body.get(key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    if let Some(data) = body.get("data") {
        for key in ["ssaCode", "ssa_code"] {
            if let Some(s) = data.get(key).and_then(|v| v.as_str()) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
    }
    String::new()
}

fn is_risk_response(body: &Value) -> bool {
    api_error_code(body) == 20028
        || (json_i64_any(body, &["status"]) == 0 && !risk_event_id(body).is_empty())
}

/// RSA PKCS#1 v1.5 加密（lite 1024-bit 公钥），输出 256 位小写 hex
fn rsa_pkcs1_encrypt_lite(data: &str) -> Result<String, String> {
    let msg = data.as_bytes();
    if msg.len() + 11 > 128 {
        return Err("RSA 明文过长".into());
    }
    let ps_len = 128 - 3 - msg.len();
    let mut rng = rand::thread_rng();
    let mut ps = vec![0u8; ps_len];
    for b in ps.iter_mut() {
        *b = rng.gen_range(1..=255);
    }
    let mut block = Vec::with_capacity(128);
    block.push(0x00);
    block.push(0x02);
    block.extend_from_slice(&ps);
    block.push(0x00);
    block.extend_from_slice(msg);
    let n = BigUint::parse_bytes(LITE_RSA_N.as_bytes(), 16).ok_or("RSA 公钥无效")?;
    let e = BigUint::from(LITE_RSA_E);
    let m = BigUint::from_bytes_be(&block);
    let c = m.modpow(&e, &n);
    Ok(format!("{:0>256}", c.to_str_radix(16)))
}

fn aes256_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Result<Vec<u8>, String> {
    let enc = Aes256CbcEnc::new_from_slices(key, iv).map_err(|e| format!("AES 初始化失败: {e}"))?;
    Ok(enc.encrypt_padded_vec_mut::<Pkcs7>(plain))
}

/// 对应 cryptoAesEncrypt(data)（无固定 key）：返回 (hex, 临时 key)
fn crypto_aes_encrypt(data: &str) -> Result<(String, String), String> {
    let temp_key = random_string_lower(16);
    let key_hex = md5_hex_str(&temp_key);
    let key = key_hex.as_bytes();
    let iv = &key_hex.as_bytes()[16..32];
    let ct = aes256_cbc_encrypt(key, iv, data.as_bytes())?;
    Ok((hex::encode(ct), temp_key))
}

/// 对应 cryptoAesEncrypt(data, { key, iv })：固定 key/iv，直接返回 hex
fn crypto_aes_encrypt_with(data: &str, key: &str, iv: &str) -> Result<String, String> {
    let ct = aes256_cbc_encrypt(key.as_bytes(), iv.as_bytes(), data.as_bytes())?;
    Ok(hex::encode(ct))
}

/// 对应 cryptoAesDecrypt(data, key)
fn crypto_aes_decrypt(hex_data: &str, temp_key: &str) -> Result<String, String> {
    let key_hex = md5_hex_str(temp_key);
    let key = key_hex.as_bytes();
    let iv = &key_hex.as_bytes()[16..32];
    let ct = hex::decode(hex_data).map_err(|e| format!("密文 hex 无效: {e}"))?;
    let dec = Aes256CbcDec::new_from_slices(key, iv).map_err(|e| format!("AES 初始化失败: {e}"))?;
    let pt = dec
        .decrypt_padded_vec_mut::<Pkcs7>(&ct)
        .map_err(|_| "AES 解密失败".to_string())?;
    String::from_utf8(pt).map_err(|e| format!("解密结果非 UTF-8: {e}"))
}

/// 概念版 RSA：裸 m^e mod n，明文放在 128 字节块高位（尾部补零，对照 kugoumusicapi cryptoRSAEncrypt），
/// 输出 256 位十六进制（小写，调用方按需转大写）
fn crypto_rsa_encrypt_lite(data: &str) -> Result<String, String> {
    let bytes = data.as_bytes();
    if bytes.len() > 128 {
        return Err("RSA 明文过长".into());
    }
    let mut padded = [0u8; 128];
    padded[..bytes.len()].copy_from_slice(bytes);
    let n = BigUint::parse_bytes(LITE_RSA_N.as_bytes(), 16).ok_or("RSA 公钥无效")?;
    let e = BigUint::from(LITE_RSA_E);
    let m = BigUint::from_bytes_be(&padded);
    let c = m.modpow(&e, &n);
    Ok(format!("{:0>256}", c.to_str_radix(16)))
}

fn sign_params_key_lite(data: &str) -> String {
    md5_hex_str(&format!("{LITE_APPID}{ANDROID_SALT_LITE}{LITE_CLIENTVER}{data}"))
}

fn signature_android_lite(params: &[(String, String)], body: &str) -> String {
    let mut sorted = params.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let params_str: String = sorted.iter().map(|(k, v)| format!("{k}={v}")).collect();
    md5_hex_str(&format!("{ANDROID_SALT_LITE}{params_str}{body}{ANDROID_SALT_LITE}"))
}

fn signature_web(params: &[(String, String)], body: &str) -> String {
    let mut sorted = params.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let params_str: String = sorted.iter().map(|(k, v)| format!("{k}={v}")).collect();
    md5_hex_str(&format!("{WEB_SALT}{params_str}{body}{WEB_SALT}"))
}

// ============================================================
//  Cookie 会话 / 设备
// ============================================================

fn serialize_cookie(map: &HashMap<String, String>) -> String {
    map.iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

#[derive(Clone)]
struct ConceptSession {
    cookie: String,
    map: HashMap<String, String>,
}

impl ConceptSession {
    fn get(&self, key: &str) -> String {
        self.map.get(key).cloned().unwrap_or_default()
    }
}

fn fill_device(map: &mut HashMap<String, String>) -> bool {
    let mut changed = false;
    if map.get("guid").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("guid".into(), uuid::Uuid::new_v4().to_string());
        changed = true;
    }
    let guid = map.get("guid").cloned().unwrap_or_default();
    if map.get("mid").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("mid".into(), calculate_mid(&guid));
        changed = true;
    }
    if map.get("dev").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("dev".into(), random_string(10));
        changed = true;
    }
    if map.get("mac").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("mac".into(), MAC_FIXED.to_string());
        changed = true;
    }
    if map.get("webgl").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("webgl".into(), rand::random::<u64>().to_string());
        changed = true;
    }
    if map.get("dfid").map(|s| s.is_empty()).unwrap_or(true) {
        map.insert("dfid".into(), random_string(24));
        changed = true;
    }
    changed
}

/// 对应 /register/dev（risk/v3/r_register_dev）：注册设备拿到 dfid，降低登录风控概率
async fn register_device_dfid(session: &ConceptSession) -> Result<String, String> {
    let guid = session.get("guid");
    let data_map = json!({
        "availableRamSize": 4983533568u64,
        "availableRomSize": 48114719u64,
        "availableSDSize": 48114717u64,
        "basebandVer": "",
        "batteryLevel": 100,
        "batteryStatus": 3,
        "brand": "Redmi",
        "buildSerial": "unknown",
        "device": "marble",
        "imei": guid,
        "imsi": "",
        "manufacturer": "Xiaomi",
        "uuid": guid,
        "accelerometer": false,
        "accelerometerValue": "",
        "gravity": false,
        "gravityValue": "",
        "gyroscope": false,
        "gyroscopeValue": "",
        "light": false,
        "lightValue": "",
        "magnetic": false,
        "magneticValue": "",
        "orientation": false,
        "orientationValue": "",
        "pressure": false,
        "pressureValue": "",
        "step_counter": false,
        "step_counterValue": "",
        "temperature": false,
        "temperatureValue": "",
    });
    let (body, aes_key) = playlist_aes_encrypt(&data_map.to_string())?;
    let p_json = json!({
        "aes": aes_key,
        "uid": session.get("userid"),
        "token": session.get("token"),
    });
    let p = rsa_pkcs1_encrypt_lite(&p_json.to_string())?;

    let token = session.get("token");
    let userid = session.get("userid");
    let mut params: Vec<(String, String)> = vec![
        ("dfid".into(), if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") }),
        ("mid".into(), session.get("mid")),
        ("uuid".into(), "-".into()),
        ("appid".into(), LITE_APPID.into()),
        ("clientver".into(), LITE_CLIENTVER.into()),
        ("clienttime".into(), now_secs().to_string()),
        ("part".into(), "1".into()),
        ("platid".into(), "1".into()),
        ("p".into(), p),
    ];
    if !token.is_empty() {
        params.push(("token".into(), token));
    }
    if !userid.is_empty() && userid != "0" {
        params.push(("userid".into(), userid));
    }
    let sig = signature_android_lite(&params, &body);
    params.push(("signature".into(), sig));
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://userservice.kugou.com/risk/v3/r_register_dev?{query}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client
        .post(&url)
        .header("User-Agent", DEFAULT_UA)
        .header("dfid", if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") })
        .header("clienttime", params.iter().find(|(k, _)| k == "clienttime").map(|(_, v)| v.clone()).unwrap_or_default())
        .header("mid", session.get("mid"))
        .header("kg-rc", "1")
        .header("kg-thash", "5d816a0")
        .header("kg-rec", "1")
        .header("kg-rf", "B9EDA08A64250DEFFBCADDEE00F8F25F")
        .header("content-type", "application/json;charset=utf-8")
        .body(body);
    if !session.cookie.is_empty() {
        req = req.header(reqwest::header::COOKIE, &session.cookie);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("register_dev HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let plain = playlist_aes_decrypt(&b64, &aes_key)?;
    let parsed: Value = serde_json::from_str(&plain).map_err(|e| e.to_string())?;
    Ok(parsed
        .pointer("/data/dfid")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string())
}

/// 读取/补全并持久化设备会话（未登录也会保存设备字段，保证多次请求设备一致）
async fn ensure_session(app: &AppHandle) -> Result<ConceptSession, String> {
    let original_cookie = load_provider_cookie(app, PROVIDER).await;
    let mut map = kugou::parse_cookie_string(&original_cookie);
    let mut changed = fill_device(&mut map) || original_cookie.is_empty();
    let logged_in = {
        let uid = map.get("userid").cloned().unwrap_or_default();
        let token = map.get("token").cloned().unwrap_or_default();
        !uid.is_empty() && uid != "0" && !token.is_empty()
    };
    // 仅在未登录时注册设备拿 dfid：已登录 token 可能绑定原 dfid，登录后再换 dfid 会触发 20006 校验失败
    if !logged_in && map.get("dfid_registered").map(|s| s.as_str()) != Some("1") {
        let tmp = ConceptSession {
            cookie: serialize_cookie(&map),
            map: map.clone(),
        };
        if let Ok(dfid) = register_device_dfid(&tmp).await {
            if !dfid.is_empty() {
                map.insert("dfid".into(), dfid);
                map.insert("dfid_registered".into(), "1".into());
                changed = true;
            }
        }
    }
    let cookie = serialize_cookie(&map);
    if changed || cookie != original_cookie {
        let _ = cookie::save_cookie(app, PROVIDER, &cookie);
        set_provider_cookie(PROVIDER, cookie.clone()).await;
    }
    Ok(ConceptSession { cookie, map })
}

fn has_login(session: &ConceptSession) -> bool {
    let uid = session.get("userid");
    let token = session.get("token");
    !uid.is_empty() && uid != "0" && !token.is_empty()
}

// ============================================================
//  请求
// ============================================================

fn json_str_any(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        match v.get(*k) {
            Some(Value::String(s)) if !s.is_empty() => return s.clone(),
            Some(Value::Number(n)) => return n.to_string(),
            _ => {}
        }
    }
    String::new()
}

fn json_i64_any(v: &Value, keys: &[&str]) -> i64 {
    for k in keys {
        match v.get(*k) {
            Some(Value::Number(n)) => {
                if let Some(i) = n.as_i64() {
                    return i;
                }
            }
            Some(Value::String(s)) => {
                if let Ok(i) = s.trim().parse::<i64>() {
                    return i;
                }
            }
            _ => {}
        }
    }
    0
}

fn json_truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) > 0,
        Some(Value::String(s)) => {
            let l = s.trim().to_ascii_lowercase();
            !l.is_empty() && l != "0" && l != "false" && l != "none"
        }
        _ => false,
    }
}

fn api_error_code(body: &Value) -> i64 {
    let code = json_i64_any(body, &["error_code", "errcode", "status_code"]);
    if code != 0 {
        return code;
    }
    if let Some(data) = body.get("data") {
        let code = json_i64_any(data, &["error_code", "errcode"]);
        if code != 0 {
            return code;
        }
    }
    0
}

fn api_error_message(body: &Value) -> String {
    let msg = json_str_any(body, &["error_msg", "message", "msg", "errmsg", "status_msg"]);
    if !msg.is_empty() {
        return msg;
    }
    if let Some(Value::String(s)) = body.get("data") {
        let s = s.trim();
        if !s.is_empty() && s != "请验证" {
            return s.to_string();
        }
    }
    if let Some(data) = body.get("data") {
        let msg = json_str_any(data, &["error_msg", "message", "msg", "errmsg"]);
        if !msg.is_empty() {
            return msg;
        }
    }
    let code = api_error_code(body);
    if code == 20028 {
        return "触发风控，请在酷狗概念版 App 完成验证后重试".into();
    }
    if code == 20006 {
        return "酷狗概念版登录态校验失败，请退出后重新登录".into();
    }
    if code != 0 {
        return format!("酷狗接口错误（{code}）");
    }
    "操作失败".into()
}

fn api_ok(body: &Value) -> bool {
    json_i64_any(body, &["status", "code"]) == 1
}

async fn concept_request(
    session: &ConceptSession,
    base: &str,
    path: &str,
    method: reqwest::Method,
    extra_params: Vec<(&str, String)>,
    data: Option<Value>,
    encrypt_type: &str,
    extra_headers: Vec<(&str, &str)>,
) -> Result<Value, String> {
    let token = session.get("token");
    let userid = session.get("userid");
    let mut params: Vec<(String, String)> = vec![
        ("dfid".into(), if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") }),
        ("mid".into(), session.get("mid")),
        ("uuid".into(), "-".into()),
        ("appid".into(), LITE_APPID.into()),
        ("clientver".into(), LITE_CLIENTVER.into()),
        ("clienttime".into(), now_secs().to_string()),
    ];
    if !token.is_empty() {
        params.push(("token".into(), token));
    }
    if !userid.is_empty() && userid != "0" {
        params.push(("userid".into(), userid));
    }
    for (k, v) in extra_params {
        let key = k.to_string();
        if let Some(existing) = params.iter_mut().find(|(kk, _)| kk == &key) {
            existing.1 = v;
        } else {
            params.push((key, v));
        }
    }
    let body = data.as_ref().map(|v| v.to_string()).unwrap_or_default();
    let signature = if encrypt_type == "web" {
        signature_web(&params, &body)
    } else {
        signature_android_lite(&params, &body)
    };
    params.push(("signature".into(), signature));
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("{base}{path}?{query}");

    let mut ua = DEFAULT_UA.to_string();
    let mut content_type: Option<String> = None;
    for (k, v) in &extra_headers {
        if k.eq_ignore_ascii_case("user-agent") {
            ua = (*v).to_string();
        } else if k.eq_ignore_ascii_case("content-type") {
            content_type = Some((*v).to_string());
        }
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;
    let mut req = client
        .request(method.clone(), &url)
        .header("User-Agent", &ua)
        .header("Accept", "application/json, text/plain, */*")
        .header("dfid", if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") })
        .header("clienttime", params.iter().find(|(k, _)| k == "clienttime").map(|(_, v)| v.clone()).unwrap_or_default())
        .header("mid", session.get("mid"))
        .header("kg-rc", "1")
        .header("kg-thash", "5d816a0")
        .header("kg-rec", "1")
        .header("kg-rf", "B9EDA08A64250DEFFBCADDEE00F8F25F");
    if !session.cookie.is_empty() {
        req = req.header(reqwest::header::COOKIE, &session.cookie);
    }
    for (k, v) in &extra_headers {
        if !k.eq_ignore_ascii_case("user-agent")
            && !k.eq_ignore_ascii_case("content-type")
                && !k.eq_ignore_ascii_case("cookie")
        {
            req = req.header(*k, *v);
        }
    }
    if data.is_some() {
        req = req
            .header(reqwest::header::CONTENT_TYPE, content_type.unwrap_or_else(|| "application/json; charset=utf-8".into()))
            .body(body);
    } else {
        if let Some(ct) = content_type {
            req = req.header(reqwest::header::CONTENT_TYPE, ct);
        }
        if method != reqwest::Method::GET {
            req = req.body(String::new());
        }
    }
    let resp = req.send().await.map_err(|e| format!("酷狗概念版接口请求失败: {e}"))?;
    let status = resp.status();
    let ssa_code = resp
        .headers()
        .get("ssa-code")
        .or_else(|| resp.headers().get("ssa"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let text = resp.text().await.map_err(|e| format!("读取酷狗概念版响应失败: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "酷狗概念版接口 HTTP {}: {}",
            status.as_u16(),
            text.chars().take(200).collect::<String>()
        ));
    }
    let mut body: Value = serde_json::from_str(&text)
        .map_err(|e| format!("酷狗概念版接口返回无效 JSON: {e} | {}", text.chars().take(160).collect::<String>()))?;
    if let Some(ssa) = ssa_code {
        if let Value::Object(map) = &mut body {
            map.insert("ssaCode".into(), Value::String(ssa));
        }
    }
    let code = json_i64_any(&body, &["error_code", "errcode", "status_code"]);
    if code != 0 || body.get("status").and_then(|v| v.as_i64()) == Some(0) {
        log::warn!(
            "[KugouConcept] {}{} failed: error_code={} body={}",
            base,
            path,
            code,
            text.chars().take(220).collect::<String>()
        );
    }
    Ok(body)
}

// ============================================================
//  登录信息 / VIP
// ============================================================

fn decode_opt(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    urlencoding::decode(s).map(|c| c.to_string()).unwrap_or_else(|_| s.to_string())
}

fn apply_vip_detail(info: &mut LoginInfo, body: &Value) {
    let arr = body
        .pointer("/data/busi_vip")
        .and_then(|v| v.as_array())
        .or_else(|| body.get("busi_vip").and_then(|v| v.as_array()));
    let Some(arr) = arr else { return };
    let mut is_vip = false;
    let mut is_svip = false;
    let mut vip_level = String::new();
    let mut vip_type = 0;
    for item in arr {
        if !json_truthy(item.get("is_vip")) {
            continue;
        }
        is_vip = true;
        let pt = json_str_any(item, &["product_type", "busi_type", "product_name", "name"])
            .to_lowercase();
        if pt.contains("svip") || pt.contains("super") {
            is_svip = true;
            vip_type = vip_type.max(2);
            vip_level = "SVIP".into();
        } else {
            vip_type = vip_type.max(1);
            if vip_level.is_empty() {
                vip_level = "VIP".into();
            }
        }
    }
    info.is_vip = is_vip;
    info.is_svip = is_svip;
    info.vip_type = vip_type;
    if !vip_level.is_empty() {
        info.vip_level = vip_level;
    }
}

async fn fetch_vip_detail(session: &ConceptSession) -> Result<Value, String> {
    concept_request(
        session,
        "https://kugouvip.kugou.com",
        "/v1/get_union_vip",
        reqwest::Method::GET,
        vec![("busi_type", "concept".into())],
        None,
        "android",
        vec![],
    )
    .await
}

fn login_info_from_session(session: &ConceptSession) -> LoginInfo {
    let vip_type = session.get("vip_type").parse::<i32>().unwrap_or(0);
    let mut info = LoginInfo {
        provider: PROVIDER.into(),
        logged_in: has_login(session),
        user_id: session.get("userid"),
        nickname: decode_opt(&session.get("nickname")),
        avatar: decode_opt(&session.get("pic")),
        vip_type,
        vip_level: if vip_type >= 2 { "SVIP".into() } else if vip_type == 1 { "VIP".into() } else { String::new() },
        is_vip: vip_type > 0,
        is_svip: vip_type >= 2,
    };
    if info.nickname.is_empty() {
        if let Some(cached) = cached_profile(PROVIDER) {
            if info.avatar.is_empty() {
                info.avatar = cached.avatar;
            }
            info.nickname = cached.nickname;
            if !info.is_vip && cached.is_vip {
                info.is_vip = cached.is_vip;
                info.is_svip = cached.is_svip;
                info.vip_level = cached.vip_level;
                info.vip_type = cached.vip_type;
            }
        }
    }
    info
}

async fn save_login(app: &AppHandle, base: &ConceptSession, data: &Value, decrypt_key: Option<&str>) -> Result<LoginInfo, String> {
    let mut merged = data.clone();
    if let Some(secu) = data.get("secu_params").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let key = decrypt_key.ok_or("缺少解密 key")?;
        let plain = crypto_aes_decrypt(secu, key)?;
        match serde_json::from_str::<Value>(&plain) {
            Ok(Value::Object(obj)) => {
                if let Some(target) = merged.as_object_mut() {
                    for (k, v) in obj {
                        target.insert(k, v);
                    }
                }
            }
            _ => {
                if let Some(target) = merged.as_object_mut() {
                    target.insert("token".into(), Value::String(plain));
                }
            }
        }
    }
    let userid = json_str_any(&merged, &["userid", "user_id", "uid", "kugouid"]);
    let token = json_str_any(&merged, &["token", "Token"]);
    if userid.is_empty() || userid == "0" || token.is_empty() {
        return Err("酷狗登录响应缺少用户凭证".into());
    }
    let mut map = base.map.clone();
    fill_device(&mut map);
    map.insert("userid".into(), userid.clone());
    map.insert("token".into(), token);
    let t1 = json_str_any(&merged, &["t1", "T1"]);
    if !t1.is_empty() {
        map.insert("t1".into(), t1);
    }
    let nickname = json_str_any(&merged, &["nickname", "nick_name", "name", "username"]);
    if !nickname.is_empty() {
        map.insert("nickname".into(), urlencoding::encode(&nickname).to_string());
    }
    let pic = json_str_any(&merged, &["pic", "avatar", "head_pic", "img", "user_pic"]);
    if !pic.is_empty() {
        map.insert("pic".into(), urlencoding::encode(&pic).to_string());
    }
    let vip_type = json_i64_any(&merged, &["vip_type"]);
    let vip_token = json_str_any(&merged, &["vip_token"]);
    map.insert("vip_type".into(), vip_type.to_string());
    if !vip_token.is_empty() {
        map.insert("vip_token".into(), vip_token);
    }
    let cookie_str = serialize_cookie(&map);
    cookie::save_cookie(app, PROVIDER, &cookie_str)?;
    set_provider_cookie(PROVIDER, cookie_str.clone()).await;

    let session = ConceptSession { cookie: cookie_str, map };
    let mut info = login_info_from_session(&session);
    info.nickname = nickname;
    info.avatar = pic;
    if let Ok(vip_body) = fetch_vip_detail(&session).await {
        apply_vip_detail(&mut info, &vip_body);
    }
    // 把刷新后的 VIP 状态写回 cookie，冷启动离线时也能显示
    let mut map2 = session.map.clone();
    map2.insert("vip_type".into(), if info.is_svip { "2".into() } else if info.is_vip { "1".into() } else { "0".into() });
    let cookie_str = serialize_cookie(&map2);
    let _ = cookie::save_cookie(app, PROVIDER, &cookie_str);
    set_provider_cookie(PROVIDER, cookie_str).await;
    remember_profile(&info);
    let _ = app.emit("kugou-concept-login-success", &info);
    Ok(info)
}

fn normalize_accounts(data: &Value) -> Vec<Value> {
    data.get("info_list")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|a| {
                    json!({
                        "userid": json_str_any(a, &["userid", "user_id", "uid"]),
                        "nickname": json_str_any(a, &["nickname", "nick_name", "name"]),
                        "pic": json_str_any(a, &["pic", "avatar", "head_pic", "img"]),
                        "p_grade": json_str_any(a, &["p_grade"]),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

// ============================================================
//  Tauri Commands — 登录
// ============================================================

#[tauri::command]
pub async fn kugou_concept_send_captcha(app: AppHandle, mobile: String) -> Result<Value, String> {
    let mobile = mobile.trim().to_string();
    if mobile.len() != 11 || !mobile.chars().all(|c| c.is_ascii_digit()) {
        return Err("请输入 11 位手机号".into());
    }
    let session = ensure_session(&app).await?;
    let body = concept_request(
        &session,
        "http://login.user.kugou.com",
        "/v7/send_mobile_code",
        reqwest::Method::POST,
        vec![],
        Some(json!({ "businessid": 5, "mobile": mobile, "plat": 3 })),
        "android",
        vec![],
    )
    .await?;
    if api_ok(&body) {
        Ok(json!({ "ok": true }))
    } else {
        Err(api_error_message(&body))
    }
}

#[tauri::command]
pub async fn kugou_concept_phone_login(
    app: AppHandle,
    mobile: String,
    code: String,
    userid: Option<String>,
) -> Result<Value, String> {
    let mobile = mobile.trim().to_string();
    let code = code.trim().to_string();
    if mobile.len() != 11 || code.is_empty() {
        return Err("请输入手机号和验证码".into());
    }
    let session = ensure_session(&app).await?;
    let date_time = now_ms();
    let (enc_str, enc_key) = crypto_aes_encrypt(&json!({ "mobile": mobile, "code": code }).to_string())?;
    let masked = format!("{}*****{}", &mobile[..2], &mobile[10..11]);
    let dfid = if session.get("dfid").is_empty() {
        random_string(24)
    } else {
        session.get("dfid")
    };
    let t2_plain = format!(
        "{}|0f607264fc6318a92b9e13c65db7cd3c|{}|{}|{}",
        session.get("guid"),
        session.get("mac"),
        session.get("dev"),
        date_time
    );
    let t2 = crypto_aes_encrypt_with(&t2_plain, LITE_T2_KEY, LITE_T2_IV)?;
    let t1 = crypto_aes_encrypt_with(
        &format!("{}|{date_time}", session.get("t1")),
        LITE_T1_KEY,
        LITE_T1_IV,
    )?;
    let pk_plain = format!("{{\"clienttime_ms\":{date_time},\"key\":\"{enc_key}\"}}");
    let pk = crypto_rsa_encrypt_lite(&pk_plain)?.to_uppercase();
    let key = sign_params_key_lite(&date_time.to_string());
    let mut data = json!({
        "plat": 1,
        "support_multi": 1,
        "t1": t1,
        "t2": t2,
        "clienttime_ms": date_time,
        "mobile": masked,
        "key": key,
        "pk": pk,
        "params": enc_str,
        "dfid": dfid,
        "dev": session.get("dev"),
        "gitversion": "5f0b7c4",
    });
    if let Some(uid) = userid.filter(|s| !s.trim().is_empty()) {
        data["userid"] = Value::String(uid);
    }
    let body = concept_request(
        &session,
        "https://loginserviceretry.kugou.com",
        "/v7/login_by_verifycode",
        reqwest::Method::POST,
        vec![],
        Some(data),
        "android",
        vec![
            ("support-calm", "1"),
            ("User-Agent", "Android16-1070-11440-130-0-LOGIN-wifi"),
        ],
    )
    .await?;
    let accounts = normalize_accounts(body.get("data").unwrap_or(&Value::Null));
    if !accounts.is_empty() && !api_ok(&body) {
        return Ok(json!({ "ok": false, "need_account": true, "accounts": accounts }));
    }
    if !api_ok(&body) && is_risk_response(&body) {
        let eventid = risk_event_id(&body);
        if !eventid.is_empty() {
            return Ok(json!({ "ok": false, "risk": true, "eventid": eventid, "message": "需要安全验证" }));
        }
    }
    if !api_ok(&body) {
        return Err(api_error_message(&body));
    }
    let data_node = body.get("data").cloned().unwrap_or(Value::Null);
    let info = save_login(&app, &session, &data_node, Some(&enc_key)).await?;
    Ok(json!({ "ok": true, "login": info }))
}

#[tauri::command]
pub async fn kugou_concept_password_login(
    app: AppHandle,
    username: String,
    password: String,
) -> Result<Value, String> {
    let username = username.trim().to_string();
    if username.is_empty() || password.is_empty() {
        return Err("请输入账号和密码".into());
    }
    let session = ensure_session(&app).await?;
    let date_time = now_ms();
    let (enc_str, enc_key) = crypto_aes_encrypt(
        &json!({ "pwd": password, "code": "", "clienttime_ms": date_time }).to_string(),
    )?;
    let pk_plain = format!("{{\"clienttime_ms\":{date_time},\"key\":\"{enc_key}\"}}");
    let pk = crypto_rsa_encrypt_lite(&pk_plain)?.to_uppercase();
    let data = json!({
        "plat": 1,
        "support_multi": 1,
        "clienttime_ms": date_time,
        "t1": PWD_T1,
        "t2": PWD_T2,
        "t3": PWD_T3,
        "dev": session.get("dev"),
        "username": username,
        "params": enc_str,
        "pk": pk,
    });
    let body = concept_request(
        &session,
        "https://gateway.kugou.com",
        "/v9/login_by_pwd",
        reqwest::Method::POST,
        vec![],
        Some(data),
        "android",
        vec![("x-router", "login.user.kugou.com")],
    )
    .await?;
    let accounts = normalize_accounts(body.get("data").unwrap_or(&Value::Null));
    if !accounts.is_empty() && !api_ok(&body) {
        return Ok(json!({ "ok": false, "need_account": true, "accounts": accounts }));
    }
    if !api_ok(&body) && is_risk_response(&body) {
        let eventid = risk_event_id(&body);
        if !eventid.is_empty() {
            return Ok(json!({ "ok": false, "risk": true, "eventid": eventid, "message": "需要安全验证" }));
        }
    }
    if !api_ok(&body) {
        return Err(api_error_message(&body));
    }
    let data_node = body.get("data").cloned().unwrap_or(Value::Null);
    let info = save_login(&app, &session, &data_node, Some(&enc_key)).await?;
    Ok(json!({ "ok": true, "login": info }))
}

#[tauri::command]
pub async fn kugou_concept_qr_get(app: AppHandle) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    let body = concept_request(
        &session,
        "https://login-user.kugou.com",
        "/v2/qrcode",
        reqwest::Method::GET,
        vec![
            ("appid", "1001".into()),
            ("type", "1".into()),
            ("plat", "4".into()),
            (
                "qrcode_txt",
                format!("https://h5.kugou.com/apps/loginQRCode/html/index.html?appid={LITE_APPID}&"),
            ),
            ("srcappid", SRCAPPID.into()),
        ],
        None,
        "web",
        vec![],
    )
    .await?;
    let key = body
        .pointer("/data/qrcode")
        .and_then(|v| v.as_str())
        .or_else(|| body.get("qrcode").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    if key.is_empty() {
        return Err(api_error_message(&body));
    }
    Ok(json!({
        "key": key,
        "url": format!("https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode={key}"),
    }))
}

#[tauri::command]
pub async fn kugou_concept_qr_check(app: AppHandle, key: String) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    let body = concept_request(
        &session,
        "https://login-user.kugou.com",
        "/v2/get_userinfo_qrcode",
        reqwest::Method::GET,
        vec![
            ("plat", "4".into()),
            ("appid", LITE_APPID.into()),
            ("srcappid", SRCAPPID.into()),
            ("qrcode", key),
            ("dev", session.get("dev")),
        ],
        None,
        "web",
        vec![],
    )
    .await?;
    let data = body.get("data").cloned().unwrap_or(Value::Null);
    let status = json_i64_any(&data, &["status"]);
    match status {
        4 => {
            let info = save_login(&app, &session, &data, None).await?;
            Ok(json!({ "status": "success", "login": info }))
        }
        2 => Ok(json!({
            "status": "scanned",
            "nickname": json_str_any(&data, &["nickname"]),
        })),
        0 => Ok(json!({ "status": "expired" })),
        1 => Ok(json!({ "status": "waiting" })),
        _ => Ok(json!({ "status": "waiting" })),
    }
}

#[tauri::command]
pub async fn kugou_concept_login_status(app: AppHandle) -> Result<LoginInfo, String> {
    let session = ensure_session(&app).await?;
    if !has_login(&session) {
        return Ok(LoginInfo {
            provider: PROVIDER.into(),
            ..Default::default()
        });
    }
    let mut info = login_info_from_session(&session);
    if let Ok(vip_body) = fetch_vip_detail(&session).await {
        apply_vip_detail(&mut info, &vip_body);
        if info.is_vip != (session.get("vip_type") != "0") {
            let mut map = session.map.clone();
            map.insert("vip_type".into(), if info.is_svip { "2".into() } else if info.is_vip { "1".into() } else { "0".into() });
            let cookie_str = serialize_cookie(&map);
            let _ = cookie::save_cookie(&app, PROVIDER, &cookie_str);
            set_provider_cookie(PROVIDER, cookie_str).await;
        }
    }
    remember_profile(&info);
    Ok(info)
}

#[tauri::command]
pub async fn kugou_concept_logout(app: AppHandle) -> Result<(), String> {
    cookie::clear_cookie(&app, PROVIDER)?;
    set_provider_cookie(PROVIDER, String::new()).await;
    Ok(())
}

#[tauri::command]
pub async fn kugou_concept_vip_info(app: AppHandle) -> Result<LoginInfo, String> {
    kugou_concept_login_status(app).await
}

#[tauri::command]
pub async fn kugou_concept_verify_info(app: AppHandle, eventid: String) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    let uid_num = session.get("userid").parse::<u64>().unwrap_or(0);
    let body = concept_request(
        &session,
        "https://gateway.kugou.com",
        "/verifyservice/v3/get_verify_info",
        reqwest::Method::POST,
        vec![],
        Some(json!({
            "eventid": eventid,
            "userid": uid_num,
            "platid": 2,
            "rtype": 1,
            "wasm": 1,
            "i": "",
            "sid": "",
            "edt": "",
        })),
        "android",
        vec![],
    )
    .await?;
    if !api_ok(&body) {
        return Err(api_error_message(&body));
    }
    let data = body.get("data").cloned().unwrap_or(body);
    Ok(json!({
        "v_type": json_i64_any(&data, &["v_type"]),
        "txappid": json_str_any(&data, &["txappid", "tx_appid"]),
    }))
}

#[tauri::command]
pub async fn kugou_concept_submit_verify(
    app: AppHandle,
    eventid: String,
    v_type: i64,
    verifycode: String,
) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    let uid_num = session.get("userid").parse::<u64>().unwrap_or(0);
    let (edt, sid) = generate_simulate(
        &session.get("mid"),
        &session.get("userid"),
        &session.get("dfid"),
        &session.get("webgl"),
    )?;
    let mut data = json!({
        "eventid": eventid,
        "userid": uid_num,
        "platid": 2,
        "v_type": v_type,
        "wasm": 1,
        "i": "",
        "sid": sid,
        "edt": edt,
    });
    if v_type == 23 {
        let (enc_str, enc_key) = crypto_aes_encrypt("{}")?;
        let pk_plain = format!("{{\"key\":\"{enc_key}\"}}");
        let pk = crypto_rsa_encrypt_lite(&pk_plain)?.to_uppercase();
        data["verifycode"] = Value::String(verifycode);
        data["pk"] = Value::String(pk);
        data["params"] = Value::String(enc_str);
    } else if v_type == 32 {
        let (enc_str, enc_key) = crypto_aes_encrypt(&json!({ "code": verifycode }).to_string())?;
        let pk_plain = format!("{{\"key\":\"{enc_key}\"}}");
        let pk = crypto_rsa_encrypt_lite(&pk_plain)?.to_uppercase();
        data["code"] = Value::String(verifycode);
        data["pk"] = Value::String(pk);
        data["params"] = Value::String(enc_str);
    } else {
        return Err(format!("暂不支持该验证类型：{v_type}"));
    }
    let body = concept_request(
        &session,
        "https://verifyservice.kugou.com",
        "/v4/verify_user_info",
        reqwest::Method::POST,
        vec![("clientver", "11510".into())],
        Some(data),
        "android",
        vec![],
    )
    .await?;
    if api_ok(&body) {
        Ok(json!({ "ok": true }))
    } else {
        Err(api_error_message(&body))
    }
}

// ============================================================
//  Tauri Commands — 签到 / 领 VIP
// ============================================================

#[tauri::command]
pub async fn kugou_concept_sign(app: AppHandle) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    if !has_login(&session) {
        return Err("请先登录酷狗概念版".into());
    }
    let now = now_ms();
    let body = concept_request(
        &session,
        "https://gateway.kugou.com",
        "/youth/v1/ad/play_report",
        reqwest::Method::POST,
        vec![],
        Some(json!({
            "ad_id": 12307537187u64,
            "play_end": now,
            "play_start": now.saturating_sub(30000),
        })),
        "android",
        vec![],
    )
    .await?;
    if api_ok(&body) {
        let hours = json_i64_any(body.get("data").unwrap_or(&Value::Null), &["award_vip_hour"]);
        let msg = if hours > 0 {
            format!("签到成功，获得 {hours} 小时 VIP")
        } else {
            "签到成功".to_string()
        };
        Ok(json!({ "ok": true, "message": msg, "award_vip_hour": hours }))
    } else {
        Err(api_error_message(&body))
    }
}

async fn claim_day_vip(session: &ConceptSession) -> Value {
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    match concept_request(
        session,
        "https://gateway.kugou.com",
        "/youth/v1/recharge/receive_vip_listen_song",
        reqwest::Method::POST,
        vec![("source_id", "90139".into()), ("receive_day", day)],
        None,
        "android",
        vec![("content-type", "application/x-www-form-urlencoded")],
    )
    .await
    {
        Ok(body) => {
            let code = api_error_code(&body);
            if api_ok(&body) {
                json!({ "ok": true, "message": "获得 1 天畅听 VIP", "already": false })
            } else if code == 131001 {
                json!({ "ok": false, "already": true, "message": "今日已领取", "code": code })
            } else if code == 20028 || json_i64_any(&body, &["error_code"]) == 20028 {
                json!({ "ok": false, "risk": true, "message": "触发风控，请在酷狗概念版 App 领取", "code": code })
            } else {
                let msg = api_error_message(&body);
                json!({ "ok": false, "message": msg, "code": code })
            }
        }
        Err(e) => json!({ "ok": false, "message": e }),
    }
}

async fn claim_upgrade_vip(session: &ConceptSession) -> Value {
    let userid = session.get("userid");
    match concept_request(
        session,
        "https://gateway.kugou.com",
        "/youth/v1/listen_song/upgrade_vip_reward",
        reqwest::Method::POST,
        vec![("kugouid", userid), ("ad_type", "1".into())],
        None,
        "android",
        vec![],
    )
    .await
    {
        Ok(body) => {
            let code = api_error_code(&body);
            if api_ok(&body) {
                json!({ "ok": true, "message": "获得 1 天概念版 VIP", "already": false })
            } else if code == 20028 {
                json!({ "ok": false, "risk": true, "message": "触发风控，请在酷狗概念版 App 领取", "code": code })
            } else {
                let msg = api_error_message(&body);
                let already = msg.contains("一次") || msg.contains("已领");
                json!({ "ok": false, "already": already, "message": msg, "code": code })
            }
        }
        Err(e) => json!({ "ok": false, "message": e }),
    }
}

#[tauri::command]
pub async fn kugou_concept_claim_vip(app: AppHandle) -> Result<Value, String> {
    let session = ensure_session(&app).await?;
    if !has_login(&session) {
        return Err("请先登录酷狗概念版".into());
    }
    let day = claim_day_vip(&session).await;
    let upgrade = claim_upgrade_vip(&session).await;
    // 领完刷新 VIP 状态
    let _ = kugou_concept_login_status(app).await;
    Ok(json!({ "day": day, "upgrade": upgrade }))
}

// ============================================================
//  取址（概念版 lite /v5/url，带概念版 VIP 权限）
// ============================================================

fn concept_quality_param(quality: &str) -> &'static str {
    match quality.to_lowercase().as_str() {
        "jymaster" => "super",
        "hires" => "high",
        "lossless" => "flac",
        "exhigh" => "320",
        _ => "128",
    }
}

async fn concept_url_once(
    session: &ConceptSession,
    hash: &str,
    album_id: &str,
    album_audio_id: &str,
    quality: &str,
) -> Result<(String, Value), String> {
    let hash_l = hash.trim().to_lowercase();
    let mid = session.get("mid");
    let userid = if session.get("userid").is_empty() {
        "0".to_string()
    } else {
        session.get("userid")
    };
    let key = md5_hex_str(&format!(
        "{}{}{}{}{}",
        hash_l, "185672dd44712f60bb1736df5a377e82", LITE_APPID, mid, userid
    ));
    let token = session.get("token");
    let mut params: Vec<(String, String)> = vec![
        ("dfid".into(), if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") }),
        ("mid".into(), mid),
        ("uuid".into(), "-".into()),
        ("appid".into(), LITE_APPID.into()),
        ("clientver".into(), "11430".into()),
        ("clienttime".into(), now_secs().to_string()),
        ("album_id".into(), album_id.parse::<u64>().unwrap_or(0).to_string()),
        ("area_code".into(), "1".into()),
        ("hash".into(), hash_l),
        ("ssa_flag".into(), "is_fromtrack".into()),
        ("version".into(), "11430".into()),
        ("page_id".into(), "967177915".into()),
        ("quality".into(), quality.into()),
        ("album_audio_id".into(), album_audio_id.parse::<u64>().unwrap_or(0).to_string()),
        ("behavior".into(), "play".into()),
        ("pid".into(), "411".into()),
        ("cmd".into(), "26".into()),
        ("pidversion".into(), "3001".into()),
        ("IsFreePart".into(), "0".into()),
        ("ppage_id".into(), "356753938,823673182,967485191".into()),
        ("cdnBackup".into(), "1".into()),
        ("module".into(), String::new()),
        ("key".into(), key),
    ];
    if !token.is_empty() {
        params.push(("token".into(), token));
    }
    if userid != "0" {
        params.push(("userid".into(), userid));
    }
    let sig = signature_android_lite(&params, "");
    params.push(("signature".into(), sig));
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://gateway.kugou.com/v5/url?{query}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client
        .get(&url)
        .header("User-Agent", DEFAULT_UA)
        .header("Accept", "application/json, text/plain, */*")
        .header("dfid", if session.get("dfid").is_empty() { "-".into() } else { session.get("dfid") })
        .header("clienttime", params.iter().find(|(k, _)| k == "clienttime").map(|(_, v)| v.clone()).unwrap_or_default())
        .header("mid", session.get("mid"))
        .header("kg-rc", "1")
        .header("kg-thash", "5d816a0")
        .header("kg-rec", "1")
        .header("kg-rf", "B9EDA08A64250DEFFBCADDEE00F8F25F")
        .header("x-router", "trackercdn.kugou.com");
    if !session.cookie.is_empty() {
        req = req.header(reqwest::header::COOKIE, &session.cookie);
    }
    let resp = req.send().await.map_err(|e| format!("酷狗概念版取址请求失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("酷狗概念版取址 HTTP {}", status.as_u16()));
    }
    let body: Value = serde_json::from_str(&text).map_err(|e| format!("取址返回无效 JSON: {e}"))?;
    if json_i64_any(&body, &["status"]) != 1 {
        return Err(api_error_message(&body));
    }
    let mut url = String::new();
    if let Some(arr) = body.get("url").and_then(|v| v.as_array()) {
        if let Some(s) = arr.first().and_then(|v| v.as_str()) {
            url = s.to_string();
        }
    } else if let Some(s) = body.get("url").and_then(|v| v.as_str()) {
        url = s.to_string();
    }
    if url.is_empty() {
        if let Some(arr) = body.get("backupUrl").and_then(|v| v.as_array()) {
            if let Some(s) = arr.first().and_then(|v| v.as_str()) {
                url = s.to_string();
            }
        }
    }
    if url.is_empty() {
        return Err("未返回音频地址".into());
    }
    Ok((url, body))
}

pub async fn concept_song_url(
    app: &AppHandle,
    hash: &str,
    album_id: &str,
    album_audio_id: &str,
    quality: &str,
) -> Result<SongUrlResult, String> {
    let session = ensure_session(app).await?;
    if !has_login(&session) {
        return Err("请先登录酷狗概念版".into());
    }
    let requested = concept_quality_param(quality);
    let mut candidates: Vec<&str> = vec![requested];
    for q in ["flac", "high", "320", "128"] {
        if !candidates.contains(&q) {
            candidates.push(q);
        }
    }
    let mut last_err = String::new();
    for q in candidates {
        match concept_url_once(&session, hash, album_id, album_audio_id, q).await {
            Ok((url, body)) => {
                let level = body
                    .get("level")
                    .and_then(|v| v.as_str())
                    .unwrap_or(q)
                    .to_string();
                let br = json_i64_any(&body, &["bitrate", "br"]) as u64;
                return Ok(SongUrlResult {
                    url: Some(url),
                    playable: true,
                    trial: false,
                    level: level.clone(),
                    quality: level,
                    br,
                    ..Default::default()
                });
            }
            Err(e) => last_err = e,
        }
    }
    Err(if last_err.is_empty() {
        "酷狗概念版取址失败".into()
    } else {
        last_err
    })
}

// ============================================================
//  歌单 / 收藏（概念版 lite 网关接口）
// ============================================================

fn request_failed(body: &Value) -> bool {
    if json_i64_any(body, &["error_code", "errcode", "status_code"]) != 0 {
        return true;
    }
    body.get("status").and_then(|v| v.as_i64()) == Some(0)
        || body.get("code").and_then(|v| v.as_i64()) == Some(0)
}

async fn concept_user_playlists_raw(session: &ConceptSession) -> Result<Vec<Value>, String> {
    if !has_login(session) {
        return Ok(Vec::new());
    }
    let userid = session.get("userid");
    let token = session.get("token");
    let body = concept_request(
        session,
        "https://gateway.kugou.com",
        "/v7/get_all_list",
        reqwest::Method::POST,
        vec![
            ("plat", "1".into()),
            ("userid", userid.clone()),
            ("token", token.clone()),
        ],
        Some(json!({
            "userid": userid,
            "token": token,
            "total_ver": 979,
            "type": 2,
            "page": 1,
            "pagesize": 50,
        })),
        "android",
        vec![("x-router", "cloudlist.service.kugou.com")],
    )
    .await?;
    if request_failed(&body) {
        return Err(api_error_message(&body));
    }
    Ok(kugou::extract_gateway_playlist_lists(&body))
}

pub async fn concept_user_playlists(app: &AppHandle) -> Result<Vec<Playlist>, String> {
    let session = ensure_session(app).await?;
    if !has_login(&session) {
        return Ok(Vec::new());
    }
    let lists = concept_user_playlists_raw(&session).await?;
    let avatar = decode_opt(&session.get("pic"));
    let out = lists
        .iter()
        .map(|item| {
            let mut pl = kugou::map_playlist_item(item);
            pl.provider = PROVIDER.into();
            pl.subscribed = false;
            if pl.cover.is_empty() && !avatar.is_empty() {
                pl.cover = avatar.clone();
            }
            pl
        })
        .filter(|pl| !pl.id.is_empty() && !pl.name.is_empty())
        .collect();
    Ok(out)
}

async fn concept_tracks_raw(
    session: &ConceptSession,
    listid: &str,
    page: u32,
    pagesize: u32,
) -> Result<(Vec<Value>, u32), String> {
    let userid = session.get("userid");
    let token = session.get("token");
    let body = concept_request(
        session,
        "https://gateway.kugou.com",
        "/v4/get_list_all_file_v3",
        reqwest::Method::POST,
        vec![],
        Some(json!({
            "listid": listid.parse::<u64>().unwrap_or(0),
            "userid": userid,
            "type": 0,
            "page": page,
            "pagesize": pagesize,
            "area_code": 1,
            "allplatform": 1,
            "show_cover": 1,
            "token": token,
        })),
        "android",
        vec![("x-router", "cloudlist.service.kugou.com")],
    )
    .await?;
    if request_failed(&body) {
        return Err(api_error_message(&body));
    }
    let data = body.get("data").unwrap_or(&Value::Null);
    let count = data.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let chunk = data
        .get("info")
        .or_else(|| data.get("songs"))
        .or_else(|| data.get("lists"))
        .or_else(|| data.get("file"))
        .unwrap_or(&Value::Null);
    let arr: Vec<Value> = if let Some(a) = chunk.as_array() {
        a.clone()
    } else if let Some(a) = chunk.get("file").and_then(|v| v.as_array()) {
        a.clone()
    } else {
        Vec::new()
    };
    Ok((arr, count))
}

fn map_concept_tracks(raw: &[Value]) -> Vec<Song> {
    raw.iter()
        .map(|item| {
            let mut s = kugou::map_playlist_track(item);
            s.provider = PROVIDER.into();
            s
        })
        .filter(|s| !s.name.is_empty() && (!s.hash.as_deref().unwrap_or("").is_empty() || !s.id.is_empty()))
        .collect()
}

pub async fn concept_playlist_tracks(
    app: &AppHandle,
    playlist_id: &str,
) -> Result<(Playlist, Vec<Song>), String> {
    let session = ensure_session(app).await?;
    if playlist_id.trim().starts_with("special_") {
        let (mut meta, mut songs) = kugou::playlist_tracks(playlist_id, &session.cookie).await?;
        meta.provider = PROVIDER.into();
        for s in songs.iter_mut() {
            s.provider = PROVIDER.into();
        }
        return Ok((meta, songs));
    }
    if !has_login(&session) {
        return Ok((Playlist::default(), Vec::new()));
    }
    let listid = kugou::parse_kugou_list_id(playlist_id);
    if listid.is_empty() {
        return Ok((Playlist::default(), Vec::new()));
    }
    let pagesize = 300u32;
    let mut all: Vec<Song> = Vec::new();
    let mut total = 0u32;
    for page in 1..=500u32 {
        let fetched = concept_tracks_raw(&session, &listid, page, pagesize).await;
        let (raw, count) = match fetched {
            Ok(v) => v,
            Err(e) => {
                // 排行榜等非歌单 ID 走公开榜单接口回退
                if all.is_empty() {
                    if let Ok(mut rank) = kugou::get_rank_songs(&session.cookie, &listid, 100).await {
                        if !rank.is_empty() {
                            for s in rank.iter_mut() {
                                s.provider = PROVIDER.into();
                            }
                            let meta = Playlist {
                                provider: PROVIDER.into(),
                                id: listid,
                                name: String::new(),
                                cover: String::new(),
                                track_count: rank.len() as u32,
                                creator: "酷狗音乐".into(),
                                subscribed: false,
                            };
                            return Ok((meta, rank));
                        }
                    }
                }
                return Err(e);
            }
        };
        if count > 0 {
            total = count;
        }
        if raw.is_empty() {
            if page == 1 {
                if let Ok(mut rank) = kugou::get_rank_songs(&session.cookie, &listid, 100).await {
                    if !rank.is_empty() {
                        for s in rank.iter_mut() {
                            s.provider = PROVIDER.into();
                        }
                        let meta = Playlist {
                            provider: PROVIDER.into(),
                            id: listid,
                            name: String::new(),
                            cover: String::new(),
                            track_count: rank.len() as u32,
                            creator: "酷狗音乐".into(),
                            subscribed: false,
                        };
                        return Ok((meta, rank));
                    }
                }
            }
            break;
        }
        let n = raw.len() as u32;
        all.extend(map_concept_tracks(&raw));
        if n < pagesize || (total > 0 && all.len() as u32 >= total) {
            break;
        }
    }
    let meta = Playlist {
        provider: PROVIDER.into(),
        id: listid,
        name: String::new(),
        cover: String::new(),
        track_count: if total > 0 { total } else { all.len() as u32 },
        creator: String::new(),
        subscribed: false,
    };
    Ok((meta, all))
}

pub async fn concept_playlist_tracks_paged(
    app: &AppHandle,
    playlist_id: &str,
    start: usize,
    count: usize,
) -> Result<Vec<Song>, String> {
    let session = ensure_session(app).await?;
    if playlist_id.trim().starts_with("special_") {
        let mut songs = kugou::playlist_tracks_paged(playlist_id, &session.cookie, start, count).await?;
        for s in songs.iter_mut() {
            s.provider = PROVIDER.into();
        }
        return Ok(songs);
    }
    if !has_login(&session) {
        return Ok(Vec::new());
    }
    let listid = kugou::parse_kugou_list_id(playlist_id);
    if listid.is_empty() {
        return Ok(Vec::new());
    }
    let pagesize = count.clamp(10, 50) as u32;
    let page_no = (start / pagesize as usize) as u32 + 1;
    match concept_tracks_raw(&session, &listid, page_no, pagesize).await {
        Ok((raw, _)) if !raw.is_empty() => Ok(map_concept_tracks(&raw)),
        Ok(_) | Err(_) => {
            let mut rank = kugou::get_rank_songs(&session.cookie, &listid, 100)
                .await
                .unwrap_or_default();
            for s in rank.iter_mut() {
                s.provider = PROVIDER.into();
            }
            Ok(rank.into_iter().skip(start).take(count).collect())
        }
    }
}

fn pick_concept_favorite_list(lists: &[Value]) -> Option<Value> {
    let name_of = |item: &Value| {
        item.get("name")
            .or_else(|| item.get("listname"))
            .or_else(|| item.get("specialname"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase()
    };
    let primary = lists.iter().find(|it| {
        let n = name_of(it);
        n.contains("我喜欢") || n.contains("liked music") || n.contains("my favorites")
    });
    if let Some(v) = primary {
        return Some(v.clone());
    }
    let favorite = lists.iter().find(|it| {
        let n = name_of(it);
        n.contains("喜欢") || n.contains("收藏") || n.contains("favorite") || n.contains("liked")
    });
    if let Some(v) = favorite {
        return Some(v.clone());
    }
    lists
        .iter()
        .find(|it| {
            it.get("is_default").and_then(|v| v.as_u64()) == Some(1)
                || it.get("is_def").and_then(|v| v.as_u64()) == Some(1)
        })
        .cloned()
}

fn favorite_list_id_from_item(item: &Value) -> String {
    for key in [
        "listid",
        "list_id",
        "list_create_listid",
        "global_collection_id",
        "global_specialid",
        "id",
    ] {
        if let Some(v) = item.get(key) {
            let s = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if !s.is_empty() {
                return kugou::parse_kugou_list_id(&s);
            }
        }
    }
    String::new()
}

async fn concept_favorite_list_id(session: &ConceptSession) -> Result<String, String> {
    let lists = concept_user_playlists_raw(session).await?;
    Ok(pick_concept_favorite_list(&lists)
        .map(|it| favorite_list_id_from_item(&it))
        .unwrap_or_default())
}

pub async fn concept_liked_hashes(app: &AppHandle) -> Result<Vec<String>, String> {
    let session = ensure_session(app).await?;
    if !has_login(&session) {
        return Ok(Vec::new());
    }
    let listid = concept_favorite_list_id(&session).await?;
    if listid.is_empty() {
        return Ok(Vec::new());
    }
    let mut hashes: Vec<String> = Vec::new();
    let pagesize = 300u32;
    for page in 1..=20u32 {
        let (raw, total) = concept_tracks_raw(&session, &listid, page, pagesize).await?;
        if raw.is_empty() {
            break;
        }
        for item in &raw {
            let h = json_str_any(item, &["hash", "filehash", "FileHash"]).to_lowercase();
            if !h.is_empty() && !hashes.contains(&h) {
                hashes.push(h);
            }
        }
        if raw.len() < pagesize as usize || (total > 0 && hashes.len() as u32 >= total) {
            break;
        }
    }
    Ok(hashes)
}

pub async fn concept_like_toggle(app: &AppHandle, song: &Song, like: bool) -> Result<bool, String> {
    let session = ensure_session(app).await?;
    if !has_login(&session) {
        return Err("请先登录酷狗概念版".into());
    }
    let listid = concept_favorite_list_id(&session).await?;
    if listid.is_empty() {
        return Err("未找到我的喜欢歌单".into());
    }
    let userid = session.get("userid");
    let token = session.get("token");
    let hash = song.hash.clone().unwrap_or_else(|| song.id.clone());
    if like {
        let album_id = song
            .album_id
            .as_deref()
            .unwrap_or("0")
            .parse::<u64>()
            .unwrap_or(0);
        let mixsongid = song
            .album_audio_id
            .as_deref()
            .unwrap_or("0")
            .parse::<u64>()
            .unwrap_or(0);
        let body = concept_request(
            &session,
            "https://gateway.kugou.com",
            "/cloudlist.service/v6/add_song",
            reqwest::Method::POST,
            vec![
                ("last_time", now_secs().to_string()),
                ("last_area", "gztx".into()),
                ("userid", userid.clone()),
                ("token", token.clone()),
            ],
            Some(json!({
                "userid": userid,
                "token": token,
                "listid": listid.parse::<u64>().unwrap_or(0),
                "list_ver": 0,
                "type": 0,
                "slow_upload": 1,
                "scene": "false;null",
                "data": [{
                    "number": 1,
                    "name": song.name,
                    "hash": hash,
                    "size": 0,
                    "sort": 0,
                    "timelen": 0,
                    "bitrate": 0,
                    "album_id": album_id,
                    "mixsongid": mixsongid,
                }],
            })),
            "android",
            vec![],
        )
        .await?;
        if request_failed(&body) {
            return Err(api_error_message(&body));
        }
        Ok(true)
    } else {
        // 找到该歌曲在喜欢歌单中的 fileid 再删除
        let mut file_id: Option<String> = None;
        let pagesize = 300u32;
        for page in 1..=20u32 {
            let (raw, _) = concept_tracks_raw(&session, &listid, page, pagesize).await?;
            if raw.is_empty() {
                break;
            }
            for item in &raw {
                let h = json_str_any(item, &["hash", "filehash", "FileHash"]);
                if h.eq_ignore_ascii_case(&hash) {
                    let fid = json_str_any(item, &["fileid", "file_id"]);
                    if !fid.is_empty() {
                        file_id = Some(fid);
                        break;
                    }
                }
            }
            if file_id.is_some() || raw.len() < pagesize as usize {
                break;
            }
        }
        let Some(fid) = file_id else {
            // 原本就不在喜欢列表里
            return Ok(true);
        };
        let body = concept_request(
            &session,
            "https://gateway.kugou.com",
            "/v4/delete_songs",
            reqwest::Method::POST,
            vec![],
            Some(json!({
                "listid": listid.parse::<u64>().unwrap_or(0),
                "userid": userid,
                "data": [{ "fileid": fid.parse::<u64>().unwrap_or(0) }],
                "type": 0,
                "token": token,
                "list_ver": 0,
            })),
            "android",
            vec![("x-router", "cloudlist.service.kugou.com")],
        )
        .await?;
        if request_failed(&body) {
            return Err(api_error_message(&body));
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypto_matches_reference_vectors() {
        // AES-128? 实际为 AES-256-CBC/PKCS7（key 为 32 字节 UTF-8 字符串）
        assert_eq!(
            crypto_aes_encrypt_with(
                "{\"mobile\":\"13800138000\",\"code\":\"123456\"}",
                &md5_hex_str("0123456789abcdef"),
                &md5_hex_str("0123456789abcdef")[16..32],
            )
            .unwrap(),
            "b79546a82d451f5199a800b32023d64817d9512b670986b68f51b4fd08b6ffcc1ff753deabe20330a7ce2d9ad117fda2"
        );
        assert_eq!(
            crypto_aes_encrypt_with("|1797604094000", LITE_T1_KEY, LITE_T1_IV).unwrap(),
            "9047d7e0795c987a15981bdf7056e87c"
        );
        let t2_plain = "550e8400-e29b-41d4-a716-446655440000|0f607264fc6318a92b9e13c65db7cd3c|02:00:00:00:00:00|ABCDEFGHIJ|1797604094000";
        assert_eq!(
            crypto_aes_encrypt_with(t2_plain, LITE_T2_KEY, LITE_T2_IV).unwrap(),
            "174fcf18c889a2e44b10cdef39bd9d08c914976c945fae4b300b3683a5e628372a6c734169f275254e1a782f3cf0e9ecad87871c31794969eafdb480d99584acd58c768b9bfef87fba5f51855773767684c48e46d2a159e6d0b640d5f586d01f5c6dfe3f1490d070666fd48829f3adcb47a5c1da78ef3e25c6bf873750d19bd4"
        );
    }

    #[test]
    fn rsa_and_mid_match_reference_vectors() {
        let pk_plain = "{\"clienttime_ms\":1797604094000,\"key\":\"0123456789abcdef\"}";
        assert_eq!(
            crypto_rsa_encrypt_lite(pk_plain).unwrap().to_uppercase(),
            "4A88C1CD0A532260F31B15256F4ECDAB1F1C303348DE351209214EF00447A56BB05CA0E7C4F38442C13E9A31FFDB91DF712D8542CEB7C3677EC6CB38A3279AF3FD70DE413CEDACE44C28477FFAD1AB5C8EC9C0BB74EBE9DF06CBB7CC9AB7DA5C02C4279AC0EA0C7C0E87A2A4727EDBD5B4478474CE8BED1A06F95DF0D511DC2D"
        );
        assert_eq!(
            calculate_mid("550e8400-e29b-41d4-a716-446655440000"),
            "308741372901437977228425563242293240765"
        );
    }

    #[test]
    fn lite_android_signature_sorts_params() {
        let params = vec![
            ("b".to_string(), "2".to_string()),
            ("a".to_string(), "1".to_string()),
        ];
        let expected = md5_hex_str(&format!(
            "{ANDROID_SALT_LITE}a=1b=2{ANDROID_SALT_LITE}"
        ));
        assert_eq!(signature_android_lite(&params, ""), expected);
    }
}
