# kgmusicbot（Rust 版）

酷狗概念版（Kugou Concept）音乐**库**：搜索、扫码登录、多音质下载、歌词/封面内嵌、
Gofile 大文件分享。使用 Rust 从
[MusicBot-Go](https://github.com/liuran001/MusicBot-Go) 的加密/签名逻辑出发，


- **库名**：`kgmusicbot`
- **命令行**：`kugou-music`
- **协议**：GPL-3.0

## ✨ 功能

- 🔍 **搜索** — 按关键词搜索酷狗音乐
- 📱 **扫码登录** — 酷狗概念版 APP 扫码，Token 持久化到 `kugou_session.json`
- 🎵 **多音质下载** — MP3 128kbps / 高品质（Hi-Res → 无损 FLAC → MP3 自动降级）
- 📝 **歌词** — 自动获取 LRC，支持内嵌到音频标签或另存 `.lrc`
- 🖼️ **封面** — 自动获取专辑封面并内嵌
- ☁️ **Gofile 分享** — 无损格式（flac/ape/wav）自动上传 Gofile 生成下载链接
- 💾 **缓存** — 已下载文件自动跳过；搜索缓存、默认音质设置持久化
- 🔀 **默认音质切换** — 高品质 / MP3 随时切换

## 📦 构建

```bash
cargo build --release
# 产物：target/release/kugou-music 与 libkgmusicbot.rlib
```

依赖（由 Cargo 自动获取）：`reqwest`（阻塞模式 + rustls）、`aes`、`rsa`、`md-5`、
`serde` / `serde_json`、`qrcode` + `image`（二维码 PNG）、`lofty`（音频标签）、
`base64`、`rand`、`uuid`、`chrono`、`thiserror`。

## 📚 作为库使用

### 搜索

```rust
use kgmusicbot::{Api, Paths};

fn main() -> kgmusicbot::Result<()> {
    let api = Api::new(Paths::current())?;          // 运行时文件放当前目录
    let results = api.search("晴天", 8)?;
    for (i, s) in results.iter().enumerate() {
        println!("{}. {} - {} | {}", i + 1, s.name, s.artist, s.album);
    }
    Ok(())
}
```

### 扫码登录

```rust
use kgmusicbot::{Api, Paths};

fn main() -> kgmusicbot::Result<()> {
    let api = Api::new(Paths::current())?;
    let mut session = kgmusicbot::load_session(api.paths())?;

    let qr = api.create_qrcode(&mut session)?;      // 生成二维码
    println!("二维码 URL: {}", qr.url);
    std::fs::write(api.paths().qrcode_png(), &qr.png)?;

    let status = api.check_qrcode(&mut session)?;   // 轮询扫码状态
    println!("状态: {} / {}", status.status, status.status_text());
    if status.status == 4 {
        // 已写入 token，session 已落盘
        println!("登录成功");
    }
    Ok(())
}
```

### 下载

```rust
use kgmusicbot::{Api, DownloadOptions, Paths, Quality};

fn main() -> kgmusicbot::Result<()> {
    let api = Api::new(Paths::current())?;
    let mut session = kgmusicbot::load_session(api.paths())?;
    let song = api.search("稻香", 1)?.remove(0);

    let outcome = kgmusicbot::download_song(
        &api,
        &mut session,
        &song,
        DownloadOptions::new(Quality::High, true),  // 高品质 + 歌词内嵌
    )?;
    println!("{}", outcome.file_line());            // FILE|... 行
    Ok(())
}
```

### 播放 / 音频流

```rust
use kgmusicbot::{resolve_song, Api, Paths, Quality};

fn main() -> kgmusicbot::Result<()> {
    let api = Api::new(Paths::current())?;
    let mut session = kgmusicbot::load_session(api.paths())?;
    let song = api.search("晴天", 1)?.remove(0);

    // 自动按可用音质降级，返回真正可播放的直链
    let resolved = resolve_song(&api, &mut session, &song, Quality::High)?;
    println!("实际音质: {}", resolved.tier.label());     // 无损FLAC / 高品质320 / 标准128 ...
    println!("音频流: {}", resolved.stream_url());
    Ok(())
}
```

`stream_song` 是同一能力的别名；`ResolvedSong` 还包含 `song_name` / `artist` /
`album_id` 等字段。

### 封面 / 歌词（手动获取）

不下载音频，直接拿专辑封面的**网络 URL** 和 LRC 歌词：

```rust
use kgmusicbot::{Api, Paths};

fn main() -> kgmusicbot::Result<()> {
    let api = Api::new(Paths::current())?;
    let results = api.search("晴天", 1)?;
    let hash = &results[0].hash;

    // 一次性拿到「封面 URL + 歌词」
    let media = api.fetch_song_media(hash)?;
    println!("封面: {:?}", media.cover_url);   // Some("http://imge.kugou.com/stdmusic/480/....jpg")
    println!("歌词: {:?}", media.lyrics);      // Some("[ti:晴天]\n...")

    // 也可以分开取
    let cover_url = api.fetch_album_cover_url(&media.album_id)?;              // 只返回网络 URL（480）
    let cover_240 = api.fetch_album_cover_url_with_size(&media.album_id, 240)?; // 指定尺寸
    let cover_img = api.fetch_album_cover(&media.album_id)?;                 // 下载图片字节
    let by_hash = api.fetch_song_cover_url(hash)?;                           // 用 hash 自动查 album_id
    let lrc = api.fetch_lyrics(hash)?;                                       // LRC 文本（Option<String>）
    let lrc_text: String = api.fetch_lyrics_text(hash)?;                     // 直接返回 String（无歌词则空串）
    let _ = (cover_url, cover_240, cover_img, by_hash, lrc, lrc_text);
    Ok(())
}
```

| 方法 | 返回 |
|:--|:--|
| `fetch_song_media(hash)` | `SongMedia { song_name, artist, album_id, cover_url, lyrics }` |
| `fetch_album_cover_url(album_id)` | `Option<String>` 封面网络 URL（480） |
| `fetch_album_cover_url_with_size(album_id, size)` | `Option<String>` 指定尺寸 |
| `fetch_album_cover(album_id)` | `Option<Vec<u8>>` 图片字节 |
| `fetch_song_cover_url(hash)` | `Option<String>` 用 hash 查封面 URL |
| `fetch_lyrics(hash)` | `Option<String>` LRC 歌词 |
| `fetch_lyrics_text(hash)` | `String` LRC 歌词字符串（无歌词时为空串，**不写文件**） |

可运行示例：

```bash
cargo run --example search -- "晴天"
cargo run --example download -- "稻香"
```

## 🚀 命令行

命令行与原版本保持一致：

```bash
kugou-music search "晴天"          # 搜索，结果存缓存
kugou-music pick 1                 # 从缓存取第 1 首下载
kugou-music pick 1 m               # 歌词内嵌
kugou-music pick 1 h               # 高品质（Hi-Res→无损→MP3 自动降级）
kugou-music pick 1 h m             # 高品质 + 歌词内嵌
kugou-music fast "稻香"            # 搜索 + 直接下载第 1 首
kugou-music play "晴天"            # 解析音频流并用本地播放器播放
kugou-music play 1 h               # 从缓存第 1 首、高品质
kugou-music stream "晴天"          # 只打印可播放的音频流地址
kugou-music meta "晴天"            # 手动获取封面URL + 歌词
kugou-music cover "晴天"           # 只打印专辑封面URL
kugou-music lyrics "晴天"          # 只打印歌词
kugou-music lyrics "晴天" --raw    # 只输出歌词字符串本身（可重定向，不写文件）
kugou-music meta 1 --save          # 存 .lrc 与封面图片到 downloads/
kugou-music quality h              # 默认高品质
kugou-music quality l              # 默认 MP3 128kbps
kugou-music quality                # 查看当前默认音质
kugou-music login                  # 生成二维码并自动等待扫码登录（推荐）
kugou-music login --no-wait        # 只生成二维码，之后用 check 查询
kugou-music check                  # 手动查询一次扫码状态
kugou-music status                 # 查看登录 / 音质状态（含配置目录）
```

参数：`m` = 歌词内嵌到音频文件；`h` = 高品质
（Hi-Res → 无损 FLAC → 320kbps → 128kbps 逐档尝试，某档无权限会继续降级，不会直接失败）。

### 扫码登录

```bash
kugou-music login
```

`login` 会生成二维码（同时写入 `qrcode.png`），然后**每 2 秒自动轮询一次**，
最长等待 `KUGOU_LOGIN_TIMEOUT` 秒（默认 180）：

- 扫码前 → 显示“等待扫码”
- 扫码后 → 显示“已扫码，请在手机上确认”
- 成功 → 显示“✅ 登录成功”，token 写入 `kugou_session.json`
- 过期 → 提示重新 `login`

也可以 `kugou-music login --no-wait` 只出码，之后用 `kugou-music check` 手动查询。
`login` 会**复用尚未过期的二维码**，不会因为你再执行一次 `login` 就让刚扫的码失效。

> **提示“未登录”时**：先看 `status` 打印的**配置目录**是否与你 `login` 时一致
> （运行时文件默认放当前工作目录，可用 `KUGOU_MUSIC_DIR` 固定）。
> 再用 `KUGOU_DEBUG=1 kugou-music check` 打印接口原始响应排查。
> 注意：必须用**酷狗概念版 APP**（不是普通酷狗）扫码。

### 播放 / 音频流

下载接口对某些音质会返回 `status=2`（无权限/需购买）。`resolve_song` 会按
Hi-Res → 无损 FLAC → 320kbps → 128kbps **逐档尝试**，返回第一个真正可用的地址，
因此下载与播放都会自动落到当前账号可用的最高音质。

```bash
kugou-music stream "晴天" h        # 只打印音频流地址与实际音质
kugou-music play   "晴天" h        # 交给本地播放器播放
kugou-music play   --url "晴天"    # 只打印地址
```

`play` 会依次探测 `mpv` / `ffplay` / `mplayer` / `cvlc` / `afplay`，也可用
`KUGOU_PLAYER=mpv kugou-music play ...` 指定；找不到播放器时只打印地址供你自行使用。

```text
🎵 晴天 - 周杰伦  [无损FLAC]
音频流: http://fs.youthandroid2.kugou.com/...
```

下载成功后最后一行输出与原版本兼容：

```text
FILE|文件路径|文件名|歌曲名|歌手|歌词状态|音质|gofile链接
```

运行时文件默认写入**当前工作目录**，
可用环境变量 `KUGOU_MUSIC_DIR` 指定其他目录：

```bash
KUGOU_MUSIC_DIR=~/.kugou-music kugou-music status
```

## 🧱 模块

| 模块 | 说明 |
|:--|:--|
| `crypto` | MD5 签名、AES-CBC、RSA、设备信息、Cookie、默认查询参数 |
| `client` | 搜索、歌曲详情网关、设备注册、扫码登录、下载链接、文件下载 |
| `media` | 封面 URL / 图片、歌词获取，标签内嵌，二维码 PNG，Gofile 上传 |
| `download` | 一站式下载 / 音频流解析（多档自动降级、缓存跳过） |
| `session` | `Paths`、会话 / 音质 / 搜索缓存读写 |
| `model` | `Device` / `Session` / `SearchResult` / `TrackInfo` 等 |
| `error` | 统一错误类型 `Error` / `Result` |

## ✅ 测试与正确性

```bash
cargo test
```

- `crypto::tests`、`client::tests`、`session::tests`、`util::tests`：单元与往返测试。
- `tests/parity.rs`：与原 Python 实现的逐项对照 + 标准向量校验：
  - MD5、Web/Android 签名、`sign_key`、`mid`、Cookie、默认查询参数 —— 期望值由原
    Python 代码直接运行得到；
  - RSA 原始加密 —— 期望值由 Python 大整数 `pow(m, e, n)` 独立计算；
  - AES-CBC —— 使用 NIST SP 800-38A 的 AES-128 / AES-256 标准向量。

> 移植过程中发现并修复了一处兼容性问题：原 Python 版本的 RSA 公钥 base64 为单行
> 216 字符，而 Rust 的 `rsa` crate 使用严格的 RFC 7468 解析器，会拒绝超长行；
> 因此公钥按 64 字符折行（内容完全相同）。

## 📁 运行时文件

| 文件 | 说明 |
|:--|:--|
| `kugou_session.json` | 登录会话（含 Token，**请勿提交**） |
| `quality.json` | 默认音质 |
| `search_cache.json` | 搜索缓存 |
| `qrcode.png` | 登录二维码 |
| `downloads/` | 下载的音频与歌词 |

## 🔒 安全提示

- `kugou_session.json` 含登录 Token，`.gitignore` 已默认排除。
- 所有请求均使用酷狗概念版公开 API，请遵守相关使用条款。

## 📄 License

GPL-3.0（与原项目一致）。
