//! 下载示例：`cargo run --example download -- "稻香"`
//!
//! 需要先扫码登录：`cargo run -- login`，或调用 [`kgmusicbot::Api::create_qrcode`]。

use kgmusic_api::{download_song, Api, DownloadOptions, Paths, Quality};

fn main() -> kgmusic_api::Result<()> {
    let keyword = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "稻香".to_string());
    let api = Api::new(Paths::current())?;

    let mut session = kgmusic_api::load_session(api.paths())?;
    if !kgmusic_api::has_usable_session(&session) {
        eprintln!("尚未登录，请先执行 `cargo run -- login` 并用酷狗概念版 APP 扫码");
        return Ok(());
    }

    let song = api
        .search(&keyword, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| kgmusic_api::Error::Other(format!("未找到 '{keyword}'")))?;

    println!("命中: {} - {}", song.name, song.artist);
    let outcome = download_song(
        &api,
        &mut session,
        &song,
        DownloadOptions::new(Quality::High, true),
    )?;

    println!("实际音质: {}", outcome.tier.label());
    println!("{}", outcome.file_line());
    Ok(())
}
