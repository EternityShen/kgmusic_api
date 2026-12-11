//! 音源数据结构：统一的歌曲信息 [`Song`]、二维码相关类型。
//!
//! 这是对外的主数据结构。底层 `client` / `model` 里的 `SearchResult` /
//! `TrackInfo` / `SongUrl` 等是接口原始响应的映射，仅作内部实现使用。
//!
//! 音质档位见 [`Quality`](crate::download::Quality)。

use serde::{Deserialize, Serialize};

/// 统一的歌曲数据结构。
///
/// 一次 [`MusicSource::search`](crate::MusicSource::search) 返回的歌曲已包含
/// 基本的元数据（歌名 / 歌手 / 专辑 / 各音质 hash）。播放地址、封面、歌词
/// 需要额外请求，分别通过 [`MusicSource::song_url`] /
/// [`MusicSource::album_image_url`] / [`MusicSource::lyrics`] 获取；也可以用
/// [`MusicSource::full_song`] 一次性补全。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    /// 歌曲名。
    pub name: String,
    /// 歌手。
    pub artist: String,
    /// 专辑名。
    pub album: String,
    /// 专辑 ID（用于取封面）。
    pub album_id: String,
    /// 专辑音频 ID。
    pub album_audio_id: String,
    /// 音频 ID。
    pub audio_id: String,
    /// 标准音质 hash（必填，搜索结果的主键）。
    pub hash: String,
    /// 320kbps hash。
    pub hq_hash: String,
    /// 无损 hash。
    pub sq_hash: String,
    /// Hi-Res hash。
    pub res_hash: String,
    /// 时长（秒）。
    pub duration: u64,
    /// 音频格式扩展名（如 `mp3` / `flac`），详情接口可能为空。
    pub ext: String,
    /// 播放 / 下载直链（需要登录后通过 [`MusicSource::song_url`] 填充）。
    pub song_url: Option<String>,
    /// 专辑封面图片 URL（通过 [`MusicSource::album_image_url`] 填充）。
    pub album_image_url: Option<String>,
    /// LRC 歌词文本（通过 [`MusicSource::lyrics`] 填充）。
    pub lyrics: Option<String>,
    /// 专辑封面图片的原始字节（可选）。[`MusicSource::search`] 会尝试自动填充，
    /// 单首失败时保持 `None`；也可单独通过 [`MusicSource::song_image_bytes`] 填充。
    pub image_bytes: Option<Vec<u8>>,
}

impl Song {
    /// 是否包含可播放的音频直链。
    pub fn has_url(&self) -> bool {
        self.song_url.as_deref().is_some_and(|u| !u.is_empty())
    }

    /// 播放 / 下载直链，未填充时返回空串。
    pub fn url(&self) -> &str {
        self.song_url.as_deref().unwrap_or("")
    }
}

/// 二维码登录信息。
#[derive(Debug, Clone)]
pub struct QrCode {
    /// 二维码内容 URL（可自行生成二维码图片）。
    pub url: String,
    /// 已渲染好的 PNG 图片字节（256×256）。
    pub png: Vec<u8>,
    /// `data:image/png;base64,...` 形式，方便直接嵌入网页 / GUI。
    pub png_base64: String,
    /// 二维码 key（内部轮询用）。
    pub qr_key: String,
}

/// 扫码状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrStatus {
    /// 二维码已过期，需要重新生成。
    Expired,
    /// 等待用户扫码。
    Waiting,
    /// 已扫码，等待手机端确认。
    Scanned,
    /// 登录成功（token 已写入本地存储）。
    Success,
    /// 其它未知状态，携带原始状态码。
    Unknown(i64),
}

impl QrStatus {
    /// 从接口原始状态码转换。
    pub fn from_code(code: i64) -> Self {
        match code {
            0 => QrStatus::Expired,
            1 => QrStatus::Waiting,
            2 => QrStatus::Scanned,
            4 => QrStatus::Success,
            other => QrStatus::Unknown(other),
        }
    }

    /// 原始状态码。
    pub fn code(self) -> i64 {
        match self {
            QrStatus::Expired => 0,
            QrStatus::Waiting => 1,
            QrStatus::Scanned => 2,
            QrStatus::Success => 4,
            QrStatus::Unknown(c) => c,
        }
    }

    /// 中文描述。
    pub fn text(self) -> &'static str {
        match self {
            QrStatus::Expired => "已过期",
            QrStatus::Waiting => "等待扫码",
            QrStatus::Scanned => "已扫码，待确认",
            QrStatus::Success => "登录成功",
            QrStatus::Unknown(_) => "未知状态",
        }
    }
}

