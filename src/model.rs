//! 数据结构定义：设备、会话、搜索结果、歌曲信息等。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 设备信息（guid / mid / dfid 等），与 Python 版本的 `state["device"]` 对应。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub mid: String,
    #[serde(default)]
    pub dev: String,
    #[serde(default)]
    pub mac: String,
    #[serde(default)]
    pub dfid: String,
    /// dfid 来源：`register/dev` 或 `fallback`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// 登录会话，对应 `kugou_session.json`。
///
/// 未知字段会被保留在 [`Session::extra`] 中，避免读写时丢失信息。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub userid: String,
    #[serde(default)]
    pub t1: String,
    #[serde(default)]
    pub vip_token: String,
    #[serde(default)]
    pub vip_type: String,
    #[serde(default)]
    pub device: Device,
    #[serde(default)]
    pub qr_key: String,
    #[serde(default)]
    pub qr_url: String,
    #[serde(default)]
    pub qr_status: i64,
    #[serde(default)]
    pub nickname: String,
    /// 用户头像 URL（登录响应里的 `headurl` / `pic`，可能为空）。
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub login_time: String,
    #[serde(default)]
    pub session_source: String,
    #[serde(default)]
    pub cookie: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// 一条搜索结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub album_id: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub hq_hash: String,
    #[serde(default)]
    pub sq_hash: String,
    #[serde(default)]
    pub res_hash: String,
    #[serde(default)]
    pub duration: i64,
    #[serde(default)]
    pub audio_id: String,
    #[serde(default)]
    pub mix_song_id: String,
    /// 专辑封面图片 URL（搜索接口直接返回，尺寸占位符已替换为 480）。
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// 网关返回的歌曲详情。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub album_id: String,
    #[serde(default)]
    pub album_audio_id: String,
    #[serde(default)]
    pub audio_id: String,
    #[serde(default)]
    pub file_hash: String,
    #[serde(default)]
    pub hq_hash: String,
    #[serde(default)]
    pub sq_hash: String,
    #[serde(default)]
    pub res_hash: String,
    #[serde(default)]
    pub duration: i64,
    #[serde(default)]
    pub ext: String,
}

/// 获取到的下载链接。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongUrl {
    pub url: String,
    pub ext: String,
    pub duration: i64,
    pub hash: String,
    /// 请求时使用的音质代码（`high` / `flac` / `320` / `128`）。
    pub quality: String,
}

/// 二维码登录信息。
#[derive(Debug, Clone, Default)]
pub struct QrCodeInfo {
    /// 二维码内容 URL。
    pub url: String,
    /// PNG 图片原始字节。
    pub png: Vec<u8>,
    /// `data:image/png;base64,...` 形式。
    pub png_base64: String,
    /// 二维码 key。
    pub qr_key: String,
}

/// 扫码状态查询结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QrCheck {
    /// 0=已过期 1=等待扫码 2=已扫码待确认 4=登录成功
    pub status: i64,
    pub nickname: String,
    pub token: Option<String>,
    pub userid: Option<String>,
}

impl QrCheck {
    /// 状态的中文描述。
    pub fn status_text(&self) -> String {
        match self.status {
            0 => "已过期".into(),
            1 => "等待扫码".into(),
            2 => "已扫码，待确认".into(),
            4 => "登录成功".into(),
            other => other.to_string(),
        }
    }
}

/// 手动获取的歌曲封面 / 歌词信息（不含音频文件）。
///
/// 由 [`Api::fetch_song_media`](crate::client::Api::fetch_song_media) 返回。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongMedia {
    /// 歌曲名（来自网关，可能为空）。
    pub song_name: String,
    /// 歌手（来自网关，可能为空）。
    pub artist: String,
    /// 专辑 ID。
    pub album_id: String,
    /// 专辑封面图片的**网络 URL**（尺寸已替换，可能为空）。
    pub cover_url: Option<String>,
    /// LRC 歌词文本（可能为空）。
    pub lyrics: Option<String>,
}
