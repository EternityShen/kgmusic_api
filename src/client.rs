//! 酷狗概念版客户端：搜索 / 设备注册 / 扫码登录 / 获取下载链接 / 下载文件。
//!
//! 由 `kugou_client.py` 移植而来。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};

use crate::crypto::*;
use crate::error::{Error, Result};
use crate::model::*;
use crate::session::{has_usable_session, save_session, Paths};
use crate::util::value_string;

/// 搜索接口。
pub const SONG_SEARCH_URL: &str = "http://songsearch.kugou.com/song_search_v2";
/// 歌曲详情网关。
pub const GATEWAY_TRACK_URL: &str = "https://gateway.kugou.com/v3/album_audio/audio";

/// 酷狗概念版 API 客户端。
///
/// 内部持有一个同步 `reqwest` 客户端和运行时文件目录（[`Paths`]）。
#[derive(Debug, Clone)]
pub struct Api {
    http: reqwest::blocking::Client,
    paths: Paths,
}

impl Api {
    /// 创建客户端，运行时文件使用指定的基础目录。
    pub fn new(paths: Paths) -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .user_agent("Mozilla/5.0 (Linux; Android 10; SM-G981B) AppleWebKit/537.36")
            .build()?;
        Ok(Self { http, paths })
    }

    /// 创建客户端，运行时文件放在当前工作目录。
    pub fn new_in_current_dir() -> Result<Self> {
        Self::new(Paths::current())
    }

    /// 使用自定义的 `reqwest` 客户端与目录。
    pub fn with_client(paths: Paths, http: reqwest::blocking::Client) -> Self {
        Self { http, paths }
    }

    /// 底层 HTTP 客户端。
    pub fn http(&self) -> &reqwest::blocking::Client {
        &self.http
    }

    /// 运行时文件目录。
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    // ============ 搜索 (不需要登录) ============

    /// 按关键词搜索歌曲（最多 `limit` 条）。
    pub fn search(&self, keyword: &str, limit: usize) -> Result<Vec<SearchResult>> {
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return Ok(Vec::new());
        }
        let mut params: BTreeMap<String, String> = BTreeMap::new();
        params.insert("keyword".into(), keyword.to_string());
        params.insert("platform".into(), "WebFilter".into());
        params.insert("format".into(), "json".into());
        params.insert("page".into(), "1".into());
        params.insert("pagesize".into(), limit.to_string());

        let data: Value = self
            .http
            .get(SONG_SEARCH_URL)
            .query(&params)
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;

        let lists = data
            .pointer("/data/lists")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut results = Vec::new();
        for item in lists {
            let file_hash = value_string(item.get("FileHash")).trim().to_lowercase();
            if file_hash.is_empty() {
                continue;
            }
            results.push(SearchResult {
                name: crate::util::clean_em(&value_string(item.get("SongName"))),
                artist: crate::util::clean_em(&value_string(item.get("SingerName"))),
                album: crate::util::clean_em(&value_string(item.get("AlbumName"))),
                album_id: value_string(item.get("AlbumID")).trim().to_string(),
                hash: file_hash,
                hq_hash: value_string(item.get("HQFileHash")).trim().to_lowercase(),
                sq_hash: value_string(item.get("SQFileHash")).trim().to_lowercase(),
                res_hash: value_string(item.get("ResFileHash")).trim().to_lowercase(),
                duration: item.get("Duration").and_then(Value::as_i64).unwrap_or(0),
                audio_id: value_string(item.get("AudioID")),
                mix_song_id: value_string(item.get("MixSongID")),
                cover_url: parse_search_cover(&item),
            });
        }
        results.truncate(limit);
        Ok(results)
    }

    // ============ 歌曲详情 (gateway) ============

    /// 通过网关获取歌曲详情；查不到时返回 `Ok(None)`。
    pub fn track_info(&self, hash_val: &str) -> Result<Option<TrackInfo>> {
        for attempt in 0..3 {
            let body = json!({
                "area_code": "1",
                "show_privilege": "1",
                "show_album_info": "1",
                "is_publish": "",
                "appid": 1005,
                "clientver": 11451,
                "mid": "211008",
                "dfid": "-",
                "clienttime": unix_now(),
                "key": KUGOU_GATEWAY_SIGN_KEY,
                "data": [{ "hash": hash_val.trim().to_uppercase(), "album_audio_id": "0" }],
            });

            let parsed = self
                .http
                .post(GATEWAY_TRACK_URL)
                .header("Content-Type", "application/json")
                .header("KG-THash", "13a3164")
                .header("KG-RC", "1")
                .header("KG-Fake", "0")
                .header("KG-RF", "00869891")
                .header(
                    "User-Agent",
                    "Android712-AndroidPhone-11451-376-0-FeeCacheUpdate-wifi",
                )
                .header("x-router", "kmr.service.kugou.com")
                .json(&body)
                .timeout(Duration::from_secs(20))
                .send()
                .ok()
                .and_then(|resp| resp.json::<Value>().ok());

            if let Some(data) = parsed {
                if let Some(item) = extract_first_item(&data) {
                    return Ok(Some(parse_track(&item, hash_val)));
                }
            }
            if attempt < 2 {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        Ok(None)
    }

    // ============ 设备注册 ============

    /// 注册设备以获取 `dfid`。
    pub fn register_device(&self, state: &mut Session, force: bool) -> Result<Device> {
        let mut device = normalize_device(state.device.clone());
        if force {
            device.dfid = "-".into();
        }

        let mut tmp = state.clone();
        tmp.device = device.clone();
        let (mut query, _) = default_query(&tmp, unix_now(), false);

        let body_value = json!({
            "availableRamSize": 4983533568u64,
            "availableRomSize": 48114719u64,
            "availableSDSize": 48114717u64,
            "basebandVer": "",
            "batteryLevel": 100,
            "batteryStatus": 3,
            "brand": "Redmi",
            "buildSerial": "unknown",
            "device": "marble",
            "imei": device.guid,
            "imsi": "",
            "manufacturer": "Xiaomi",
            "uuid": device.guid,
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
        let (body_cipher, body_key) = playlist_aes_encrypt(&body_value)?;

        let uid: i64 = if state.userid.trim().is_empty() {
            0
        } else {
            state
                .userid
                .trim()
                .parse()
                .map_err(|_| Error::Api(format!("userid 不是数字: {}", state.userid)))?
        };
        let p = rsa_pkcs1v15_encrypt_json(
            &json!({
                "aes": body_key,
                "uid": uid,
                "token": state.token.trim(),
            }),
            None,
        )?;

        query.insert("part".into(), "1".into());
        query.insert("platid".into(), "1".into());
        query.insert("p".into(), p);
        let signature = concept_signature_android(&query, &body_cipher);
        query.insert("signature".into(), signature);

        let url = format!("{CONCEPT_USER_SERVICE_BASE_URL}/risk/v2/r_register_dev");
        let registered = self.register_dev_request(&url, &query, &body_cipher, &body_key);

        match registered {
            Ok(Some(dfid)) => {
                device.dfid = dfid;
                device.source = Some("register/dev".into());
            }
            Ok(None) => {
                if force {
                    return Err(Error::Api("设备注册未返回 dfid".into()));
                }
                if device.dfid.is_empty() {
                    device.dfid = random_alpha_num(24);
                }
                device.source = Some("fallback".into());
            }
            Err(e) => {
                if force {
                    return Err(e);
                }
                if device.dfid.is_empty() {
                    device.dfid = random_alpha_num(24);
                }
                device.source = Some("fallback".into());
            }
        }

        device.updated_at = Some(now_iso8601_utc());
        Ok(device)
    }

    fn register_dev_request(
        &self,
        url: &str,
        query: &BTreeMap<String, String>,
        body_cipher: &str,
        body_key: &str,
    ) -> Result<Option<String>> {
        let resp = self
            .http
            .post(url)
            .query(query)
            .header("Content-Type", "text/plain;charset=UTF-8")
            .header("User-Agent", CONCEPT_UA)
            .header("kg-rc", "1")
            .header("kg-thash", CONCEPT_KGT_HASH)
            .header("kg-rec", "1")
            .header("kg-rf", CONCEPT_KGRF)
            .body(body_cipher.to_string())
            .timeout(Duration::from_secs(20))
            .send()?;
        let bytes = resp.bytes()?;
        let decoded = playlist_aes_decrypt_from_binary(&bytes, body_key)?;
        let resp_data: Value = serde_json::from_str(&decoded)?;
        Ok(resp_data
            .pointer("/data/dfid")
            .map(|v| value_string(Some(v)).trim().to_string())
            .filter(|s| !s.is_empty()))
    }

    /// 确保设备已注册：没有可用 `dfid` 时自动注册。
    pub fn ensure_device(&self, state: &mut Session) -> Result<Device> {
        let device = normalize_device(state.device.clone());
        let complete = !device.dfid.is_empty()
            && !device.guid.is_empty()
            && !device.mid.is_empty()
            && !device.dev.is_empty()
            && !device.mac.is_empty();
        if complete && device.dfid != "-" {
            return Ok(device);
        }
        self.register_device(state, false)
    }

    // ============ 扫码登录 ============

    /// 生成登录二维码（同时把会话写入磁盘）。
    pub fn create_qrcode(&self, state: &mut Session) -> Result<QrCodeInfo> {
        state.device = self.ensure_device(state)?;

        let (mut query, _) = default_query(state, unix_now(), true);
        query.insert("appid".into(), CONCEPT_QR_APPID.into());
        query.insert("type".into(), "1".into());
        query.insert("plat".into(), "4".into());
        query.insert("qrcode_txt".into(), CONCEPT_QR_TEXT_URL.into());
        query.insert("srcappid".into(), CONCEPT_SRC_APPID.into());
        let signature = concept_signature_web(&query);
        query.insert("signature".into(), signature);

        let url = format!("{CONCEPT_LOGIN_BASE_URL}/v2/qrcode");
        let data: Value = concept_headers(self.http.get(&url))
            .query(&query)
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;
        debug_dump("create_qrcode", &data);

        let qr_key = data
            .pointer("/data/qrcode")
            .map(|v| value_string(Some(v)).trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::Api("二维码 key 为空".into()))?;

        let qr_url = build_qr_url(&qr_key)?;
        let png = crate::media::render_qr_png(&qr_url, 256)?;
        let png_base64 = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png)
        );

        state.qr_key = qr_key.clone();
        state.qr_url = qr_url.clone();
        state.qr_status = 1;
        save_session(&self.paths, state)?;

        Ok(QrCodeInfo {
            url: qr_url,
            png,
            png_base64,
            qr_key,
        })
    }

    /// 查询扫码状态，登录成功时写入 token 并保存会话。
    pub fn check_qrcode(&self, state: &mut Session) -> Result<QrCheck> {
        let qr_key = state.qr_key.trim().to_string();
        if qr_key.is_empty() {
            return Err(Error::Api("当前没有待扫码二维码".into()));
        }

        let (mut query, _) = default_query(state, unix_now(), true);
        query.insert("plat".into(), "4".into());
        query.insert("appid".into(), CONCEPT_APPID.into());
        query.insert("srcappid".into(), CONCEPT_SRC_APPID.into());
        query.insert("qrcode".into(), qr_key);
        let signature = concept_signature_web(&query);
        query.insert("signature".into(), signature);

        let url = format!("{CONCEPT_LOGIN_BASE_URL}/v2/get_userinfo_qrcode");
        let data: Value = concept_headers(self.http.get(&url))
            .query(&query)
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;
        debug_dump("check_qrcode", &data);

        // 兼容 data 与 data.data 两种层级
        let mut resp_data = data.get("data").cloned().unwrap_or_else(|| json!({}));
        if resp_data.get("status").is_none() {
            if let Some(inner) = resp_data.get("data").cloned() {
                if inner.get("status").is_some() {
                    resp_data = inner;
                }
            }
        }

        // status 字段缺失时不要当成"已过期"，否则会误清二维码，导致刚扫码也永远登不上
        if resp_data.get("status").is_none() {
            return Err(Error::Api(format!(
                "二维码状态响应异常（未包含 status 字段，已保留二维码，请重试）: {data}"
            )));
        }

        let raw_status = parse_status(resp_data.get("status"));
        let nickname = value_string(resp_data.get("nickname")).trim().to_string();
        let avatar = parse_avatar(Some(&resp_data));
        let token = value_string(resp_data.get("token")).trim().to_string();
        let userid = value_string(resp_data.get("userid")).trim().to_string();

        // 有时接口用非 4 的状态码表示成功；只要 token + userid 齐全就视为登录成功
        let success = !token.is_empty() && !userid.is_empty();
        let status = if success { 4 } else { raw_status };
        state.qr_status = status;

        let mut result = QrCheck {
            status,
            nickname: nickname.clone(),
            token: None,
            userid: None,
        };

        if success {
            state.token = token.clone();
            state.userid = userid.clone();
            if !nickname.is_empty() {
                state.nickname = nickname;
            }
            if !avatar.is_empty() {
                state.avatar = avatar;
            }
            state.login_time = now_iso8601_utc();
            state.session_source = "concept_qr".into();
            state.qr_key.clear();
            state.qr_url.clear();
            result.token = Some(token);
            result.userid = Some(userid);
        } else if raw_status == 4 {
            // 状态说成功但没给 token：保留二维码并明确报错，避免"提示成功却仍未登录"
            return Err(Error::Api(format!(
                "扫码状态为成功但响应缺少 token/userid，已保留二维码以便重试。原始响应: {data}"
            )));
        } else if raw_status == 0 {
            state.qr_key.clear();
            state.qr_url.clear();
        }

        save_session(&self.paths, state)?;
        Ok(result)
    }

    // ============ 获取下载链接 ============

    /// 获取播放 / 下载链接。
    ///
    /// `quality` 取 `high` / `flac` / `320` / `128`。
    pub fn fetch_song_url(
        &self,
        state: &mut Session,
        song_hash: &str,
        album_id: &str,
        album_audio_id: &str,
        quality: &str,
    ) -> Result<SongUrl> {
        if !has_usable_session(state) {
            return Err(Error::NotLoggedIn);
        }

        state.device = self.ensure_device(state)?;
        let (mut query, _) = default_query(state, unix_now(), false);

        let song_hash = song_hash.trim().to_lowercase();
        query.insert(
            "album_id".into(),
            if album_id.is_empty() {
                "0".into()
            } else {
                album_id.into()
            },
        );
        query.insert("area_code".into(), "1".into());
        query.insert("hash".into(), song_hash.clone());
        query.insert("ssa_flag".into(), "is_fromtrack".into());
        query.insert("version".into(), "11436".into());
        query.insert("page_id".into(), CONCEPT_PAGE_ID.into());
        query.insert("quality".into(), quality_code(quality).into());
        query.insert(
            "album_audio_id".into(),
            if album_audio_id.is_empty() {
                "0".into()
            } else {
                album_audio_id.into()
            },
        );
        query.insert("behavior".into(), "play".into());
        query.insert("pid".into(), "411".into());
        query.insert("cmd".into(), "26".into());
        query.insert("pidversion".into(), "3001".into());
        query.insert("IsFreePart".into(), "0".into());
        query.insert("ppage_id".into(), CONCEPT_PPAGE_ID.into());
        query.insert("cdnBackup".into(), "1".into());
        query.insert("kcard".into(), "0".into());
        query.insert("module".into(), "".into());

        let key = concept_sign_key(
            &song_hash,
            query.get("mid").map(String::as_str).unwrap_or(""),
            query.get("userid").map(String::as_str).unwrap_or(""),
            query.get("appid").map(String::as_str).unwrap_or(""),
        );
        query.insert("key".into(), key);
        let signature = concept_signature_android(&query, "");
        query.insert("signature".into(), signature);

        let url = format!("{CONCEPT_GATEWAY_BASE_URL}/v5/url");
        let cookie = build_concept_cookie(state);
        let data: Value = concept_headers(self.http.get(&url))
            .header("x-router", CONCEPT_ROUTE_TRACK)
            .header("Cookie", cookie)
            .query(&query)
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;
        debug_dump("fetch_song_url", &data);

        if data.get("errcode").and_then(Value::as_i64) == Some(20028) {
            return Err(Error::Api("设备验证失败(需要重新注册设备)".into()));
        }
        if data.get("status").and_then(Value::as_i64) != Some(1) {
            return Err(Error::Api(format!(
                "获取下载链接失败: status={} err={}",
                value_string(data.get("status")),
                value_string(data.get("error"))
            )));
        }

        let url0 = data
            .get("url")
            .and_then(Value::as_array)
            .and_then(|urls| urls.first())
            .map(|v| value_string(Some(v)).trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::Api("无可用下载链接".into()))?;

        Ok(SongUrl {
            url: url0,
            ext: value_string(data.get("extName")).trim().to_string(),
            duration: data.get("timeLength").and_then(Value::as_i64).unwrap_or(0),
            hash: song_hash,
            quality: quality.to_string(),
        })
    }

    // ============ 下载文件 ============

    /// 下载文件到 `output_path`（默认 [`Paths::downloads_dir`]）。
    ///
    /// `filename` 为空时根据 URL 后缀生成 `download_<时间戳>.<ext>`。
    pub fn download_file(
        &self,
        url: &str,
        output_path: Option<&Path>,
        filename: Option<&str>,
    ) -> Result<PathBuf> {
        if url.is_empty() {
            return Err(Error::Api("下载链接为空".into()));
        }

        let filename = match filename {
            Some(f) if !f.is_empty() => f.to_string(),
            _ => {
                let clean = url.split('?').next().unwrap_or("").to_lowercase();
                let ext = if clean.ends_with(".flac") {
                    ".flac"
                } else if clean.ends_with(".mp3") {
                    ".mp3"
                } else if clean.ends_with(".m4a") {
                    ".m4a"
                } else {
                    ".mp3"
                };
                format!("download_{}{}", unix_now(), ext)
            }
        };

        let dir = output_path
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.downloads_dir());
        std::fs::create_dir_all(&dir)?;
        let filepath = dir.join(&filename);

        let mut resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(600))
            .send()?;
        if !resp.status().is_success() {
            return Err(Error::Api(format!("下载失败: HTTP {}", resp.status())));
        }
        let mut file = std::fs::File::create(&filepath)?;
        std::io::copy(&mut resp, &mut file)?;
        Ok(filepath)
    }
}

