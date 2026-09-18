//! # kgmusicbot — 酷狗概念版音乐库
//!
//! 用 Rust 重新实现了 [MusicBot-Go](https://github.com/liuran001/MusicBot-Go)
//! 中酷狗概念版（Kugou Concept）的加密 / 签名与接口调用，并提供搜索、扫码登录、
//! 多音质下载、歌词与封面内嵌、Gofile 分享等完整能力。
//!
//! ## 模块
//!
//! | 模块 | 说明 |
//! |:--|:--|
//! | [`crypto`] | MD5 签名、AES-CBC、RSA、设备信息、Cookie 构建 |
//! | [`client`] | 搜索、设备注册、扫码登录、获取下载链接、下载文件 |
//! | [`media`] | 歌词 / 封面获取，标签内嵌，二维码 PNG，Gofile 上传 |
//! | [`download`] | 一站式下载流程（含 Hi-Res → 无损 → MP3 降级） |
//! | [`session`] | 运行时文件目录、会话 / 音质 / 搜索缓存读写 |
//! | [`model`] | 数据结构 |
//! | [`error`] | 统一错误类型 |
//!
//! ## 快速开始
//!
//! ```no_run
//! use kgmusicbot::{Api, DownloadOptions, Paths, Quality};
//! use kgmusicbot::session::{load_session, save_session};
//!
//! # fn main() -> kgmusicbot::Result<()> {
//! let api = Api::new(Paths::current())?;
//!
//! // 1. 搜索
//! let results = api.search("晴天", 8)?;
//! for (i, song) in results.iter().enumerate() {
//!     println!("{}. {} - {}", i + 1, song.name, song.artist);
//! }
//!
//! // 2. 下载第一首（高品质 + 歌词内嵌）
//! let mut session = load_session(api.paths())?;
//! let outcome = kgmusicbot::download_song(
//!     &api,
//!     &mut session,
//!     &results[0],
//!     DownloadOptions::new(Quality::High, true),
//! )?;
//! println!("{}", outcome.file_line());
//! # Ok(())
//! # }
//! ```
//!
//! 扫码登录：
//!
//! ```no_run
//! # use kgmusicbot::{Api, Paths};
//! # fn main() -> kgmusicbot::Result<()> {
//! let api = Api::new(Paths::current())?;
//! let mut session = kgmusicbot::load_session(api.paths())?;
//! let qr = api.create_qrcode(&mut session)?;      // 生成二维码
//! println!("{}", qr.url);
//! let status = api.check_qrcode(&mut session)?;   // 轮询扫码状态
//! if status.status == 4 {
//!     println!("登录成功: {:?}", status.nickname);
//! }
//! # Ok(())
//! # }
//! ```

pub mod client;
pub mod crypto;
pub mod download;
pub mod error;
pub mod media;
pub mod model;
pub mod session;
mod util;

pub use client::{quality_code, Api};
pub use crypto::{concept_md5, concept_sign_key, concept_signature_android, concept_signature_web};
pub use download::{
    download_song, resolve_song, search_and_download, stream_song, DownloadOptions,
    DownloadOutcome, QualityTier, ResolvedSong,
};
pub use error::{Error, Result};
pub use media::{embed_cover, embed_lyrics, render_qr_png};
pub use model::{
    Device, QrCheck, QrCodeInfo, SearchResult, Session, SongMedia, SongUrl, TrackInfo,
};
pub use session::{
    has_usable_session, load_quality, load_session, save_quality, save_session, Paths, Quality,
    SearchCache,
};
pub use util::sanitize_filename;
