//! 酷狗概念版加密 / 签名工具。
//!
//! 由 `kugou_crypto.py`（移植自 [MusicBot-Go](https://github.com/liuran001/MusicBot-Go)
//! 的 `concept_crypto.go`）逐函数移植而来。
//!
//! 提供：MD5 签名、AES-CBC 加解密、RSA 加密、随机数 / 设备信息、Cookie 构建等。
#![allow(dead_code)]

use std::collections::BTreeMap;

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use md5::{Digest, Md5};
use rand::Rng;
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::{Device, Session};

// ============ 常量 (来自 concept_client.go) ============
pub const CONCEPT_APPID: &str = "3116";
pub const CONCEPT_CLIENT_VER: &str = "11440";
pub const CONCEPT_SRC_APPID: &str = "2919";
pub const CONCEPT_QR_APPID: &str = "1001";
pub const CONCEPT_UA: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";
pub const CONCEPT_QR_TEXT_URL: &str =
    "https://h5.kugou.com/apps/loginQRCode/html/index.html?appid=3116&";
pub const CONCEPT_ROUTE_USER: &str = "usercenter.kugou.com";
pub const CONCEPT_ROUTE_TRACK: &str = "trackercdn.kugou.com";
pub const CONCEPT_KGT_HASH: &str = "5d816a0";
pub const CONCEPT_KGRF: &str = "B9EDA08A64250DEFFBCADDEE00F8F25F";
pub const CONCEPT_PAGE_ID: &str = "967177915";
pub const CONCEPT_PPAGE_ID: &str = "356753938,823673182,967485191";
pub const CONCEPT_SIGN_SECRET: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
pub const CONCEPT_PLAY_SECRET: &str = "185672dd44712f60bb1736df5a377e82";
pub const CONCEPT_REFRESH_KEY: &str = "c24f74ca2820225badc01946dba4fdf7";
pub const CONCEPT_REFRESH_IV: &str = "adc01946dba4fdf7";
pub const CONCEPT_T2_KEY: &str = "fd14b35e3f81af3817a20ae7adae7020";
pub const CONCEPT_T2_IV: &str = "17a20ae7adae7020";
pub const CONCEPT_T1_KEY: &str = "5e4ef500e9597fe004bd09a46d8add98";
pub const CONCEPT_T1_IV: &str = "04bd09a46d8add98";
pub const CONCEPT_T2_FIXED_PART: &str = "0f607264fc6318a92b9e13c65db7cd3c";
pub const DEFAULT_CONCEPT_VIP_TYPE: &str = "6";

/// 搜索 / 网关用的 key
pub const KUGOU_GATEWAY_SIGN_KEY: &str = "OIlwieks28dk2k092lksi2UIkp";
pub const KUGOU_PLAY_SIGN_KEY: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";

pub const CONCEPT_LOGIN_BASE_URL: &str = "https://login-user.kugou.com";
pub const CONCEPT_LOGIN_TOKEN_URL: &str = "http://login.user.kugou.com/v5/login_by_token";
pub const CONCEPT_GATEWAY_BASE_URL: &str = "https://gateway.kugou.com";
pub const CONCEPT_USER_SERVICE_BASE_URL: &str = "https://userservice.kugou.com";
pub const CONCEPT_VIP_BASE_URL: &str = "https://kugouvip.kugou.com";

/// RSA 公钥
///
/// 注意：base64 按 64 字符折行，`rsa` crate 使用严格的 RFC 7468 解析器，
/// 不接受原 Python 版本那样的单行超长 base64。
pub const CONCEPT_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----
MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDECi0Np2UR87scwrvTr72L6oO0
1rBbbBPriSDFPxr3Z5syug0O24QyQO8bg27+0+4kBzTBTBOZ/WWU0WryL1JSXRTX
LgFVxtzIY41Pe7lPOgsfTCn5kZcvKhYKJesKnnJDNr5/abvTGf+rHG3YRwsCHcQ0
8/q6ifSioBszvb3QiwIDAQAB
-----END PUBLIC KEY-----";

