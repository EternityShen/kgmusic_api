//! 酷狗概念版音乐命令行工具（`kugou-music`）。
//!
//! 用法与原 Python 版本保持一致：
//!
//! ```text
//! kugou-music search <关键词>          # 搜索，结果存缓存
//! kugou-music pick <序号> [m] [h]      # 从缓存取第 N 首下载
//! kugou-music fast <关键词> [m] [h]    # 搜索 + 直接下载第 1 首
//! kugou-music quality [h|l]            # 查看 / 设置默认音质
//! kugou-music login [--no-wait]       # 生成二维码并自动等待扫码登录
//! kugou-music check                    # 手动查询一次扫码状态
//! kugou-music status                   # 查看登录 / 音质状态
//! ```
//!
//! 标志：`m` = 歌词内嵌；`h` = 高品质（Hi-Res → 无损 FLAC → MP3 自动降级）。
//!
//! 运行时文件默认放在当前工作目录，可用环境变量 `KUGOU_MUSIC_DIR` 指定；
//! `KUGOU_LOGIN_TIMEOUT` 设置登录等待秒数，`KUGOU_DEBUG=1` 打印接口原始响应。

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use kgmusic_api::download::{download_song, resolve_song, DownloadOptions};
use kgmusic_api::session::{
    has_usable_session, load_quality, load_session, save_quality, Paths, Quality, SearchCache,
};
use kgmusic_api::{render_qr_png, sanitize_filename, Api, Error, QrCodeInfo, Result, SearchResult};

const HELP: &str = "\
酷狗概念版音乐 CLI

用法:
  kugou-music search <关键词>         搜索，结果存缓存
  kugou-music pick <序号> [m] [h]     从缓存取第 N 首下载
  kugou-music fast <关键词> [m] [h]   搜索 + 直接下载第 1 首
  kugou-music play <关键词|序号> [h]  解析音频流并用本地播放器播放
  kugou-music stream <关键词|序号> [h] 只打印可播放的音频流地址
  kugou-music meta <关键词|序号>      手动获取封面URL + 歌词
  kugou-music cover <关键词|序号>     只打印专辑封面URL
  kugou-music lyrics <关键词|序号>    只打印歌词
  kugou-music quality [h|l]           查看 / 设置默认音质
  kugou-music login [--no-wait]       生成二维码并自动等待扫码登录
  kugou-music check                   手动查询一次扫码状态
  kugou-music status                  查看登录 / 音质状态

标志:
  m   歌词内嵌到音频文件
  h   高品质（Hi-Res → 无损 FLAC → MP3 自动降级）

login 选项:
  --no-wait   只生成二维码、不自动等待（之后用 check 查询）

play / stream 选项:
  --url       只打印地址，不调用本地播放器

meta / lyrics 选项:
  --save      同时把歌词存为 .lrc、封面存为图片到 downloads/
  --raw       只输出歌词字符串本身（便于重定向/管道，不写文件）

环境变量:
  KUGOU_MUSIC_DIR      运行时文件目录（默认当前目录）
  KUGOU_LOGIN_TIMEOUT  login 等待扫码秒数（默认 180）
  KUGOU_PLAYER         指定播放器（mpv / ffplay / mplayer / cvlc / afplay）
  KUGOU_DEBUG=1        打印接口原始响应，便于排查登录问题

音质:
  l    MP3 128kbps（默认）
  h    高品质";

/// `meta` 命令要输出哪些内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MetaPart {
    /// 封面 URL + 歌词
    Both,
    /// 仅封面 URL
    Cover,
    /// 仅歌词
    Lyrics,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("❌ {e}");
            ExitCode::FAILURE
        }
    }
}

fn build_api() -> Result<Api> {
    let paths = match env::var("KUGOU_MUSIC_DIR") {
        Ok(dir) if !dir.trim().is_empty() => Paths::new(dir),
        _ => Paths::current(),
    };
    Api::new(paths)
}

