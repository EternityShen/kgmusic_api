//! # kgmusic_api — 酷狗概念版音源 API 客户端
//!
//! 用 Rust 实现的酷狗概念版（Kugou Concept）音源，对外暴露一个统一的客户端
//! [`MusicSource`]，提供搜索、扫码登录、获取播放地址 / 音乐数据、歌词、封面、
//! 下载等能力，全部返回内部数据结构（[`Song`] 等）。
//!
//! ## 快速开始
//!
//! ```no_run
//! use kgmusic_api::{MusicSource, Quality};
//!
//! # fn main() -> kgmusic_api::Result<()> {
//! // 创建客户端：传入登录数据的存储路径（&str / String / Path 均可）
//! let source = MusicSource::new("./data")?;
//!
//! // 1. 搜索（不需要登录）
//! let songs = source.search("晴天", 8)?;
//! for (i, song) in songs.iter().enumerate() {
//!     println!("{}. {} - {} | {}", i + 1, song.name, song.artist, song.album);
//! }
//!
//! // 2. 扫码登录（首次使用）
//! if !source.is_logged_in() {
//!     let qr = source.create_qrcode()?;
//!     std::fs::write("qrcode.png", &qr.png)?;
//!     println!("请用酷狗概念版 APP 扫描 qrcode.png");
//!     source.wait_for_login(std::time::Duration::from_secs(180))?;
//! }
//!
//! // 3. 获取播放地址（需要登录，自动按可用音质降级）
//! let first = &songs[0];
//! let (url, quality) = source.song_url(first, Quality::Lossless)?;
//! println!("实际音质 {} -> {url}", quality.label());
//! # Ok(())
//! # }
//! ```
//!
//! ## 模块
//!
//! | 模块 | 说明 |
//! |:--|:--|
//! | [`source`] | 对外客户端 [`MusicSource`] 与主数据结构 [`Song`] / [`Quality`] |
//! | [`client`] | 底层 HTTP 接口（搜索 / 网关 / 登录 / 下载链接） |
//! | [`crypto`] | MD5 签名、AES-CBC、RSA、设备信息、Cookie 构建 |
//! | [`media`] | 歌词 / 封面获取，标签内嵌，二维码 PNG，Gofile 上传 |
//! | [`download`] | 一站式下载流程（多档音质自动降级） |
//! | [`session`] | 会话 / 存储路径读写 |
//! | [`model`] | 接口原始响应的数据结构 |
//! | [`error`] | 统一错误类型 |

pub mod client;
pub mod crypto;
pub mod download;
pub mod error;
pub mod media;
pub mod model;
pub mod session;
pub mod source;
mod util;

pub use source::{
    DownloadOutcome, MusicSource, QrCheck, QrCode, QrStatus, Quality, Search, Song, UserProfile,
};

pub use error::{Error, Result};
pub use util::sanitize_filename;

/// 便捷重导出：底层接口原始数据结构（一般无需直接使用）。
pub mod prelude {
    pub use crate::model::{Device, Session, TrackInfo};
    pub use crate::source::{MusicSource, Quality, Song};
}