// ============ 轻量工具 ============

/// 小写 hex 编码。
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// hex 解码（大小写均可），非法输入报错。
pub fn hex_decode(s: &str) -> Result<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return Err(Error::Crypto("hex 字符串长度为奇数".into()));
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    let val = |c: u8| -> Result<u8> {
        match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err(Error::Crypto(format!("非法 hex 字符: {}", c as char))),
        }
    };
    for pair in bytes.chunks(2) {
        out.push((val(pair[0])? << 4) | val(pair[1])?);
    }
    Ok(out)
}

/// 当前 Unix 时间戳（秒）。
pub fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// 当前时间的 ISO-8601 UTC 字符串，如 `2024-01-01T00:00:00Z`。
pub fn now_iso8601_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

// ============ MD5 ============

/// `md5(text)` 的小写十六进制字符串。
pub fn concept_md5(text: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

// ============ 签名 ============

/// 把有序的 KV 参数拼成 `k=v` 串（与 Go/Python 实现一致，无分隔符）。
fn build_kv(params: &BTreeMap<String, String>) -> String {
    let mut builder = String::new();
    for (k, v) in params {
        builder.push_str(k);
        builder.push('=');
        builder.push_str(v);
    }
    builder
}

/// Web 签名: `MD5(KUGOU_PLAY_SIGN_KEY + 排序拼接的KV + KUGOU_PLAY_SIGN_KEY)`。
pub fn concept_signature_web(params: &BTreeMap<String, String>) -> String {
    let mut builder = String::from(KUGOU_PLAY_SIGN_KEY);
    builder.push_str(&build_kv(params));
    builder.push_str(KUGOU_PLAY_SIGN_KEY);
    concept_md5(&builder)
}

/// Android 签名: `MD5(CONCEPT_SIGN_SECRET + 排序拼接的KV + body + CONCEPT_SIGN_SECRET)`。
pub fn concept_signature_android(params: &BTreeMap<String, String>, body: &str) -> String {
    let mut builder = String::from(CONCEPT_SIGN_SECRET);
    builder.push_str(&build_kv(params));
    builder.push_str(body);
    builder.push_str(CONCEPT_SIGN_SECRET);
    concept_md5(&builder)
}

/// 播放 / 下载链接的 `key` 参数签名。
pub fn concept_sign_key(hash_val: &str, mid: &str, user_id: &str, app_id: &str) -> String {
    concept_md5(&format!(
        "{}{}{}{}{}",
        hash_val.trim().to_lowercase(),
        CONCEPT_PLAY_SECRET,
        app_id.trim(),
        mid.trim(),
        user_id.trim()
    ))
}

// ============ AES-CBC ============

/// PKCS#7 填充（长度整除块大小时补满一块）。
pub fn pkcs7_pad(data: &[u8], block_size: usize) -> Vec<u8> {
    let padding = block_size - (data.len() % block_size);
    let mut out = Vec::with_capacity(data.len() + padding);
    out.extend_from_slice(data);
    out.extend(std::iter::repeat_n(padding as u8, padding));
    out
}

/// PKCS#7 去填充，失败返回错误。
pub fn pkcs7_unpad(data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty() || data.len() % 16 != 0 {
        return Err(Error::Crypto("非法的 PKCS#7 数据长度".into()));
    }
    let padding = *data.last().unwrap() as usize;
    if padding == 0 || padding > 16 || padding > data.len() {
        return Err(Error::Crypto("非法的 PKCS#7 填充".into()));
    }
    if data[data.len() - padding..] != vec![padding as u8; padding][..] {
        return Err(Error::Crypto("非法的 PKCS#7 填充值".into()));
    }
    Ok(data[..data.len() - padding].to_vec())
}

/// 按密钥长度选择 AES-128 / AES-192 / AES-256 单块加解密。
enum AesCipher {
    A128(Aes128),
    A192(Aes192),
    A256(Aes256),
}

impl AesCipher {
    fn new(key: &[u8]) -> Result<Self> {
        let err = |e: aes::cipher::InvalidLength| Error::Crypto(e.to_string());
        Ok(match key.len() {
            16 => AesCipher::A128(Aes128::new_from_slice(key).map_err(err)?),
            24 => AesCipher::A192(Aes192::new_from_slice(key).map_err(err)?),
            32 => AesCipher::A256(Aes256::new_from_slice(key).map_err(err)?),
            n => return Err(Error::Crypto(format!("非法 AES 密钥长度: {n}"))),
        })
    }

    fn encrypt_block(&self, block: &mut [u8; 16]) {
        let b = GenericArray::from_mut_slice(block);
        match self {
            AesCipher::A128(c) => c.encrypt_block(b),
            AesCipher::A192(c) => c.encrypt_block(b),
            AesCipher::A256(c) => c.encrypt_block(b),
        }
    }

    fn decrypt_block(&self, block: &mut [u8; 16]) {
        let b = GenericArray::from_mut_slice(block);
        match self {
            AesCipher::A128(c) => c.decrypt_block(b),
            AesCipher::A192(c) => c.decrypt_block(b),
            AesCipher::A256(c) => c.decrypt_block(b),
        }
    }
}

fn cbc_encrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    if iv.len() != 16 {
        return Err(Error::Crypto(format!("非法 IV 长度: {}", iv.len())));
    }
    let cipher = AesCipher::new(key)?;
    let padded = pkcs7_pad(data, 16);
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks(16) {
        let mut block = [0u8; 16];
        for i in 0..16 {
            block[i] = chunk[i] ^ prev[i];
        }
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
        prev = block;
    }
    Ok(out)
}