fn run(args: &[String]) -> Result<()> {
    let api = build_api()?;
    match args[0].as_str() {
        "search" => {
            let keyword = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: search <关键词>".into()))?;
            cmd_search(&api, keyword)
        }
        "fast" => {
            let keyword = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: fast <关键词> [m] [h]".into()))?;
            let (quality, embed) = parse_flags(&args[2..]);
            let quality = quality.unwrap_or_else(|| load_quality(api.paths()));
            cmd_fast(&api, keyword, quality, embed)
        }
        "pick" => {
            let index = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: pick <序号> [m] [h]".into()))?;
            let (quality, embed) = parse_flags(&args[2..]);
            let quality = quality.unwrap_or_else(|| load_quality(api.paths()));
            cmd_pick(&api, index, quality, embed)
        }
        "play" | "stream" => {
            let target = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: play <关键词|序号> [h] [--url]".into()))?;
            let (quality, _) = parse_flags(&args[2..]);
            let quality = quality.unwrap_or_else(|| load_quality(api.paths()));
            let url_only = args[0] == "stream" || args.iter().any(|a| a == "--url");
            cmd_play(&api, target, quality, url_only)
        }
        "meta" | "info" => {
            let target = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: meta <关键词|序号> [--save]".into()))?;
            let save = args.iter().any(|a| a == "--save");
            cmd_meta(&api, target, MetaPart::Both, save, false)
        }
        "cover" => {
            let target = args
                .get(1)
                .ok_or_else(|| Error::Other("用法: cover <关键词|序号>".into()))?;
            cmd_meta(&api, target, MetaPart::Cover, false, false)
        }
        "lyrics" | "lrc" => {
            let target = args.get(1).ok_or_else(|| {
                Error::Other("用法: lyrics <关键词|序号> [--save] [--raw]".into())
            })?;
            let save = args.iter().any(|a| a == "--save");
            let raw = args.iter().any(|a| a == "--raw");
            cmd_meta(&api, target, MetaPart::Lyrics, save, raw)
        }
        "quality" => match args.get(1) {
            Some(level) => cmd_quality(&api, level),
            None => {
                let q = load_quality(api.paths());
                let label = if q == Quality::High {
                    "Hi-Res 无损"
                } else {
                    "MP3 128kbps"
                };
                println!("当前默认音质: {label}");
                println!("用法: quality <h|l>  h=Hi-Res  l=MP3");
                Ok(())
            }
        },
        "login" => {
            let wait = !args.iter().any(|a| a == "--no-wait");
            cmd_login(&api, wait)
        }
        "check" => cmd_check(&api),
        "status" => cmd_status(&api),
        other => {
            println!("未知命令: {other}\n\n{HELP}");
            Ok(())
        }
    }
}

/// 解析 `m` / `h` 标志，返回 `(音质覆盖, 是否内嵌歌词)`。
fn parse_flags(args: &[String]) -> (Option<Quality>, bool) {
    let mut embed = false;
    let mut quality = None;
    for arg in args {
        match arg.to_lowercase().as_str() {
            "m" | "/m" => embed = true,
            "h" | "/h" => quality = Some(Quality::High),
            _ => {}
        }
    }
    (quality, embed)
}

fn cmd_search(api: &Api, keyword: &str) -> Result<()> {
    let results = api.search(keyword, 8)?;
    if results.is_empty() {
        println!("未找到 '{keyword}' 的搜索结果");
        return Ok(());
    }
    SearchCache {
        keyword: keyword.to_string(),
        results: results.clone(),
    }
    .save(api.paths())?;

    println!("搜索 '{keyword}' 共 {} 条结果:\n", results.len());
    for (i, s) in results.iter().enumerate() {
        let tags = if !s.sq_hash.is_empty() {
            " [无损]"
        } else {
            ""
        };
        println!("{}. {} - {} | {}{}", i + 1, s.name, s.artist, s.album, tags);
    }
    Ok(())
}