/// 扫码状态查询结果。
#[derive(Debug, Clone)]
pub struct QrCheck {
    /// 扫码状态。
    pub status: QrStatus,
    /// 登录用户的昵称（成功时非空）。
    pub nickname: String,
}

/// 一次搜索的结果，固定只返回前 10 首。
///
/// 由 [`MusicSource::search_top10`](crate::MusicSource::search_top10) 返回。
/// 结果里的每首 [`Song`] 已带上搜索接口直接返回的封面 URL
/// （`album_image_url`）。
#[derive(Debug, Clone, Default)]
pub struct Search {
    /// 搜索关键词。
    pub keyword: String,
    /// 前 10 条结果。
    pub results: Vec<Song>,
}

impl Search {
    /// 命中条数。
    pub fn len(&self) -> usize {
        self.results.len()
    }

    /// 是否没有结果。
    pub fn is_empty(&self) -> bool {
        self.results.is_empty()
    }

    /// 按序号（从 0 开始）取结果。
    pub fn get(&self, index: usize) -> Option<&Song> {
        self.results.get(index)
    }

    /// 遍历结果。
    pub fn iter(&self) -> std::slice::Iter<'_, Song> {
        self.results.iter()
    }
}

/// 当前登录用户的资料。
///
/// 由 [`MusicSource::user_profile`](crate::MusicSource::user_profile) 返回，
/// 数据来自本地保存的登录会话（扫码登录成功时由接口响应填充）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserProfile {
    /// 用户 ID。
    pub userid: String,
    /// 用户名 / 昵称。
    pub nickname: String,
    /// 头像 URL（可能为空，取决于登录接口是否返回）。
    pub avatar_url: Option<String>,
    /// VIP 等级代码（原始值，如 `6`）。
    pub vip_type: String,
    /// 是否具备可用的登录态。
    pub logged_in: bool,
}

// ============ 内部转换 ============

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::client::Api;
pub use crate::download::Quality;
use crate::download::{self, DownloadOptions, QualityTier};
use crate::error::{Error, Result};
use crate::model::{SearchResult, Session};
use crate::session::{self, Paths};

impl From<SearchResult> for Song {
    fn from(s: SearchResult) -> Self {
        Song {
            name: s.name,
            artist: s.artist,
            album: s.album,
            album_id: s.album_id,
            album_audio_id: String::new(),
            audio_id: s.audio_id,
            hash: s.hash,
            hq_hash: s.hq_hash,
            sq_hash: s.sq_hash,
            res_hash: s.res_hash,
            duration: if s.duration < 0 { 0 } else { s.duration as u64 },
            ext: String::new(),
            song_url: None,
            album_image_url: s.cover_url,
            lyrics: None,
            image_bytes: None,
        }
    }
}

fn from_internal_tier(tier: QualityTier) -> Quality {
    match tier {
        QualityTier::HiRes => Quality::HiRes,
        QualityTier::Lossless => Quality::Lossless,
        QualityTier::High320 => Quality::High320,
        QualityTier::Standard => Quality::Standard,
    }
}

/// 酷狗概念版音源客户端。
///
/// 持有一个登录会话（自动从 `storage_path` 读取 / 写入），对外提供搜索、
/// 获取播放地址、歌词、封面、下载等方法，全部返回内部数据结构（[`Song`] 等）。
///
/// 创建时传入登录数据的存储路径（`&str` / `String` / `Path` / `PathBuf` 均可）：
///
/// ```no_run
/// use kgmusic_api::{MusicSource, Quality};
///
/// # fn main() -> kgmusic_api::Result<()> {
/// let source = MusicSource::new("./data")?;
///
/// // 搜索（不需要登录）
/// let songs = source.search("晴天", 8)?;
/// for (i, s) in songs.iter().enumerate() {
///     println!("{}. {} - {} | {}", i + 1, s.name, s.artist, s.album);
/// }
///
/// // 获取播放地址（需要先扫码登录）
/// if source.is_logged_in() {
///     let first = &songs[0];
///     let (url, quality) = source.song_url(first, Quality::Lossless)?;
///     println!("实际音质 {} -> {}", quality.label(), url);
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct MusicSource {
    api: Api,
    paths: Paths,
    session: RefCell<Session>,
}