fn cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    if iv.len() != 16 {
        return Err(Error::Crypto(format!("非法 IV 长度: {}", iv.len())));
    }
    if data.is_empty() || data.len() % 16 != 0 {
        return Err(Error::Crypto("密文长度不是 16 的整数倍".into()));
    }
    let cipher = AesCipher::new(key)?;
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let mut block = [0u8; 16];
        block.copy_from_slice(chunk);
        let cipher_block = block;
        cipher.decrypt_block(&mut block);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        out.extend_from_slice(&block);
        prev = cipher_block;
    }
    pkcs7_unpad(&out)
}

/// AES-CBC 加密，输出 hex。
pub fn aes_cbc_encrypt_hex(payload: &[u8], key: &[u8], iv: &[u8]) -> Result<String> {
    Ok(hex_encode(&cbc_encrypt(key, iv, payload)?))
}

/// AES-CBC 加密 JSON（紧凑格式），输出 hex。
pub fn aes_cbc_encrypt_json_hex(payload: &Value, key: &[u8], iv: &[u8]) -> Result<String> {
    let bytes = serde_json::to_vec(payload)?;
    aes_cbc_encrypt_hex(&bytes, key, iv)
}

/// AES-CBC 加密字符串，输出 hex。
pub fn aes_cbc_encrypt_string_hex(text: &str, key: &[u8], iv: &[u8]) -> Result<String> {
    aes_cbc_encrypt_hex(text.as_bytes(), key, iv)
}

/// AES-CBC 解密 hex，返回原始字节。
pub fn aes_cbc_decrypt_bytes(cipher_hex: &str, key: &[u8], iv: &[u8]) -> Result<Vec<u8>> {
    let data = hex_decode(cipher_hex)?;
    cbc_decrypt(key, iv, &data)
}

/// AES-CBC 解密 hex，返回 UTF-8 字符串。
pub fn aes_cbc_decrypt_hex(cipher_hex: &str, key: &str, iv: &str) -> Result<String> {
    let bytes = aes_cbc_decrypt_bytes(cipher_hex, key.as_bytes(), iv.as_bytes())?;
    String::from_utf8(bytes).map_err(|e| Error::Crypto(e.to_string()))
}