fn cmd_login(api: &Api, wait: bool) -> Result<()> {
    let mut state = load_session(api.paths())?;
    println!("配置目录: {}", api.paths().base_dir.display());

    // 已经登录时不必重复扫码
    if has_usable_session(&state) {
        let who = if state.nickname.is_empty() {
            String::new()
        } else {
            format!("（{}）", state.nickname)
        };
        println!(
            "✅ 已登录{who}，无需重复扫码。如需切换账号，请删除 {}",
            api.paths().session_file().display()
        );
        return Ok(());
    }

    // 复用尚未过期的二维码，避免"刚扫完又生成新码"导致登录失效
    let mut reused = None;
    if !state.qr_key.is_empty() {
        match api.check_qrcode(&mut state) {
            Ok(result) if result.status == 4 => {
                println!("✅ 登录成功!");
                return Ok(());
            }
            Ok(result) if result.status == 1 || result.status == 2 => {
                let url = if state.qr_url.is_empty() {
                    format!(
                        "https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode={}",
                        state.qr_key
                    )
                } else {
                    state.qr_url.clone()
                };
                let png = render_qr_png(&url, 256)?;
                println!("复用已存在的二维码（状态: {}）", result.status_text());
                reused = Some(QrCodeInfo {
                    url,
                    png,
                    png_base64: String::new(),
                    qr_key: state.qr_key.clone(),
                });
            }
            // 过期或响应异常 → 重新生成
            _ => {}
        }
    }

    let qr = match reused {
        Some(qr) => qr,
        None => {
            println!("正在生成酷狗概念版登录二维码...");
            api.create_qrcode(&mut state)?
        }
    };

    println!("\n二维码 URL: {}", qr.url);
    println!("请用【酷狗概念版 APP】扫码登录");
    let img_path = api.paths().qrcode_png();
    fs::write(&img_path, &qr.png)?;
    println!("二维码图片已保存: {}", img_path.display());

    if !wait {
        println!("\n扫码后运行 `kugou-music check` 查询登录状态。");
        return Ok(());
    }

    let timeout = env::var("KUGOU_LOGIN_TIMEOUT")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(180);
    println!("\n等待扫码（最长 {timeout} 秒，每 2 秒检测一次）...");

    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut last_status = i64::MIN;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        match api.check_qrcode(&mut state) {
            Ok(result) => {
                if result.status != last_status {
                    if result.status == 2 {
                        println!("📱 已扫码，请在手机上确认登录");
                    }
                    last_status = result.status;
                }
                if result.status == 4 {
                    let who = if result.nickname.is_empty() {
                        state.nickname.clone()
                    } else {
                        result.nickname.clone()
                    };
                    if who.is_empty() {
                        println!("✅ 登录成功!");
                    } else {
                        println!("✅ 登录成功! 昵称: {who}");
                    }
                    return Ok(());
                }
                if result.status == 0 {
                    println!("二维码已过期，请重新 login");
                    return Ok(());
                }
            }
            Err(e) => eprintln!("⚠️ 状态查询失败（继续重试）: {e}"),
        }
        if Instant::now() >= deadline {
            println!("⏱️ 等待超时。二维码仍然有效，可稍后运行 `kugou-music check` 查询。");
            return Ok(());
        }
    }
}

fn cmd_check(api: &Api) -> Result<()> {
    let mut state = load_session(api.paths())?;
    if state.qr_key.is_empty() {
        if has_usable_session(&state) {
            println!("✅ 已登录，无需扫码。");
        } else {
            println!("没有待扫码的二维码，请先 login");
            println!("配置目录: {}", api.paths().base_dir.display());
            println!("会话文件: {}", api.paths().session_file().display());
        }
        return Ok(());
    }

    let result = api.check_qrcode(&mut state)?;
    println!("二维码状态: {}", result.status_text());
    if !result.nickname.is_empty() {
        println!("昵称: {}", result.nickname);
    }
    match result.status {
        4 => println!("✅ 登录成功!"),
        2 => println!("请在手机上确认登录，然后再次运行 `kugou-music check`"),
        1 => println!("请用酷狗概念版 APP 扫描二维码"),
        0 => println!("二维码已过期，请重新 login"),
        _ => {}
    }
    Ok(())
}

fn cmd_status(api: &Api) -> Result<()> {
    let state = load_session(api.paths())?;
    let quality = load_quality(api.paths());
    let q_label = if quality == Quality::High {
        "Hi-Res 无损 (gofile)"
    } else {
        "MP3 128kbps (钉钉)"
    };

    println!("=== 酷狗概念版状态 ===");
    println!("配置目录: {}", api.paths().base_dir.display());
    println!("默认音质: {q_label}");
    if has_usable_session(&state) {
        println!("登录状态: ✅ 已登录");
        if !state.nickname.is_empty() {
            println!("昵称: {}", state.nickname);
        }
        println!("用户ID: {}", state.userid);
        let preview: String = state.token.chars().take(20).collect();
        println!("Token: {preview}...");
    } else {
        println!("登录状态: ❌ 未登录");
    }
    if !has_usable_session(&state) && !state.qr_key.is_empty() {
        println!("待扫码二维码: 已生成，运行 `kugou-music check` 查询状态");
    }
    if !state.vip_type.is_empty() {
        println!("VIP类型: {}", state.vip_type);
    }
    Ok(())
}

