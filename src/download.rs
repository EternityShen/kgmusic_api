//! 一站式下载 / 串流解析流程：搜索 → 解析可用音质 → 下载或播放 → 内嵌封面/歌词 → 分享。
//!
//! 关键点：酷狗服务端对某些音质会返回 `status=2`（无权限/需购买），因此
//! [`resolve_song`] 会按 Hi-Res → 无损 FLAC → 320kbps → 128kbps **依次尝试**，
//! 直到拿到一个真正可用的地址为止。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::Api;
use crate::error::{Error, Result};
use crate::media::{embed_cover, embed_lyrics};
use crate::model::{SearchResult, Session, SongUrl, TrackInfo};
use crate::util::sanitize_filename;

/// 实际拿到的音质档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualityTier {
    /// Hi-Res（`quality=high`，需要更高权限）
    HiRes,
    /// 无损 FLAC（`quality=flac`）
    Lossless,
    /// 高品质 320kbps（`quality=320`）
    High320,
    /// 标准 128kbps（`quality=128`）
    #[default]
    Standard,
}

impl QualityTier {
    /// 展示用名称。
    pub fn label(self) -> &'static str {
        match self {
            QualityTier::HiRes => "Hi-Res",
            QualityTier::Lossless => "无损FLAC",
            QualityTier::High320 => "高品质320",
            QualityTier::Standard => "标准128",
        }
    }

    /// 传给 [`Api::fetch_song_url`] 的音质名（由 `quality_code` 再映射为接口参数）。
    pub fn request_quality(self) -> &'static str {
        match self {
            QualityTier::HiRes => "high",
            QualityTier::Lossless => "lossless",
            QualityTier::High320 => "high_320",
            QualityTier::Standard => "standard",
        }
    }

    /// 是否无损（用于决定是否上传 Gofile）。
    pub fn is_lossless(self) -> bool {
        matches!(self, QualityTier::HiRes | QualityTier::Lossless)
    }
}

/// 解析结果：可播放/下载地址 + 实际音质档位 + 歌曲信息。
#[derive(Debug, Clone)]
pub struct ResolvedSong {
    /// 直链（CDN 音频流地址）。
    pub song_url: SongUrl,
    /// 实际拿到的音质档位。
    pub tier: QualityTier,
    /// 歌曲名。
    pub song_name: String,
    /// 歌手。
    pub artist: String,
    /// 专辑 ID（用于取封面）。
    pub album_id: String,
    /// `album_audio_id`。
    pub album_audio_id: String,
    /// 网关返回的歌曲详情（可能为空）。
    pub info: Option<TrackInfo>,
}

impl ResolvedSong {
    /// 可直接播放 / 下载的音频流地址。
    pub fn stream_url(&self) -> &str {
        &self.song_url.url
    }
}

/// 下载选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadOptions {
    /// 目标音质。
    pub quality: Quality,
    /// 是否把歌词内嵌到音频文件（否则输出独立 `.lrc`）。
    pub embed_lyrics: bool,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            quality: Quality::Standard,
            embed_lyrics: false,
        }
    }
}

impl DownloadOptions {
    /// 新建下载选项。
    pub fn new(quality: Quality, embed_lyrics: bool) -> Self {
        Self {
            quality,
            embed_lyrics,
        }
    }
}

/// 下载结果。
#[derive(Debug, Clone, Default)]
pub struct DownloadOutcome {
    /// 音频文件路径。
    pub filepath: PathBuf,
    /// 文件名。
    pub filename: String,
    /// 歌曲名。
    pub song_name: String,
    /// 歌手。
    pub artist: String,
    /// 歌词状态：空 / `(已内嵌)` / `.lrc` 文件路径。
    pub lyrics: String,
    /// 兼容原输出的音质标签：`MP3` 或 `高品质`。
    pub quality_label: String,
    /// 实际拿到的音质档位。
    pub tier: QualityTier,
    /// Gofile 分享链接（仅无损时可能非空）。
    pub gofile_url: String,
    /// 下载时本地已存在、因此跳过了实际下载。
    pub skipped: bool,
}

impl DownloadOutcome {
    /// 与原输出兼容的 `FILE|...` 行。
    pub fn file_line(&self) -> String {
        format!(
            "FILE|{}|{}|{}|{}|{}|{}|{}",
            self.filepath.display(),
            self.filename,
            self.song_name,
            self.artist,
            self.lyrics,
            self.quality_label,
            self.gofile_url
        )
    }
}

/// 音质档位。
///
/// 请求高于账号权限的音质时，[`resolve_song`] 会按 `HiRes → Lossless → High320 →
/// Standard` 逐档降级，直到拿到真正可用的地址。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Quality {
    /// 标准 128kbps MP3。
    #[default]
    Standard,
    /// 高品质 320kbps。
    High320,
    /// 无损 FLAC。
    Lossless,
    /// Hi-Res（需要更高权限，通常会降级到无损）。
    HiRes,
}