// ============ 辅助函数 ============

/// 请求头中的酷狗概念版标识。
fn concept_headers(rb: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
    rb.header("User-Agent", CONCEPT_UA)
        .header("kg-rc", "1")
        .header("kg-thash", CONCEPT_KGT_HASH)
        .header("kg-rec", "1")
        .header("kg-rf", CONCEPT_KGRF)
}

/// 解析可能是数字或数字字符串的 `status` 字段。
fn parse_status(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// 从登录 / 用户信息响应里解析头像 URL。
///
/// 酷狗不同接口的头像字段名不统一（`headurl` / `pic` / `avatar` / `userimg` 等），
/// 这里按优先级依次尝试，取不到返回 `None`。
fn parse_avatar(v: Option<&Value>) -> String {
    const FIELDS: &[&str] = &[
        "headurl", "head_url", "pic", "avatar", "userimg", "user_img",
    ];
    let Some(v) = v else {
        return String::new();
    };
    for key in FIELDS {
        let s = value_string(v.get(*key)).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

/// 设置环境变量 `KUGOU_DEBUG=1` 时，把接口原始响应打印到 stderr，便于排查问题。
fn debug_dump(label: &str, data: &Value) {
    if std::env::var_os("KUGOU_DEBUG").is_some() {
        eprintln!("[KUGOU_DEBUG] {label}: {data}");
    }
}

/// 音质名称到接口参数的映射。
pub fn quality_code(quality: &str) -> &'static str {
    match quality {
        "high" => "high",
        "lossless" => "flac",
        "high_320" => "320",
        "standard" => "128",
        _ => "128",
    }
}

/// 拼接扫码登录 URL（对 qrcode 参数做百分号编码）。
fn build_qr_url(qr_key: &str) -> Result<String> {
    let mut url = url::Url::parse("https://h5.kugou.com/apps/loginQRCode/html/index.html")
        .map_err(|e| Error::Other(e.to_string()))?;
    url.query_pairs_mut().append_pair("qrcode", qr_key);
    Ok(url.to_string())
}

/// 从网关响应里取出第一条记录（兼容 `[[{...}]]` 与 `[{...}]`）。
fn extract_first_item(data: &Value) -> Option<Value> {
    let first = data.get("data")?.as_array()?.first()?;
    if let Some(inner) = first.as_array() {
        inner.first().filter(|v| v.is_object()).cloned()
    } else if first.is_object() {
        Some(first.clone())
    } else {
        None
    }
}

/// 从搜索结果里取出专辑封面 URL。
///
/// 酷狗搜索接口的封面字段可能是 `AlbumImage` 或 `Image`，且带 `{size}` 占位符，
/// 这里统一替换成 480。取不到时返回 `None`。
fn parse_search_cover(item: &Value) -> Option<String> {
    let raw = ["AlbumImage", "Image", "SingerImage"]
        .iter()
        .map(|k| value_string(item.get(k)))
        .find(|s| !s.trim().is_empty())?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let sized = raw.replace("{size}", "480");
    Some(sized)
}

/// 解析网关返回的单条歌曲信息。
fn parse_track(item: &Value, fallback_hash: &str) -> TrackInfo {
    let audio = item.get("audio_info").cloned().unwrap_or(Value::Null);
    let album = item.get("album_info").cloned().unwrap_or(Value::Null);

    let raw_hash = {
        let h = value_string(audio.get("hash"));
        if h.trim().is_empty() {
            value_string(audio.get("hash_128"))
        } else {
            h
        }
    };
    let hash = if raw_hash.trim().is_empty() {
        fallback_hash.to_string()
    } else {
        raw_hash
    };

    let res_hash = {
        let h = value_string(audio.get("hash_high"));
        if h.trim().is_empty() {
            value_string(audio.get("hash_super"))
        } else {
            h
        }
    };

    TrackInfo {
        hash: hash.trim().to_lowercase(),
        name: value_string(item.get("ori_audio_name")).trim().to_string(),
        artist: value_string(item.get("author_name")).trim().to_string(),
        album: value_string(album.get("album_name")).trim().to_string(),
        album_id: value_string(album.get("album_id")).trim().to_string(),
        album_audio_id: value_string(item.get("album_audio_id")).trim().to_string(),
        audio_id: value_string(audio.get("audio_id")),
        file_hash: value_string(audio.get("hash_128")).trim().to_lowercase(),
        hq_hash: value_string(audio.get("hash_320")).trim().to_lowercase(),
        sq_hash: value_string(audio.get("hash_flac")).trim().to_lowercase(),
        res_hash: res_hash.trim().to_lowercase(),
        duration: audio.get("timelength").and_then(Value::as_i64).unwrap_or(0) / 1000,
        ext: value_string(audio.get("extname")).trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_code_mapping() {
        assert_eq!(quality_code("high"), "high");
        assert_eq!(quality_code("lossless"), "flac");
        assert_eq!(quality_code("high_320"), "320");
        assert_eq!(quality_code("standard"), "128");
        assert_eq!(quality_code("unknown"), "128");
    }

    #[test]
    fn parse_avatar_reads_common_fields() {
        // headurl 优先
        let v = json!({"headurl": "http://a/head.jpg", "pic": "http://a/pic.jpg"});
        assert_eq!(parse_avatar(Some(&v)), "http://a/head.jpg");
        // 没有 headurl 时回退到 pic
        let v = json!({"pic": "http://a/pic.jpg"});
        assert_eq!(parse_avatar(Some(&v)), "http://a/pic.jpg");
        // 都没有 → 空串
        assert_eq!(parse_avatar(Some(&json!({"nickname": "x"}))), "");
        assert_eq!(parse_avatar(None), "");
    }

    #[test]
    fn qr_url_encodes_param() {
        let url = build_qr_url("abc123").unwrap();
        assert!(
            url.starts_with("https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=abc123")
        );
    }

    #[test]
    fn extract_item_handles_both_shapes() {
        let nested = json!({"data": [[{"ori_audio_name": "a"}]]});
        assert!(extract_first_item(&nested).is_some());
        let flat = json!({"data": [{"ori_audio_name": "a"}]});
        assert!(extract_first_item(&flat).is_some());
        let empty = json!({"data": []});
        assert!(extract_first_item(&empty).is_none());
    }

    #[test]
    fn parse_search_cover_reads_album_image_and_sizes() {
        let item = json!({"AlbumImage": "http://imge.kugou.com/stdmusic/{size}/a.jpg"});
        assert_eq!(
            parse_search_cover(&item).as_deref(),
            Some("http://imge.kugou.com/stdmusic/480/a.jpg")
        );
        // 没有 AlbumImage 时回退到 Image
        let fallback = json!({"Image": "http://imge.kugou.com/{size}/b.jpg"});
        assert_eq!(
            parse_search_cover(&fallback).as_deref(),
            Some("http://imge.kugou.com/480/b.jpg")
        );
        // 两个都没有 → None
        assert_eq!(parse_search_cover(&json!({"SongName": "x"})), None);
    }

    #[test]
    fn parse_track_reads_fields() {
        let item = json!({
            "ori_audio_name": "晴天",
            "author_name": "周杰伦",
            "album_audio_id": 42,
            "album_info": {"album_name": "叶惠美", "album_id": "123"},
            "audio_info": {
                "hash": "ABC",
                "hash_128": "def",
                "hash_320": "ghi",
                "hash_flac": "jkl",
                "hash_high": "mno",
                "timelength": 269000,
                "extname": "mp3",
                "audio_id": 7
            }
        });
        let info = parse_track(&item, "fallback");
        assert_eq!(info.hash, "abc");
        assert_eq!(info.name, "晴天");
        assert_eq!(info.artist, "周杰伦");
        assert_eq!(info.album, "叶惠美");
        assert_eq!(info.album_id, "123");
        assert_eq!(info.album_audio_id, "42");
        assert_eq!(info.sq_hash, "jkl");
        assert_eq!(info.res_hash, "mno");
        assert_eq!(info.duration, 269);
        assert_eq!(info.ext, "mp3");
    }
}