fn cmd_quality(api: &Api, level: &str) -> Result<()> {
    let quality = Quality::from_flag(level)
        .ok_or_else(|| Error::Other("用法: quality <h|l>  h=Hi-Res无损  l=MP3".into()))?;
    save_quality(api.paths(), quality)?;
    let label = if quality == Quality::High {
        "Hi-Res 无损 (上传gofile发链接)"
    } else {
        "MP3 128kbps (发钉钉)"
    };
    println!("✅ 默认音质已设为: {label}");
    Ok(())
}

fn cmd_fast(api: &Api, keyword: &str, quality: Quality, embed: bool) -> Result<()> {
    let results = api.search(keyword, 8)?;
    if results.is_empty() {
        println!("未找到 '{keyword}' 的搜索结果");
        return Ok(());
    }
    SearchCache {
        keyword: keyword.to_string(),
        results: results.clone(),
    }
    .save(api.paths())?;

    let song = &results[0];
    println!("命中: {} - {}", song.name, song.artist);
    do_download(api, song, quality, embed)
}

fn cmd_pick(api: &Api, index_str: &str, quality: Quality, embed: bool) -> Result<()> {
    let index: usize = index_str
        .trim()
        .parse()
        .map_err(|_| Error::Other(format!("序号必须是数字: {index_str}")))?;
    if index == 0 {
        println!("序号从1开始");
        return Ok(());
    }
    if !api.paths().cache_file().exists() {
        println!("没有搜索缓存，请先 search");
        return Ok(());
    }

    let cache = SearchCache::load(api.paths())?;
    let results = cache.results;
    if index > results.len() {
        println!("序号超出范围，共 {} 条结果", results.len());
        return Ok(());
    }
    do_download(api, &results[index - 1], quality, embed)
}

/// 解析目标：数字且有缓存时按序号取，否则按关键词搜索第一条。
fn resolve_target(api: &Api, target: &str) -> Result<SearchResult> {
    let target = target.trim();
    if let Ok(index) = target.parse::<usize>() {
        if index > 0 && api.paths().cache_file().exists() {
            let cache = SearchCache::load(api.paths())?;
            if let Some(song) = cache.get(index - 1) {
                return Ok(song.clone());
            }
            return Err(Error::Other(format!(
                "序号超出范围，共 {} 条结果",
                cache.results.len()
            )));
        }
    }
    api.search(target, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Other(format!("未找到 '{target}' 的搜索结果")))
}

/// 解析音频流并用本地播放器播放（或只打印地址）。
fn cmd_play(api: &Api, target: &str, quality: Quality, url_only: bool) -> Result<()> {
    let song = resolve_target(api, target)?;
    let mut state = load_session(api.paths())?;
    if !has_usable_session(&state) {
        println!("❌ 未登录酷狗概念版，请先 login");
        println!("配置目录: {}", api.paths().base_dir.display());
        return Ok(());
    }

    let resolved = resolve_song(api, &mut state, &song, quality)?;
    println!(
        "🎵 {} - {}  [{}]",
        resolved.song_name,
        resolved.artist,
        resolved.tier.label()
    );
    println!("音频流: {}", resolved.stream_url());

    if url_only {
        return Ok(());
    }

    match play_external(resolved.stream_url()) {
        Some(player) => println!("▶ 已用 {player} 播放完毕（Ctrl-C 可中断）"),
        None => {
            println!("未找到可用播放器（mpv / ffplay / mplayer / cvlc / afplay）。");
            println!("可直接把上面的地址交给播放器，例如: mpv '<url>'");
        }
    }
    Ok(())
}