impl Quality {
    /// 传给接口的音质名。
    pub fn as_str(self) -> &'static str {
        match self {
            Quality::HiRes => "high",
            Quality::Lossless => "lossless",
            Quality::High320 => "high_320",
            Quality::Standard => "standard",
        }
    }

    /// 用于展示的中文标签。
    pub fn label(self) -> &'static str {
        match self {
            Quality::HiRes => "Hi-Res",
            Quality::Lossless => "无损FLAC",
            Quality::High320 => "高品质320",
            Quality::Standard => "标准128",
        }
    }

    /// 是否为无损格式（flac/ape/wav，用于决定是否上传 Gofile）。
    pub fn is_lossless(self) -> bool {
        matches!(self, Quality::HiRes | Quality::Lossless)
    }

    /// 期望音质对应的、从高到低排列的候选档位（标准音质总会被追加为兜底）。
    pub fn preferred_tiers(self) -> &'static [QualityTier] {
        match self {
            Quality::HiRes => &[
                QualityTier::HiRes,
                QualityTier::Lossless,
                QualityTier::High320,
            ],
            Quality::Lossless => &[QualityTier::Lossless, QualityTier::High320],
            Quality::High320 => &[QualityTier::High320],
            Quality::Standard => &[],
        }
    }
}

/// 由期望音质生成候选 `(hash, tier)` 列表（高音质无权限时逐档降级）。
///
/// `preferred` 是从高到低排列的、可接受的音质档位；标准音质总会被追加为兜底。
fn candidates_for(
    preferred: &[QualityTier],
    res_hash: &str,
    sq_hash: &str,
    hq_hash: &str,
    hash: &str,
) -> Vec<(String, QualityTier)> {
    let pick = |tier: QualityTier| -> Option<(String, QualityTier)> {
        let h = match tier {
            QualityTier::HiRes => res_hash,
            QualityTier::Lossless => sq_hash,
            QualityTier::High320 => hq_hash,
            QualityTier::Standard => hash,
        };
        if h.is_empty() {
            None
        } else {
            Some((h.to_string(), tier))
        }
    };

    let mut candidates: Vec<(String, QualityTier)> = Vec::new();
    for tier in preferred {
        if let Some(c) = pick(*tier) {
            candidates.push(c);
        }
    }
    // 标准音质始终作为最终兜底
    if !candidates.iter().any(|(_, t)| *t == QualityTier::Standard) {
        candidates.push((hash.to_string(), QualityTier::Standard));
    }
    candidates
}

/// 解析某首歌当前账号真正可用的音频流地址。
///
/// 先取网关详情补齐哈希，再按 [`Quality::preferred_tiers`] 生成的候选音质依次请求
/// `/v5/url`。服务端返回无权限（如 `status=2`）时自动降级，标准音质兜底，
/// 全部失败才返回错误。
pub fn resolve_song(
    api: &Api,
    session: &mut Session,
    song: &SearchResult,
    quality: Quality,
) -> Result<ResolvedSong> {
    let info = api.track_info(&song.hash).ok().flatten();

    let (song_name, artist, album_id, album_audio_id) = match &info {
        Some(i) => (
            i.name.clone(),
            i.artist.clone(),
            i.album_id.clone(),
            i.album_audio_id.clone(),
        ),
        None => (
            song.name.clone(),
            song.artist.clone(),
            song.album_id.clone(),
            String::new(),
        ),
    };

    // 网关没给某个哈希时，回退到搜索结果里的哈希
    let pick = |a: &str, b: &str| -> String {
        if a.is_empty() {
            b.to_string()
        } else {
            a.to_string()
        }
    };
    let (res_hash, sq_hash, hq_hash) = match &info {
        Some(i) => (
            pick(&i.res_hash, &song.res_hash),
            pick(&i.sq_hash, &song.sq_hash),
            pick(&i.hq_hash, &song.hq_hash),
        ),
        None => (
            song.res_hash.clone(),
            song.sq_hash.clone(),
            song.hq_hash.clone(),
        ),
    };

    let candidates = candidates_for(
        quality.preferred_tiers(),
        &res_hash,
        &sq_hash,
        &hq_hash,
        &song.hash,
    );

    let mut failures: Vec<String> = Vec::new();
    for (hash, tier) in candidates {
        match api.fetch_song_url(
            session,
            &hash,
            &album_id,
            &album_audio_id,
            tier.request_quality(),
        ) {
            Ok(song_url) => {
                return Ok(ResolvedSong {
                    song_url,
                    tier,
                    song_name,
                    artist,
                    album_id,
                    album_audio_id,
                    info,
                });
            }
            Err(Error::NotLoggedIn) => return Err(Error::NotLoggedIn),
            Err(e) => failures.push(format!("{}: {e}", tier.label())),
        }
    }

    Err(Error::Api(format!(
        "没有可用的音质（已尝试：{}）",
        failures.join("；")
    )))
}