/// 自动生成 key/iv 的 AES 加密，返回 `(cipher_hex, temp_key)`。
pub fn aes_cbc_encrypt_hex_auto(payload: &[u8]) -> Result<(String, String)> {
    let temp_key = random_alpha_num(16).to_lowercase();
    let md5_text = concept_md5(&temp_key);
    let key = &md5_text[..32];
    let iv = &key[key.len() - 16..];
    Ok((
        aes_cbc_encrypt_hex(payload, key.as_bytes(), iv.as_bytes())?,
        temp_key,
    ))
}

/// 设备注册用的 AES 加密，返回 `(base64_cipher, temp_key)`。
pub fn playlist_aes_encrypt(payload: &Value) -> Result<(String, String)> {
    use base64::Engine as _;

    let temp_key = random_alpha(6).to_lowercase();
    let md5_text = concept_md5(&temp_key);
    let key = &md5_text[..16];
    let iv = &md5_text[16..32];

    let plain = serde_json::to_vec(payload)?;
    let encrypted = cbc_encrypt(key.as_bytes(), iv.as_bytes(), &plain)?;
    Ok((
        base64::engine::general_purpose::STANDARD.encode(encrypted),
        temp_key,
    ))
}

/// 解密设备注册接口返回的原始密文，返回 UTF-8 字符串。
pub fn playlist_aes_decrypt_from_binary(body: &[u8], temp_key: &str) -> Result<String> {
    let md5_text = concept_md5(temp_key);
    let key = &md5_text[..16];
    let iv = &md5_text[16..32];
    let plain = cbc_decrypt(key.as_bytes(), iv.as_bytes(), body)?;
    String::from_utf8(plain).map_err(|e| Error::Crypto(e.to_string()))
}

// ============ RSA ============

fn rsa_public_key(public_key_pem: Option<&str>) -> Result<RsaPublicKey> {
    let pem = public_key_pem.unwrap_or(CONCEPT_PUBLIC_KEY_PEM);
    RsaPublicKey::from_public_key_pem(pem).map_err(|e| Error::Crypto(e.to_string()))
}

/// RSA PKCS#1 v1.5 加密，输出 hex。
pub fn rsa_pkcs1v15_encrypt_hex(payload: &[u8], public_key_pem: Option<&str>) -> Result<String> {
    let key = rsa_public_key(public_key_pem)?;
    let mut rng = rand::thread_rng();
    let encrypted = key
        .encrypt(&mut rng, Pkcs1v15Encrypt, payload)
        .map_err(|e| Error::Crypto(e.to_string()))?;
    Ok(hex_encode(&encrypted))
}

/// RSA PKCS#1 v1.5 加密 JSON（紧凑格式），输出 hex。
pub fn rsa_pkcs1v15_encrypt_json(payload: &Value, public_key_pem: Option<&str>) -> Result<String> {
    let bytes = serde_json::to_vec(payload)?;
    rsa_pkcs1v15_encrypt_hex(&bytes, public_key_pem)
}

/// RSA 原始加密（直接 `m^e mod n`），输出定长 hex。
pub fn rsa_raw_encrypt_hex(payload: &[u8], public_key_pem: Option<&str>) -> Result<String> {
    let key = rsa_public_key(public_key_pem)?;
    let n = key.n();
    let e = key.e();
    let key_length = n.bits().div_ceil(8);
    if payload.len() > key_length {
        return Err(Error::Crypto("RSA 明文超过密钥长度".into()));
    }
    let mut padded = vec![0u8; key_length - payload.len()];
    padded.extend_from_slice(payload);
    let m = rsa::BigUint::from_bytes_be(&padded);
    let c = m.modpow(e, n);
    Ok(format!("{:0width$x}", c, width = key_length * 2))
}

// ============ 随机数 ============

/// 随机 UUID v4 字符串。
pub fn random_guid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// 随机大写字母 + 数字串。
pub fn random_alpha_num(length: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::thread_rng();
    (0..length)
        .map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char)
        .collect()
}