impl MusicSource {
    /// 创建客户端，`storage_path` 指定登录数据（`kugou_session.json` 等）的存放目录。
    ///
    /// 接受任何能转换成路径的类型（`&str` / `String` / `&Path` / `PathBuf`）。
    /// 目录不存在时会自动创建。已有会话会被加载，实现登录态持久化。
    pub fn new(storage_path: impl AsRef<Path>) -> Result<Self> {
        let paths = Paths::new(storage_path.as_ref());
        std::fs::create_dir_all(&paths.base_dir)?;
        let session = session::load_session(&paths)?;
        let api = Api::new(paths.clone())?;
        Ok(Self {
            api,
            paths,
            session: RefCell::new(session),
        })
    }

    /// 登录数据 / 下载等运行时文件的根目录。
    pub fn storage_path(&self) -> &Path {
        &self.paths.base_dir
    }

    /// 是否已登录（具备可用的 token + userid）。
    pub fn is_logged_in(&self) -> bool {
        session::has_usable_session(&self.session.borrow())
    }

    /// 当前登录昵称（未登录时为空串）。
    pub fn nickname(&self) -> String {
        self.session.borrow().nickname.clone()
    }

    /// 获取当前登录用户的资料：用户 ID、用户名、头像 URL、VIP 等级。
    ///
    /// 数据来自本地保存的登录会话（扫码登录成功时由接口响应填充）。
    /// 头像 URL 取决于登录接口是否返回，可能为 `None`。
    pub fn user_profile(&self) -> UserProfile {
        let s = self.session.borrow();
        UserProfile {
            userid: s.userid.clone(),
            nickname: s.nickname.clone(),
            avatar_url: if s.avatar.is_empty() {
                None
            } else {
                Some(s.avatar.clone())
            },
            vip_type: s.vip_type.clone(),
            logged_in: session::has_usable_session(&s),
        }
    }

    // ============ 搜索 ============

    /// 按关键词搜索歌曲，返回最多 `limit` 条结果。**不需要登录**。
    ///
    /// 返回的每首 [`Song`] 会尝试自动填充 [`Song::image_bytes`]（专辑封面图片字节）；
    /// 单首封面获取失败不会影响整体，该首的 `image_bytes` 保持 `None`。
    pub fn search(&self, keyword: &str, limit: usize) -> Result<Vec<Song>> {
        let results = self.api.search(keyword, limit)?;
        let mut songs = Vec::with_capacity(results.len());
        for s in results {
            let mut song: Song = s.into();
            if !song.album_id.is_empty() {
                if let Ok(Some(bytes)) = self.song_image_bytes(&song.album_id) {
                    song.image_bytes = Some(bytes);
                }
            }
            songs.push(song);
        }
        Ok(songs)
    }

    /// 按关键词搜索歌曲，只返回前 10 首。**不需要登录**。
    ///
    /// 是 [`search`](Self::search) 的便捷版，结果封装在 [`Search`] 里，
    /// 每首已带上搜索接口直接返回的封面 URL。
    pub fn search_top10(&self, keyword: &str) -> Result<Search> {
        const TOP_N: usize = 10;
        let results = self.search(keyword, TOP_N)?;
        Ok(Search {
            keyword: keyword.trim().to_string(),
            results,
        })
    }

    // ============ 播放地址 / 音乐数据 ============

    /// 获取某首歌的播放 / 下载直链。
    ///
    /// `quality` 为期望音质；当账号无权限时按
    /// `HiRes → Lossless → High320 → Standard` 自动降级，返回**实际可用**的音质与地址。
    /// **需要登录**。
    pub fn song_url(&self, song: &Song, quality: Quality) -> Result<(String, Quality)> {
        if !self.is_logged_in() {
            return Err(Error::NotLoggedIn);
        }
        let resolved = download::resolve_song(
            &self.api,
            &mut self.session.borrow_mut(),
            &search_result_from_song(song),
            quality,
        )?;
        Ok((resolved.song_url.url, from_internal_tier(resolved.tier)))
    }

    /// 获取播放地址（便捷版），只返回 URL 字符串。
    pub fn stream_url(&self, song: &Song, quality: Quality) -> Result<String> {
        self.song_url(song, quality).map(|(url, _)| url)
    }

    /// 一次性获取歌曲完整数据：播放地址 + 封面 URL + 歌词，填充进新的 [`Song`]。
    ///
    /// 需要**登录**。比分别调用 [`song_url`](Self::song_url) /
    /// [`album_image_url`](Self::album_image_url) / [`lyrics`](Self::lyrics) 更省事，
    /// 但任一项获取失败都不会整体失败（对应字段保持 `None`）。
    pub fn full_song(&self, song: &Song, quality: Quality) -> Result<Song> {
        if !self.is_logged_in() {
            return Err(Error::NotLoggedIn);
        }
        let mut full = song.clone();
        let resolved = download::resolve_song(
            &self.api,
            &mut self.session.borrow_mut(),
            &search_result_from_song(song),
            quality,
        )?;
        full.song_url = Some(resolved.song_url.url);
        full.ext = resolved.song_url.ext;
        full.album_image_url = self.album_image_url(&song.album_id)?;
        full.lyrics = self.lyrics(&song.hash)?;
        // 封面字节获取失败不影响整体，保持 None。
        full.image_bytes = self.song_image_bytes(&song.album_id).ok().flatten();
        Ok(full)
    }