/// 只解析可播放的音频流地址（不下载文件）。
///
/// 等价于 [`resolve_song`]，单独提供以便语义清晰。
pub fn stream_song(
    api: &Api,
    session: &mut Session,
    song: &SearchResult,
    quality: Quality,
) -> Result<ResolvedSong> {
    resolve_song(api, session, song, quality)
}

/// 下载单首歌曲。
///
/// 音质降级见 [`resolve_song`]；封面始终尝试内嵌，歌词按 `options.embed_lyrics`
/// 决定内嵌还是另存 `.lrc`；无损格式（flac/ape/wav）自动上传 Gofile。
pub fn download_song(
    api: &Api,
    session: &mut Session,
    song: &SearchResult,
    options: DownloadOptions,
) -> Result<DownloadOutcome> {
    download_song_with_dir(api, session, song, options, None)
}

/// [`download_song`] 的变体，允许指定下载目录（为 `None` 时用默认 `downloads/`）。
pub fn download_song_with_dir(
    api: &Api,
    session: &mut Session,
    song: &SearchResult,
    options: DownloadOptions,
    output_dir: Option<PathBuf>,
) -> Result<DownloadOutcome> {
    let resolved = resolve_song(api, session, song, options.quality)?;
    let ResolvedSong {
        song_url,
        tier,
        song_name,
        artist,
        album_id,
        ..
    } = resolved;

    let safe_name = sanitize_filename(&format!("{artist} - {song_name}"));
    let ext = if song_url.ext.is_empty() {
        "mp3".to_string()
    } else {
        song_url.ext.clone()
    };
    let ext = if ext.starts_with('.') {
        ext
    } else {
        format!(".{ext}")
    };
    let filename = format!("{safe_name}{ext}");

    let dir = output_dir.unwrap_or_else(|| api.paths().downloads_dir());
    std::fs::create_dir_all(&dir)?;
    let expected = dir.join(&filename);
    let skipped = expected.exists();
    let filepath = if skipped {
        expected
    } else {
        api.download_file(&song_url.url, Some(&dir), Some(&filename))?
    };

    // 封面始终内嵌
    if !album_id.is_empty() {
        if let Ok(Some(img)) = api.fetch_album_cover(&album_id) {
            let _ = embed_cover(&filepath, &img);
        }
    }

    // 歌词（失败时静默忽略）
    let lyrics = (|| -> Result<String> {
        let lrc_text = match api.fetch_lyrics(&song.hash)? {
            Some(t) if !t.is_empty() => t,
            _ => return Ok(String::new()),
        };
        if options.embed_lyrics {
            let _ = embed_lyrics(&filepath, &lrc_text);
            Ok("(已内嵌)".to_string())
        } else {
            let lrc_path = dir.join(format!("{safe_name}.lrc"));
            if !lrc_path.exists() {
                std::fs::write(&lrc_path, &lrc_text)?;
            }
            Ok(lrc_path.to_string_lossy().to_string())
        }
    })()
    .unwrap_or_default();

    // 无损格式 → Gofile
    let mut gofile_url = String::new();
    if tier.is_lossless() && matches!(ext.as_str(), ".flac" | ".ape" | ".wav") {
        if let Ok(link) = api.upload_gofile(&filepath, &filename) {
            gofile_url = link;
        }
    }

    Ok(DownloadOutcome {
        filepath,
        filename,
        song_name,
        artist,
        lyrics,
        quality_label: options.quality.label().to_string(),
        tier,
        gofile_url,
        skipped,
    })
}

/// 搜索并下载第 `index`（从 0 开始）首结果。
pub fn search_and_download(
    api: &Api,
    session: &mut Session,
    keyword: &str,
    index: usize,
    options: DownloadOptions,
) -> Result<DownloadOutcome> {
    let results = api.search(keyword, 8)?;
    if results.is_empty() {
        return Err(Error::Api(format!("未找到 '{keyword}' 的搜索结果")));
    }
    if index >= results.len() {
        return Err(Error::Api(format!(
            "序号超出范围，共 {} 条结果",
            results.len()
        )));
    }
    download_song(api, session, &results[index], options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_quality_names_are_supported() {
        for tier in [
            QualityTier::HiRes,
            QualityTier::Lossless,
            QualityTier::High320,
            QualityTier::Standard,
        ] {
            // 都能映射到已知的接口参数，而不是落到默认值
            let code = crate::client::quality_code(tier.request_quality());
            assert!(!code.is_empty());
        }
        assert_eq!(
            crate::client::quality_code(QualityTier::Lossless.request_quality()),
            "flac"
        );
        assert_eq!(
            crate::client::quality_code(QualityTier::High320.request_quality()),
            "320"
        );
        assert!(QualityTier::Lossless.is_lossless());
        assert!(!QualityTier::High320.is_lossless());
    }
}
