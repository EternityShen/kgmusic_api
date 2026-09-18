//! 会话 / 音质 / 搜索缓存的落盘位置与读写。

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::crypto::{build_concept_cookie, normalize_device};
use crate::error::Result;
use crate::model::{SearchResult, Session};

/// 运行时文件所在目录。
///
/// 与原 Python 版本固定放在模块目录不同，库使用者可以自由指定；
/// 默认使用进程当前工作目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub base_dir: PathBuf,
}

impl Paths {
    /// 指定基础目录。
    pub fn new(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
        }
    }

    /// 使用当前工作目录。
    pub fn current() -> Self {
        Self::new(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    /// `kugou_session.json`
    pub fn session_file(&self) -> PathBuf {
        self.base_dir.join("kugou_session.json")
    }

    /// `quality.json`
    pub fn quality_file(&self) -> PathBuf {
        self.base_dir.join("quality.json")
    }

    /// `search_cache.json`
    pub fn cache_file(&self) -> PathBuf {
        self.base_dir.join("search_cache.json")
    }

    /// `qrcode.png`
    pub fn qrcode_png(&self) -> PathBuf {
        self.base_dir.join("qrcode.png")
    }

    /// `downloads/`
    pub fn downloads_dir(&self) -> PathBuf {
        self.base_dir.join("downloads")
    }
}

impl Default for Paths {
    fn default() -> Self {
        Self::current()
    }
}

// ============ 会话 ============

/// 读取会话文件；文件不存在或为空时返回默认会话。
pub fn load_session(paths: &Paths) -> Result<Session> {
    let file = paths.session_file();
    if !file.exists() {
        return Ok(Session::default());
    }
    let text = fs::read_to_string(&file)?;
    if text.trim().is_empty() {
        return Ok(Session::default());
    }
    Ok(serde_json::from_str(&text)?)
}

/// 规范化设备信息并写入会话文件（同时刷新 cookie 字段）。
pub fn save_session(paths: &Paths, state: &mut Session) -> Result<()> {
    state.device = normalize_device(state.device.clone());
    let cookie = build_concept_cookie(state);
    state.cookie = cookie;
    if let Some(parent) = paths.session_file().parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(paths.session_file(), serde_json::to_string_pretty(state)?)?;
    Ok(())
}

/// 是否具备可用的登录态（token + userid）。
pub fn has_usable_session(state: &Session) -> bool {
    !state.token.is_empty() && !state.userid.is_empty()
}

// ============ 音质 ============

/// 默认音质。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// MP3 128kbps（默认）
    #[default]
    Standard,
    /// 高品质：Hi-Res → 无损 FLAC → MP3 自动降级
    High,
}

impl Quality {
    /// 写入 `quality.json` 的值。
    pub fn setting(self) -> &'static str {
        match self {
            Quality::Standard => "128",
            Quality::High => "high",
        }
    }

    /// 从 `quality.json` 的值解析（未知值回落到标准音质）。
    pub fn from_setting(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "high" | "h" => Quality::High,
            _ => Quality::Standard,
        }
    }

    /// CLI 标志解析：`h` / `l`。
    pub fn from_flag(flag: &str) -> Option<Self> {
        match flag.trim().to_lowercase().as_str() {
            "h" | "high" => Some(Quality::High),
            "l" | "low" | "128" => Some(Quality::Standard),
            _ => None,
        }
    }

    /// 用于展示的中文标签。
    pub fn label(self) -> &'static str {
        match self {
            Quality::Standard => "MP3",
            Quality::High => "高品质",
        }
    }
}

/// 读取默认音质，缺省为 [`Quality::Standard`]。
pub fn load_quality(paths: &Paths) -> Quality {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        quality: String,
    }
    if !paths.quality_file().exists() {
        return Quality::Standard;
    }
    fs::read_to_string(paths.quality_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Raw>(&t).ok())
        .map(|r| Quality::from_setting(&r.quality))
        .unwrap_or_default()
}

/// 保存默认音质。
pub fn save_quality(paths: &Paths, quality: Quality) -> Result<()> {
    if let Some(parent) = paths.quality_file().parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::json!({ "quality": quality.setting() });
    fs::write(paths.quality_file(), serde_json::to_string(&body)?)?;
    Ok(())
}

// ============ 搜索缓存 ============

/// `search_cache.json` 的内容。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchCache {
    #[serde(default)]
    pub keyword: String,
    #[serde(default)]
    pub results: Vec<SearchResult>,
}

impl SearchCache {
    /// 读取缓存；不存在时返回空缓存。
    pub fn load(paths: &Paths) -> Result<Self> {
        let file = paths.cache_file();
        if !file.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&file)?;
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_str(&text)?)
    }

    /// 写入缓存。
    pub fn save(&self, paths: &Paths) -> Result<()> {
        if let Some(parent) = paths.cache_file().parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(paths.cache_file(), serde_json::to_string(self)?)?;
        Ok(())
    }

    /// 按序号（从 0 开始）取结果。
    pub fn get(&self, index: usize) -> Option<&SearchResult> {
        self.results.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Device;

    #[test]
    fn session_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let mut s = Session {
            token: "tok".into(),
            userid: "42".into(),
            device: Device {
                guid: "g".into(),
                mid: "m".into(),
                dev: "dev".into(),
                mac: "mac".into(),
                dfid: "dfid".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!has_usable_session(&Session::default()));
        save_session(&paths, &mut s).unwrap();
        assert!(has_usable_session(&s));
        assert!(!s.cookie.is_empty());
        let loaded = load_session(&paths).unwrap();
        assert_eq!(loaded.token, "tok");
        assert_eq!(loaded.userid, "42");
        assert_eq!(loaded.device.dfid, "dfid");
    }

    #[test]
    fn quality_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        assert_eq!(load_quality(&paths), Quality::Standard);
        save_quality(&paths, Quality::High).unwrap();
        assert_eq!(load_quality(&paths), Quality::High);
        assert_eq!(Quality::High.setting(), "high");
        assert_eq!(Quality::from_setting("high"), Quality::High);
        assert_eq!(Quality::from_flag("h"), Some(Quality::High));
        assert_eq!(Quality::from_flag("l"), Some(Quality::Standard));
    }
}