/// 随机小写字母串。
pub fn random_alpha(length: usize) -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let mut rng = rand::thread_rng();
    (0..length)
        .map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char)
        .collect()
}

/// 从 guid 计算 mid: `MD5(guid)` 转十进制。
pub fn calculate_mid(guid: &str) -> String {
    let digest = concept_md5(guid);
    u128::from_str_radix(&digest, 16)
        .map(|v| v.to_string())
        .unwrap_or_default()
}

// ============ 设备信息 ============

/// 补全设备信息（缺失则随机生成），`dev` 统一大写。
pub fn normalize_device(mut device: Device) -> Device {
    if device.guid.is_empty() {
        device.guid = concept_md5(&random_guid());
    }
    if device.mid.is_empty() {
        device.mid = calculate_mid(&device.guid);
    }
    if device.dev.is_empty() {
        device.dev = random_alpha(10);
    }
    device.dev = device.dev.to_uppercase();
    if device.mac.is_empty() {
        device.mac = "02:00:00:00:00:00".into();
    }
    if device.dfid.is_empty() {
        device.dfid = "-".into();
    }
    device
}

// ============ Cookie 构建 ============

fn push_kv(pairs: &mut Vec<String>, k: &str, v: &str) {
    let v = v.trim();
    if !v.is_empty() {
        pairs.push(format!("{k}={v}"));
    }
}

/// 根据会话构建设备 Cookie。
pub fn build_concept_cookie(state: &Session) -> String {
    let mut pairs: Vec<String> = Vec::new();
    let device = normalize_device(state.device.clone());

    push_kv(&mut pairs, "token", &state.token);
    push_kv(&mut pairs, "userid", &state.userid);
    push_kv(&mut pairs, "t1", &state.t1);
    push_kv(&mut pairs, "vip_token", &state.vip_token);
    let vip_type = if state.vip_type.trim().is_empty() {
        DEFAULT_CONCEPT_VIP_TYPE
    } else {
        state.vip_type.as_str()
    };
    push_kv(&mut pairs, "vip_type", vip_type);
    push_kv(&mut pairs, "dfid", &device.dfid);
    push_kv(&mut pairs, "KUGOU_API_MID", &device.mid);
    push_kv(&mut pairs, "KUGOU_API_GUID", &device.guid);
    push_kv(&mut pairs, "KUGOU_API_DEV", &device.dev);
    push_kv(&mut pairs, "KUGOU_API_MAC", &device.mac);
    pairs.join("; ")
}

