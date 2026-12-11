//! 歌词 / 封面获取，音频标签内嵌，二维码渲染，Gofile 上传。
//!
//! 对应原 Python `__main__.py` 中 `get_lyrics` / `get_album_cover` /
//! `embed_lyrics` / `embed_cover` / `upload_gofile` 等函数。

use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{ItemKey, Tag};
use serde_json::Value;

use crate::client::Api;
use crate::error::{Error, Result};
use crate::model::SongMedia;
use crate::util::value_string;

impl Api {
    /// 获取 LRC 歌词文本，没有则返回 `Ok(None)`。
    pub fn fetch_lyrics(&self, hash_val: &str) -> Result<Option<String>> {
        let now_ms = chrono::Utc::now().timestamp_millis().to_string();
        let data: Value = self
            .http()
            .get("https://krcs.kugou.com/search")
            .query(&[
                ("ver", "1"),
                ("man", "yes"),
                ("client", "mobi"),
                ("hash", hash_val),
                ("duration", "0"),
                ("album_audio_id", "0"),
                ("clienttime", now_ms.as_str()),
            ])
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;

        if data.get("status").and_then(Value::as_i64) != Some(200) {
            return Ok(None);
        }

        let candidates = data
            .get("candidates")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if candidates.is_empty() {
            return Ok(None);
        }

        // 依次尝试每个候选，直到某条成功拿到 LRC 文本
        for candidate in &candidates {
            let id = value_string(candidate.get("id"));
            let accesskey = value_string(candidate.get("accesskey"));
            if id.trim().is_empty() || accesskey.trim().is_empty() {
                continue;
            }

            if let Some(text) = self.download_lyrics(&id, &accesskey, hash_val)? {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    /// 用单个候选的 `id` + `accesskey` 下载 LRC 文本；失败返回 `Ok(None)`。
    fn download_lyrics(&self, id: &str, accesskey: &str, hash_val: &str) -> Result<Option<String>> {
        let now_ms = chrono::Utc::now().timestamp_millis().to_string();
        let data2: Value = self
            .http()
            .get("http://lyrics.kugou.com/download")
            .query(&[
                ("ver", "1"),
                ("client", "pc"),
                ("id", id),
                ("accesskey", accesskey),
                ("fmt", "lrc"),
                ("charset", "utf8"),
                ("hash", hash_val),
                ("clienttime", now_ms.as_str()),
            ])
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;

        if data2.get("status").and_then(Value::as_i64) == Some(200) {
            let content = value_string(data2.get("content"));
            if !content.trim().is_empty() {
                let bytes = base64::engine::general_purpose::STANDARD.decode(content.trim())?;
                let text = String::from_utf8(bytes).map_err(|e| Error::Other(e.to_string()))?;
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    /// 获取 LRC 歌词**字符串**（不写文件）；没有歌词时返回空字符串。
    ///
    /// 需要区分「没有歌词」时用 [`Api::fetch_lyrics`]（返回 `Option<String>`）。
    ///
    /// ```no_run
    /// # use kgmusic_api::MusicSource;
    /// # fn main() -> kgmusic_api::Result<()> {
    /// let source = MusicSource::new("./data")?;
    /// let lrc: String = source.lyrics("b3a52a7a958bf0aed0ebfba2e9a818b7")?.unwrap_or_default();
    /// println!("{lrc}");
    /// # Ok(())
    /// # }
    /// ```
    pub fn fetch_lyrics_text(&self, hash_val: &str) -> Result<String> {
        Ok(self.fetch_lyrics(hash_val)?.unwrap_or_default())
    }

    /// 只获取专辑封面图片的**网络 URL**（`{size}` 替换为 480）。
    pub fn fetch_album_cover_url(&self, album_id: &str) -> Result<Option<String>> {
        self.fetch_album_cover_url_with_size(album_id, 480)
    }

    /// 只获取指定尺寸的专辑封面网络 URL（`size` 会替换模板里的 `{size}`）。
    pub fn fetch_album_cover_url_with_size(
        &self,
        album_id: &str,
        size: u32,
    ) -> Result<Option<String>> {
        if album_id.trim().is_empty() {
            return Ok(None);
        }
        let data: Value = self
            .http()
            .get("http://mobilecdnbj.kugou.com/api/v3/album/info")
            .query(&[("albumid", album_id)])
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;

        let img_url = value_string(data.pointer("/data/imgurl"))
            .trim()
            .to_string();
        if img_url.is_empty() {
            return Ok(None);
        }
        Ok(Some(cover_url_with_size(&img_url, size)))
    }

    /// 通过歌曲 hash 获取专辑封面网络 URL（先查详情拿到 album_id）。
    pub fn fetch_song_cover_url(&self, hash: &str) -> Result<Option<String>> {
        let album_id = self
            .track_info(hash)?
            .map(|info| info.album_id)
            .unwrap_or_default();
        self.fetch_album_cover_url(&album_id)
    }

    /// 获取专辑封面图片字节（内部先取 URL 再下载），没有则返回 `Ok(None)`。
    pub fn fetch_album_cover(&self, album_id: &str) -> Result<Option<Vec<u8>>> {
        let Some(url) = self.fetch_album_cover_url(album_id)? else {
            return Ok(None);
        };

        let bytes = self
            .http()
            .get(&url)
            .timeout(Duration::from_secs(30))
            .send()?
            .bytes()?;
        Ok(Some(bytes.to_vec()))
    }

    /// 手动获取某首歌的**封面网络 URL + 歌词**（只请求元数据，不下载音频）。
    ///
    /// 返回的 [`SongMedia`] 中 `cover_url` 可能为 `None`，`lyrics` 可能为 `None`。
    pub fn fetch_song_media(&self, hash: &str) -> Result<SongMedia> {
        let info = self.track_info(hash)?;
        let (song_name, artist, album_id) = match &info {
            Some(info) => (
                info.name.clone(),
                info.artist.clone(),
                info.album_id.clone(),
            ),
            None => (String::new(), String::new(), String::new()),
        };
        let cover_url = self.fetch_album_cover_url(&album_id)?;
        let lyrics = self.fetch_lyrics(hash)?;

        Ok(SongMedia {
            song_name,
            artist,
            album_id,
            cover_url,
            lyrics,
        })
    }

    /// 上传文件到 Gofile，返回下载页面链接（失败时返回空串）。
    pub fn upload_gofile(&self, filepath: &Path, filename: &str) -> Result<String> {
        let servers: Value = self
            .http()
            .get("https://api.gofile.io/servers")
            .timeout(Duration::from_secs(20))
            .send()?
            .json()?;

        let server = value_string(servers.pointer("/data/servers/0/name"))
            .trim()
            .to_string();
        if server.is_empty() {
            return Err(Error::Api("gofile 未返回可用服务器".into()));
        }

        let data = std::fs::read(filepath)?;
        let part = reqwest::blocking::multipart::Part::bytes(data).file_name(filename.to_string());
        let form = reqwest::blocking::multipart::Form::new().part("file", part);

        let url = format!("https://{server}.gofile.io/uploadfile");
        let result: Value = self
            .http()
            .post(&url)
            .multipart(form)
            .timeout(Duration::from_secs(600))
            .send()?
            .json()?;

        if result.get("status").and_then(Value::as_str) == Some("ok") {
            Ok(value_string(result.pointer("/data/downloadPage")))
        } else {
            Ok(String::new())
        }
    }
}

/// 把酷狗图片模板里的 `{size}` 替换成指定尺寸。
fn cover_url_with_size(raw: &str, size: u32) -> String {
    raw.replace("{size}", &size.to_string())
}

/// 把歌词写入音频文件标签（MP3 → USLT，FLAC → LYRICS）。
pub fn embed_lyrics(filepath: &Path, lyrics: &str) -> Result<()> {
    edit_tag(filepath, |tag| {
        tag.insert_text(ItemKey::Lyrics, lyrics.to_string());
        Ok(())
    })
}

/// 把封面写入音频文件标签（会先清空已有封面）。
pub fn embed_cover(filepath: &Path, img_data: &[u8]) -> Result<()> {
    let mime = if img_data.starts_with(&[0x89, b'P', b'N', b'G']) {
        MimeType::Png
    } else {
        MimeType::Jpeg
    };
    let picture = Picture::new_unchecked(
        PictureType::CoverFront,
        Some(mime),
        Some("Cover".to_string()),
        img_data.to_vec(),
    );

    edit_tag(filepath, move |tag| {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        tag.set_picture(0, picture);
        Ok(())
    })
}

/// 打开文件标签，没有主标签时按格式创建，回调修改后写回。
fn edit_tag<F>(path: &Path, edit: F) -> Result<()>
where
    F: FnOnce(&mut Tag) -> Result<()>,
{
    let mut tagged = lofty::read_from_path(path).map_err(|e| Error::Tag(e.to_string()))?;
    if tagged.primary_tag_mut().is_none() {
        let tag_type = tagged.primary_tag_type();
        let _ = tagged.insert_tag(Tag::new(tag_type));
    }
    {
        let tag = tagged
            .primary_tag_mut()
            .ok_or_else(|| Error::Tag("无法创建音频标签".into()))?;
        edit(tag)?;
    }
    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| Error::Tag(e.to_string()))?;
    Ok(())
}

/// 把文本渲染成 PNG 二维码字节。
pub fn render_qr_png(content: &str, min_size: u32) -> Result<Vec<u8>> {
    let code = qrcode::QrCode::new(content.as_bytes()).map_err(|e| Error::QrCode(e.to_string()))?;
    let image = code
        .render::<image::Luma<u8>>()
        .min_dimensions(min_size, min_size)
        .build();

    let mut buf = Vec::new();
    image::DynamicImage::ImageLuma8(image)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_url_size_substitution() {
        assert_eq!(
            cover_url_with_size("http://imge.kugou.com/stdmusic/{size}/a.jpg", 480),
            "http://imge.kugou.com/stdmusic/480/a.jpg"
        );
        // 不含模板占位符时原样返回
        assert_eq!(
            cover_url_with_size("http://imge.kugou.com/a.jpg", 240),
            "http://imge.kugou.com/a.jpg"
        );
    }

    #[test]
    fn qr_png_is_valid_png() {
        let png = render_qr_png("https://example.com/x", 128).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        // 能用 image 解回来
        let img = image::load_from_memory(&png).unwrap();
        assert!(img.width() >= 128 && img.height() >= 128);
    }
}
