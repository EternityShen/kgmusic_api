//! 下载示例：`cargo run --example download -- "稻香"`
//!
//! 需要先扫码登录：`cargo run --example login`，或调用 [`MusicSource::create_qrcode`]。

use kgmusic_api::{Error, MusicSource, Quality};

fn main() -> kgmusic_api::Result<()> {
    let keyword = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "稻香".to_string());
    let source = MusicSource::new("./data")?;

    if !source.is_logged_in() {
        eprintln!("尚未登录，请先执行 `cargo run --example login` 并用酷狗概念版 APP 扫码");
        return Ok(());
    }

    let song = source
        .search(&keyword, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Other(format!("未找到 '{keyword}'")))?;

    println!("命中: {} - {}", song.name, song.artist);
    let outcome = source.download(&song, Quality::High320, true, None::<&std::path::Path>)?;

    println!("实际音质: {}", outcome.quality.label());
    println!("文件: {}", outcome.filepath.display());
    Ok(())
}