    // ============ 歌词 / 封面 ============

    /// 获取 LRC 歌词文本，没有则返回 `None`。**不需要登录**。
    pub fn lyrics(&self, hash: &str) -> Result<Option<String>> {
        self.api.fetch_lyrics(hash)
    }

    /// 获取某首歌的 LRC 歌词（用 [`Song::hash`]），没有则返回 `None`。**不需要登录**。
    ///
    /// 是 [`lyrics`](Self::lyrics) 的便捷版。注意 [`search`](Self::search) 返回的
    /// `Song.lyrics` 字段默认是 `None`，需要主动调用本方法（或
    /// [`full_song`](Self::full_song)）才会填充。
    pub fn song_lyrics(&self, song: &Song) -> Result<Option<String>> {
        self.lyrics(&song.hash)
    }

    /// 获取专辑封面的网络 URL（默认 480px），没有则返回 `None`。**不需要登录**。
    pub fn album_image_url(&self, album_id: &str) -> Result<Option<String>> {
        self.api.fetch_album_cover_url(album_id)
    }

    /// 获取指定尺寸的专辑封面网络 URL。**不需要登录**。
    pub fn album_image_url_with_size(&self, album_id: &str, size: u32) -> Result<Option<String>> {
        self.api.fetch_album_cover_url_with_size(album_id, size)
    }

    /// 通过歌曲 hash 获取专辑封面 URL（内部先查 album_id）。**不需要登录**。
    pub fn song_image_url(&self, hash: &str) -> Result<Option<String>> {
        self.api.fetch_song_cover_url(hash)
    }

    /// 获取专辑封面图片的原始字节，没有则返回 `None`。**不需要登录**。
    ///
    /// 内部先取封面 URL 再下载，可填充进 [`Song::image_bytes`]。
    pub fn song_image_bytes(&self, album_id: &str) -> Result<Option<Vec<u8>>> {
        self.api.fetch_album_cover(album_id)
    }

    // ============ 下载 ============

    /// 下载歌曲到 `output_dir`（为 `None` 时使用存储目录下的 `downloads/`）。
    ///
    /// 封面始终尝试内嵌；`embed_lyrics` 为 `true` 时把歌词内嵌到音频标签，
    /// 否则另存同名 `.lrc`。无损格式会自动上传 Gofile 生成分享链接。
    /// **需要登录**。
    pub fn download(
        &self,
        song: &Song,
        quality: Quality,
        embed_lyrics: bool,
        output_dir: Option<impl AsRef<Path>>,
    ) -> Result<DownloadOutcome> {
        if !self.is_logged_in() {
            return Err(Error::NotLoggedIn);
        }
        let options = DownloadOptions::new(quality, embed_lyrics);
        let outcome = download::download_song_with_dir(
            &self.api,
            &mut self.session.borrow_mut(),
            &search_result_from_song(song),
            options,
            output_dir.map(|p| p.as_ref().to_path_buf()),
        )?;
        Ok(DownloadOutcome {
            filepath: outcome.filepath,
            filename: outcome.filename,
            song_name: outcome.song_name,
            artist: outcome.artist,
            lyrics: outcome.lyrics,
            quality: from_internal_tier(outcome.tier),
            gofile_url: outcome.gofile_url,
            skipped: outcome.skipped,
        })
    }

    // ============ 扫码登录 ============

    /// 生成登录二维码（同时把会话写入存储路径）。用酷狗概念版 APP 扫码。
    pub fn create_qrcode(&self) -> Result<QrCode> {
        let mut session = self.session.borrow_mut();
        let qr = self.api.create_qrcode(&mut session)?;
        Ok(QrCode {
            url: qr.url,
            png: qr.png,
            png_base64: qr.png_base64,
            qr_key: qr.qr_key,
        })
    }

    /// 查询一次扫码状态。登录成功时 token 已写入存储路径。需先调用
    /// [`create_qrcode`](Self::create_qrcode)。
    pub fn check_qrcode(&self) -> Result<QrCheck> {
        let mut session = self.session.borrow_mut();
        let check = self.api.check_qrcode(&mut session)?;
        Ok(QrCheck {
            status: QrStatus::from_code(check.status),
            nickname: check.nickname,
        })
    }