/// 构建默认查询参数，返回 `(参数表, 规范化设备)`。
pub fn default_query(
    state: &Session,
    now_ts: i64,
    include_auth: bool,
) -> (BTreeMap<String, String>, Device) {
    let device = normalize_device(state.device.clone());
    let mut params: BTreeMap<String, String> = BTreeMap::new();
    params.insert("dfid".into(), device.dfid.clone());
    params.insert("mid".into(), device.mid.clone());
    params.insert("uuid".into(), "-".into());
    params.insert("appid".into(), CONCEPT_APPID.into());
    params.insert("clientver".into(), CONCEPT_CLIENT_VER.into());
    params.insert("clienttime".into(), now_ts.to_string());
    if include_auth || !state.token.is_empty() || !state.userid.is_empty() {
        if !state.token.is_empty() {
            params.insert("token".into(), state.token.clone());
        }
        if !state.userid.is_empty() {
            params.insert("userid".into(), state.userid.clone());
        }
    }
    (params, device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn md5_matches_reference() {
        assert_eq!(concept_md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(concept_md5(""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn hex_roundtrip() {
        let data = vec![0u8, 1, 15, 16, 255, 128];
        assert_eq!(hex_decode(&hex_encode(&data)).unwrap(), data);
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn pkcs7_roundtrip() {
        for len in [0usize, 1, 15, 16, 17, 31, 32] {
            let data = vec![7u8; len];
            let padded = pkcs7_pad(&data, 16);
            assert_eq!(padded.len() % 16, 0);
            assert!(padded.len() > len);
            assert_eq!(pkcs7_unpad(&padded).unwrap(), data);
        }
    }

    #[test]
    fn aes_roundtrip_128_and_256() {
        // AES-128 (playlist)
        let key = concept_md5("abcdef");
        let k = &key[..16];
        let iv = &key[16..32];
        let ct = aes_cbc_encrypt_hex(b"hello kugou", k.as_bytes(), iv.as_bytes()).unwrap();
        let pt = aes_cbc_decrypt_hex(&ct, k, iv).unwrap();
        assert_eq!(pt, "hello kugou");

        // AES-256 (aes_cbc_encrypt_hex_auto 的 key 为 32 字节)
        let (ct2, temp) = aes_cbc_encrypt_hex_auto(b"payload").unwrap();
        assert_eq!(temp.len(), 16);
        let md5_text = concept_md5(&temp);
        let key2 = &md5_text[..32];
        let iv2 = &key2[key2.len() - 16..];
        assert_eq!(aes_cbc_decrypt_hex(&ct2, key2, iv2).unwrap(), "payload");
    }

    #[test]
    fn playlist_encrypt_decrypt_roundtrip() {
        let value = json!({"availableRamSize": 4983533568u64, "brand": "Redmi"});
        let (cipher_b64, temp_key) = playlist_aes_encrypt(&value).unwrap();
        use base64::Engine as _;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(cipher_b64)
            .unwrap();
        let plain = playlist_aes_decrypt_from_binary(&raw, &temp_key).unwrap();
        assert_eq!(plain, serde_json::to_string(&value).unwrap());
    }

    #[test]
    fn signature_web_is_deterministic() {
        let mut params = BTreeMap::new();
        params.insert("appid".to_string(), "3116".to_string());
        params.insert("type".to_string(), "1".to_string());
        // 手工计算：MD5(secret + "appid=3116type=1" + secret)
        let expect = concept_md5(&format!(
            "{}{}{}",
            KUGOU_PLAY_SIGN_KEY, "appid=3116type=1", KUGOU_PLAY_SIGN_KEY
        ));
        assert_eq!(concept_signature_web(&params), expect);
    }

    #[test]
    fn sign_key_lowercases_and_trims() {
        let a = concept_sign_key(" ABC ", " mid ", "42", "3116");
        let b = concept_sign_key("abc", "mid", "42", "3116");
        assert_eq!(a, b);
    }

    #[test]
    fn mid_is_decimal_of_md5() {
        let mid = calculate_mid("test-guid");
        let expect = u128::from_str_radix(&concept_md5("test-guid"), 16)
            .unwrap()
            .to_string();
        assert_eq!(mid, expect);
        assert!(mid.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn device_normalization_fills_defaults() {
        let d = normalize_device(Device::default());
        assert_eq!(d.guid.len(), 32); // md5(random uuid) 的十六进制
        assert!(d.guid.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!d.mid.is_empty());
        assert_eq!(d.dev.len(), 10);
        assert_eq!(d.dev, d.dev.to_uppercase());
        assert_eq!(d.mac, "02:00:00:00:00:00");
        assert_eq!(d.dfid, "-");
    }

    #[test]
    fn cookie_contains_expected_pairs() {
        let s = Session {
            token: "tok".into(),
            userid: "123".into(),
            device: Device {
                guid: "g".into(),
                mid: "m".into(),
                dev: "DEV".into(),
                mac: "mac".into(),
                dfid: "dfid".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let cookie = build_concept_cookie(&s);
        assert!(cookie.contains("token=tok"));
        assert!(cookie.contains("userid=123"));
        assert!(cookie.contains("vip_type=6"));
        assert!(cookie.contains("KUGOU_API_MID=m"));
        assert!(cookie.contains("KUGOU_API_DEV=DEV"));
    }
}