/// 在 PATH 中查找可执行文件。
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// 依次尝试常见播放器播放音频流，返回实际使用的播放器名。
fn play_external(url: &str) -> Option<String> {
    const PLAYERS: &[(&str, &[&str])] = &[
        (
            "mpv",
            &["--no-video", "--force-window=no", "--really-quiet"],
        ),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ("mplayer", &["-really-quiet"]),
        ("cvlc", &["--play-and-exit", "--intf", "dummy"]),
        ("afplay", &[]),
    ];

    // 1) KUGOU_PLAYER 指定的播放器优先（可为内置名称或任意命令）
    if let Ok(custom) = env::var("KUGOU_PLAYER") {
        let custom = custom.trim().to_string();
        if !custom.is_empty() {
            let args: &[&str] = PLAYERS
                .iter()
                .find(|(name, _)| *name == custom)
                .map(|(_, args)| *args)
                .unwrap_or(&[]);
            if std::process::Command::new(&custom)
                .args(args)
                .arg(url)
                .status()
                .is_ok()
            {
                return Some(custom);
            }
            return None;
        }
    }

    // 2) 自动探测常见播放器
    for (name, args) in PLAYERS {
        if find_in_path(name).is_some()
            && std::process::Command::new(name)
                .args(*args)
                .arg(url)
                .status()
                .is_ok()
        {
            return Some((*name).to_string());
        }
    }
    None
}

/// 手动获取封面 URL 与歌词（`meta` / `cover` / `lyrics` 命令）。
///
/// `raw` 为真时（`lyrics --raw`）只输出歌词原文，便于重定向或管道。
fn cmd_meta(api: &Api, target: &str, part: MetaPart, save: bool, raw: bool) -> Result<()> {
    let song = resolve_target(api, target)?;
    let media = api.fetch_song_media(&song.hash)?;

    let name = if media.song_name.is_empty() {
        song.name.clone()
    } else {
        media.song_name.clone()
    };
    let artist = if media.artist.is_empty() {
        song.artist.clone()
    } else {
        media.artist.clone()
    };

    if raw && part == MetaPart::Lyrics {
        // 只输出歌词字符串本身（等价于库里的 fetch_lyrics_text）
        if let Some(lrc) = media.lyrics.as_deref().filter(|s| !s.is_empty()) {
            print!("{lrc}");
            if !lrc.ends_with('\n') {
                println!();
            }
        }
    } else {
        if part != MetaPart::Lyrics {
            println!("🎵 {artist} - {name}");
            if !media.album_id.is_empty() {
                println!("专辑ID: {}", media.album_id);
            }
            match &media.cover_url {
                Some(url) => println!("封面URL: {url}"),
                None => println!("封面URL: (无)"),
            }
        }

        if part != MetaPart::Cover {
            match media.lyrics.as_deref() {
                Some(lrc) if !lrc.is_empty() => {
                    println!("歌词: ({} 字节)", lrc.len());
                    println!("{lrc}");
                }
                _ => println!("歌词: (无)"),
            }
        }
    }

    if save {
        let dir = api.paths().downloads_dir();
        std::fs::create_dir_all(&dir)?;
        let safe = sanitize_filename(&format!("{artist} - {name}"));

        if let Some(lrc) = media.lyrics.as_deref().filter(|s| !s.is_empty()) {
            let path = dir.join(format!("{safe}.lrc"));
            fs::write(&path, lrc)?;
            println!("歌词已保存: {}", path.display());
        }

        if !media.album_id.is_empty() {
            match api.fetch_album_cover(&media.album_id) {
                Ok(Some(bytes)) => {
                    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                        "png"
                    } else {
                        "jpg"
                    };
                    let path = dir.join(format!("{safe}.{ext}"));
                    fs::write(&path, &bytes)?;
                    println!("封面已保存: {}", path.display());
                }
                Ok(None) => {}
                Err(e) => println!("封面保存失败: {e}"),
            }
        }
    }
    Ok(())
}

fn do_download(api: &Api, song: &SearchResult, quality: Quality, embed: bool) -> Result<()> {
    let mut state = load_session(api.paths())?;
    if !has_usable_session(&state) {
        println!("❌ 未登录酷狗概念版，请先 login");
        println!("配置目录: {}", api.paths().base_dir.display());
        return Ok(());
    }

    match download_song(api, &mut state, song, DownloadOptions::new(quality, embed)) {
        Ok(outcome) => {
            if outcome.skipped {
                println!("本地已存在，跳过下载");
            }
            println!("实际音质: {}", outcome.tier.label());
            println!("{}", outcome.file_line());
        }
        Err(e) => println!("❌ 下载失败: {e}"),
    }
    Ok(())
}
