# kgmusic_api

酷狗概念版（Kugou Concept）**音源 API 客户端**（Rust）。围绕一个统一的客户端
[`MusicSource`] 组织，提供搜索、扫码登录、获取播放地址 / 音乐数据、歌词、封面、
下载等能力，全部返回内部数据结构（[`Song`] 等）。

加密 / 签名逻辑移植自 [MusicBot-Go](https://github.com/liuran001/MusicBot-Go)。

- **库名**：`kgmusic_api`
- **协议**：GPL-3.0

## ✨ 功能

- 🔍 **搜索** — 按关键词搜索酷狗音乐（不需要登录）
- 📱 **扫码登录** — 酷狗概念版 APP 扫码，登录态持久化到你指定的目录
- 🎵 **获取音乐数据** — 播放地址、歌词、专辑封面，按可用音质自动降级
- 📝 **歌词** — 自动获取 LRC，支持内嵌到音频标签或另存 `.lrc`
- 🖼️ **封面** — 获取专辑封面 URL 或图片字节，支持内嵌
- ☁️ **Gofile 分享** — 无损格式（flac/ape/wav）自动上传 Gofile 生成下载链接
- 💾 **缓存** — 已下载文件自动跳过；登录态 / 默认设置持久化

## 📦 构建

```bash
cargo build --release
```

依赖（由 Cargo 自动获取）：`reqwest`（阻塞模式）、`aes`、`rsa`、`md-5`、
`serde` / `serde_json`、`qrcode` + `image`（二维码 PNG）、`lofty`（音频标签）、
`base64`、`rand`、`uuid`、`chrono`、`thiserror`。

## 🚀 快速开始

创建客户端时传入登录数据的存储路径（`&str` / `String` / `Path` / `PathBuf` 均可），
目录不存在会自动创建，已有登录态会被加载：

```rust
use kgmusic_api::{MusicSource, Quality};

fn main() -> kgmusic_api::Result<()> {
    // 存储路径：登录态 kugou_session.json 等文件放在 ./data 下
    let source = MusicSource::new("./data")?;

    // 1. 搜索（不需要登录）
    let songs = source.search("晴天", 8)?;
    for (i, song) in songs.iter().enumerate() {
        println!("{}. {} - {} | {}", i + 1, song.name, song.artist, song.album);
    }

    Ok(())
}
```

搜索结果已带上封面 URL（`song.album_image_url`）。也可以用 `search_top10` 只取前 10 首：

```rust
use kgmusic_api::MusicSource;

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;

    let search = source.search_top10("晴天")?;
    println!("'{}' 共 {} 条:", search.keyword, search.len());
    for (i, song) in search.iter().enumerate() {
        println!("{}. {} - {} | 封面: {:?}", i + 1, song.name, song.artist, song.album_image_url);
    }
    Ok(())
}
```

### 扫码登录

```rust
use std::time::Duration;
use kgmusic_api::{MusicSource, QrStatus};

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;

    if !source.is_logged_in() {
        let qr = source.create_qrcode()?;               // 生成二维码
        std::fs::write("qrcode.png", &qr.png)?;
        println!("请用酷狗概念版 APP 扫描 qrcode.png（{}）", qr.url);

        let status = source.wait_for_login(Duration::from_secs(180))?;
        if status == QrStatus::Success {
            println!("登录成功: {}", source.nickname());
        }
    }
    Ok(())
}
```

也可以自己控制轮询节奏：用 `check_qrcode()` 每次查询一次状态。

### 获取播放地址 / 音乐数据

需要登录。请求高音质时，若账号无权限会按
`Hi-Res → 无损 FLAC → 320kbps → 128kbps` 逐档降级，返回**实际可用**的音质与地址。

```rust
use kgmusic_api::{MusicSource, Quality};

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;
    let song = &source.search("稻香", 1)?[0];

    // 播放地址 + 实际音质
    let (url, quality) = source.song_url(song, Quality::Lossless)?;
    println!("实际音质: {} -> {url}", quality.label());

    // 只拿地址
    let url = source.stream_url(song, Quality::Standard)?;

    // 一次性补全：播放地址 + 封面 URL + 歌词
    let full = source.full_song(song, Quality::High320)?;
    println!("直链: {:?}", full.song_url);
    println!("封面: {:?}", full.album_image_url);
    println!("歌词: {:?}", full.lyrics.as_deref().map(|s| &s[..20]));
    Ok(())
}
```

### 歌词 / 封面（手动获取，不需要登录）

```rust
use kgmusic_api::MusicSource;

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;
    let song = &source.search("晴天", 1)?[0];

    let lyrics = source.lyrics(&song.hash)?;                    // Option<String> LRC
    let cover = source.album_image_url(&song.album_id)?;        // Option<String> 480px
    let cover = source.album_image_url_with_size(&song.album_id, 240)?; // 指定尺寸
    let cover = source.song_image_url(&song.hash)?;             // 用 hash 自动查 album_id
    let _ = (lyrics, cover);
    Ok(())
}
```

### 下载

需要登录。封面始终尝试内嵌；`embed_lyrics` 为 `true` 时把歌词内嵌到音频标签，
否则另存同名 `.lrc`；无损格式自动上传 Gofile。

```rust
use kgmusic_api::{MusicSource, Quality};

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;
    let song = &source.search("稻香", 1)?[0];

    // 第 3 个参数：是否内嵌歌词；第 4 个：下载目录（None 用 ./data/downloads）
    let outcome = source.download(song, Quality::Lossless, true, None::<&std::path::Path>)?;
    println!("实际音质: {}", outcome.quality.label());
    println!("文件: {}", outcome.filepath.display());
    if !outcome.gofile_url.is_empty() {
        println!("Gofile: {}", outcome.gofile_url);
    }
    Ok(())
}
```

## 🧩 数据结构

核心是 [`Song`](src/source.rs)，一次搜索即填充元数据，播放地址 / 封面 / 歌词按需补全：

```rust,ignore
pub struct Song {
    pub name: String,              // 歌曲名
    pub artist: String,            // 歌手
    pub album: String,             // 专辑名
    pub album_id: String,          // 专辑 ID
    pub album_audio_id: String,    // 专辑音频 ID
    pub audio_id: String,          // 音频 ID
    pub hash: String,              // 标准音质 hash
    pub hq_hash: String,           // 320kbps hash
    pub sq_hash: String,           // 无损 hash
    pub res_hash: String,          // Hi-Res hash
    pub duration: u64,             // 时长（秒）
    pub ext: String,               // 音频格式扩展名
    pub song_url: Option<String>,  // 播放/下载直链
    pub album_image_url: Option<String>, // 专辑封面 URL
    pub lyrics: Option<String>,    // LRC 歌词
    pub image_bytes: Option<Vec<u8>>, // 专辑封面图片原始字节（可选）
}
```

音质档位 [`Quality`](src/download.rs)：`Standard`(128) / `High320` / `Lossless` / `HiRes`。

| 方法 | 返回 |
|:--|:--|
| `search(keyword, limit)` | `Vec<Song>` |
| `search_top10(keyword)` | `Search` 只返回前 10 首（结果已带封面 URL） |
| `song_url(song, quality)` | `(String, Quality)` 直链 + 实际音质 |
| `stream_url(song, quality)` | `String` 直链 |
| `full_song(song, quality)` | `Song` 补全直链 / 封面 / 歌词 |
| `lyrics(hash)` | `Option<String>` LRC |
| `album_image_url(album_id)` | `Option<String>` 封面 URL |
| `album_image_url_with_size(album_id, size)` | `Option<String>` 指定尺寸 |
| `song_image_url(hash)` | `Option<String>` 用 hash 查封面 |
| `download(song, quality, embed_lyrics, dir)` | `DownloadOutcome` |
| `create_qrcode()` | `QrCode` |
| `check_qrcode()` | `QrCheck` |
| `wait_for_login(timeout)` | `QrStatus` |
| `user_profile()` | `UserProfile` 用户 ID / 用户名 / 头像 / VIP |
| `is_logged_in()` / `nickname()` / `logout()` | 登录态查询 / 退出 |

### 用户资料

登录后可获取当前用户资料（数据来自本地保存的登录会话，扫码成功时由接口响应填充）：

```rust
use kgmusic_api::MusicSource;

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;

    if source.is_logged_in() {
        let profile = source.user_profile();
        println!("用户名: {}", profile.nickname);
        println!("用户 ID: {}", profile.userid);
        println!("头像: {:?}", profile.avatar_url);
        println!("VIP 等级: {}", profile.vip_type);
    }
    Ok(())
}
```

> 头像 URL 取决于登录接口是否返回（酷狗不同接口字段名不统一，已做多重兼容）。
> 若你的账号登录后 `avatar_url` 为 `None`，可设置 `KUGOU_DEBUG=1` 打印接口原始响应，
> 把实际头像字段名告诉我，我再补进去。

可运行示例：

```bash
cargo run --example search  -- "晴天"
cargo run --example login
cargo run --example download -- "稻香"
```

## 🧱 模块

| 模块 | 说明 |
|:--|:--|
| `source` | 对外客户端 `MusicSource` 与主数据结构 `Song` / `Quality` / 二维码类型 |
| `crypto` | MD5 签名、AES-CBC、RSA、设备信息、Cookie 构建 |
| `client` | 底层 HTTP 接口：搜索、歌曲详情网关、设备注册、扫码登录、下载链接 |
| `media` | 封面 URL / 图片、歌词获取，标签内嵌，二维码 PNG，Gofile 上传 |
| `download` | 一站式下载 / 音频流解析（多档自动降级、缓存跳过） |
| `session` | 存储路径 `Paths`、会话读写 |
| `model` | 接口原始响应的数据结构（`Device` / `Session` / `TrackInfo` 等） |
| `error` | 统一错误类型 `Error` / `Result` |

## 📁 运行时文件

位于你传入的存储路径下：

| 文件 | 说明 |
|:--|:--|
| `kugou_session.json` | 登录会话（含 Token，**请勿提交**） |
| `downloads/` | 默认下载目录 |

## 🔒 安全提示

- `kugou_session.json` 含登录 Token，`.gitignore` 已默认排除。
- 所有请求均使用酷狗概念版公开 API，请遵守相关使用条款。
- 扫码登录必须用**酷狗概念版 APP**（不是普通酷狗）。

## 📄 License

GPL-3.0（与原项目一致）。
