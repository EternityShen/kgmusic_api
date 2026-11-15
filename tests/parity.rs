//! 与原始 Python 实现（`kugou_crypto.py`）的逐项对照测试。
//!
//! 期望值来自原 Python 代码（纯 Python 部分直接运行得到），RSA 原始加密的期望值
//! 由 Python 大整数 `pow(m, e, n)` 独立计算；AES 使用 NIST SP 800-38A 标准向量。

use std::collections::BTreeMap;

use kgmusic_api::crypto::{
    aes_cbc_encrypt_hex, build_concept_cookie, calculate_mid, concept_md5, concept_sign_key,
    concept_signature_android, concept_signature_web, default_query, hex_decode,
    rsa_pkcs1v15_encrypt_hex, rsa_raw_encrypt_hex,
};
use kgmusic_api::model::{Device, Session};

fn params() -> BTreeMap<String, String> {
    let mut p = BTreeMap::new();
    p.insert("appid".to_string(), "3116".to_string());
    p.insert("type".to_string(), "1".to_string());
    p.insert("qrcode".to_string(), "ABC".to_string());
    p
}

fn fixed_session() -> Session {
    Session {
        token: "tok".into(),
        userid: "42".into(),
        vip_type: String::new(),
        device: Device {
            guid: "g".into(),
            mid: "m".into(),
            dev: "dev".into(),
            mac: "mac".into(),
            dfid: "dfid".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn md5_matches_python() {
    assert_eq!(concept_md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(concept_md5(""), "d41d8cd98f00b204e9800998ecf8427e");
}

#[test]
fn signatures_match_python() {
    assert_eq!(
        concept_signature_web(&params()),
        "16ea39caee3f2a8d2896e93559cb7824"
    );
    assert_eq!(
        concept_signature_android(&params(), "BODY"),
        "cd9375cfa0feac4fbe9e2065460b8f12"
    );
    assert_eq!(
        concept_sign_key("HASH", "MID", "42", "3116"),
        "5e61c97183f090221160c2b18d1b20de"
    );
}

#[test]
fn mid_matches_python_bigint() {
    assert_eq!(
        calculate_mid("some-guid"),
        "118782797442791718777451695671515560799"
    );
}

#[test]
fn cookie_matches_python() {
    assert_eq!(
        build_concept_cookie(&fixed_session()),
        "token=tok; userid=42; vip_type=6; dfid=dfid; KUGOU_API_MID=m; KUGOU_API_GUID=g; KUGOU_API_DEV=DEV; KUGOU_API_MAC=mac"
    );
}

#[test]
fn default_query_matches_python() {
    let (query, device) = default_query(&fixed_session(), 1_700_000_000, true);
    let mut expected = BTreeMap::new();
    expected.insert("dfid".to_string(), "dfid".to_string());
    expected.insert("mid".to_string(), "m".to_string());
    expected.insert("uuid".to_string(), "-".to_string());
    expected.insert("appid".to_string(), "3116".to_string());
    expected.insert("clientver".to_string(), "11440".to_string());
    expected.insert("clienttime".to_string(), "1700000000".to_string());
    expected.insert("token".to_string(), "tok".to_string());
    expected.insert("userid".to_string(), "42".to_string());
    assert_eq!(query, expected);
    // normalize_device 会把 dev 转大写
    assert_eq!(device.dev, "DEV");
}

#[test]
fn rsa_pkcs1v15_parses_pem_and_produces_expected_length() {
    let ct = rsa_pkcs1v15_encrypt_hex(b"hello", None).unwrap();
    // 1024-bit key → 128 字节密文 → 256 个 hex 字符
    assert_eq!(ct.len(), 256);
    assert!(ct.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn rsa_raw_matches_independent_python_bigint() {
    let payload = br#"{"aes":"k","uid":0,"token":"t"}"#;
    assert_eq!(
        rsa_raw_encrypt_hex(payload, None).unwrap(),
        "92ea382e4529a97cd91934a564a7296c420bec00583c18e011c10b1b9c382cfb\
         50d061ad9bf5b7fcf2f1ee5ab24d39e8eeb253e1cba9b16b7fd49b91c24eb434\
         f0dcc035eaad1762b14492407feeadd9e7e96398f1935bb12a2be5fd7760c22d\
         1d4e7a8a74e3ade0d4339196a1e992ea3c5387811cb2b32d6c1956534a790c3b"
    );
}

fn nist_plaintext() -> Vec<u8> {
    hex_decode("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52ef")
        .unwrap()
}

#[test]
fn aes256_cbc_matches_nist_sp800_38a() {
    let key =
        hex_decode("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4").unwrap();
    let iv = hex_decode("000102030405060708090a0b0c0d0e0f").unwrap();
    let ct = aes_cbc_encrypt_hex(&nist_plaintext(), &key, &iv).unwrap();

    // 前 3 个分组应与 NIST 向量一致（第 4 个分组是 PKCS#7 填充块）
    assert!(ct.starts_with(
        "f58c4c04d6e5f1ba779eabfb5f7bfbd6\
         9cfc4e967edb808d679f777bc6702c7d\
         39f23369a9d9bacfa530e26304231461"
    ));
    assert_eq!(ct.len(), 64 * 2); // 48 字节明文 + 16 字节填充
}

#[test]
fn aes128_cbc_matches_nist_sp800_38a() {
    let key = hex_decode("2b7e151628aed2a6abf7158809cf4f3c").unwrap();
    let iv = hex_decode("000102030405060708090a0b0c0d0e0f").unwrap();
    let ct = aes_cbc_encrypt_hex(&nist_plaintext(), &key, &iv).unwrap();

    assert!(ct.starts_with(
        "7649abac8119b246cee98e9b12e9197d\
         5086cb9b507219ee95db113a917678b2\
         73bed6b8e3c1743b7116e69e22229516"
    ));
    assert_eq!(ct.len(), 64 * 2);
}
