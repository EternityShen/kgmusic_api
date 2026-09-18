//! 统一错误类型。

use thiserror::Error;

/// 本库的统一错误类型。
#[derive(Debug, Error)]
pub enum Error {
    #[error("HTTP 请求失败: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("Base64 解码失败: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("图片处理失败: {0}")]
    Image(#[from] image::ImageError),

    #[error("加密错误: {0}")]
    Crypto(String),

    #[error("音频标签处理失败: {0}")]
    Tag(String),

    #[error("二维码生成失败: {0}")]
    QrCode(String),

    #[error("API 错误: {0}")]
    Api(String),

    #[error("酷狗概念版未登录，请先扫码登录")]
    NotLoggedIn,

    #[error("{0}")]
    Other(String),
}

/// 便捷别名。
pub type Result<T> = std::result::Result<T, Error>;