    /// 阻塞等待扫码登录，每 2 秒轮询一次，最长 `timeout`。登录成功或过期提前返回。
    pub fn wait_for_login(&self, timeout: Duration) -> Result<QrStatus> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let check = self.check_qrcode()?;
            match check.status {
                QrStatus::Success => return Ok(QrStatus::Success),
                QrStatus::Expired => return Ok(QrStatus::Expired),
                QrStatus::Waiting | QrStatus::Scanned | QrStatus::Unknown(_) => {}
            }
            if std::time::Instant::now() >= deadline {
                return Ok(check.status);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// 退出登录：清空内存与磁盘上的会话。
    pub fn logout(&self) -> Result<()> {
        let mut session = self.session.borrow_mut();
        *session = Session::default();
        session::save_session(&self.paths, &mut session)?;
        Ok(())
    }
}

/// 由 [`Song`] 还原出下载流程需要的搜索结果视图（下载流程以 hash 为主键）。
fn search_result_from_song(song: &Song) -> SearchResult {
    SearchResult {
        name: song.name.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        album_id: song.album_id.clone(),
        hash: song.hash.clone(),
        hq_hash: song.hq_hash.clone(),
        sq_hash: song.sq_hash.clone(),
        res_hash: song.res_hash.clone(),
        duration: song.duration as i64,
        audio_id: song.audio_id.clone(),
        mix_song_id: String::new(),
        cover_url: song.album_image_url.clone(),
    }
}

/// 下载结果。
#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    /// 音频文件完整路径。
    pub filepath: PathBuf,
    /// 文件名。
    pub filename: String,
    /// 歌曲名。
    pub song_name: String,
    /// 歌手。
    pub artist: String,
    /// 歌词状态：空 / `(已内嵌)` / `.lrc` 文件路径。
    pub lyrics: String,
    /// 实际拿到的音质档位。
    pub quality: Quality,
    /// Gofile 分享链接（仅无损格式可能非空）。
    pub gofile_url: String,
    /// 本地已存在同名文件、因此跳过了实际下载。
    pub skipped: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_mapping_roundtrip() {
        // 每个源级音质都能唯一对应回一个内部档位
        for q in [
            Quality::HiRes,
            Quality::Lossless,
            Quality::High320,
            Quality::Standard,
        ] {
            let tier = match q {
                Quality::HiRes => QualityTier::HiRes,
                Quality::Lossless => QualityTier::Lossless,
                Quality::High320 => QualityTier::High320,
                Quality::Standard => QualityTier::Standard,
            };
            assert_eq!(from_internal_tier(tier), q);
        }
    }

    #[test]
    fn quality_as_str_matches_client_code() {
        assert_eq!(crate::client::quality_code(Quality::HiRes.as_str()), "high");
        assert_eq!(
            crate::client::quality_code(Quality::Lossless.as_str()),
            "flac"
        );
        assert_eq!(
            crate::client::quality_code(Quality::High320.as_str()),
            "320"
        );
        assert_eq!(
            crate::client::quality_code(Quality::Standard.as_str()),
            "128"
        );
    }

    #[test]
    fn qr_status_codes() {
        assert_eq!(QrStatus::from_code(4), QrStatus::Success);
        assert_eq!(QrStatus::Success.code(), 4);
        assert_eq!(QrStatus::Unknown(9).code(), 9);
    }

    #[test]
    fn new_creates_storage_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("data");
        let source = MusicSource::new(&path).unwrap();
        assert!(path.exists());
        assert!(!source.is_logged_in());
        assert_eq!(source.storage_path(), path.as_path());
    }

    #[test]
    fn user_profile_reflects_session() {
        let dir = tempfile::tempdir().unwrap();
        let source = MusicSource::new(dir.path()).unwrap();

        // 未登录时：logged_in=false，字段为空
        let p = source.user_profile();
        assert!(!p.logged_in);
        assert!(p.nickname.is_empty());
        assert!(p.avatar_url.is_none());

        // 模拟登录成功后写入会话
        {
            let mut s = source.session.borrow_mut();
            s.token = "tok".into();
            s.userid = "42".into();
            s.nickname = "小明".into();
            s.avatar = "http://a/head.jpg".into();
            s.vip_type = "6".into();
        }
        let p = source.user_profile();
        assert!(p.logged_in);
        assert_eq!(p.userid, "42");
        assert_eq!(p.nickname, "小明");
        assert_eq!(p.avatar_url.as_deref(), Some("http://a/head.jpg"));
        assert_eq!(p.vip_type, "6");
    }
}
