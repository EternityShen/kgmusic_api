//! 扫码登录示例：`cargo run --example login`
//!
//! 用酷狗概念版 APP（不是普通酷狗）扫描生成的二维码。

use std::time::Duration;

use kgmusic_api::{MusicSource, QrStatus};

fn main() -> kgmusic_api::Result<()> {
    let source = MusicSource::new("./data")?;

    if source.is_logged_in() {
        println!("已登录: {}", source.nickname());
        return Ok(());
    }

    // 生成二维码并保存为图片
    let qr = source.create_qrcode()?;
    std::fs::write("qrcode.png", &qr.png)?;
    println!("二维码已保存为 qrcode.png，请用酷狗概念版 APP 扫码");

    // 阻塞等待扫码，最长 180 秒
    let status = source.wait_for_login(Duration::from_secs(180))?;
    match status {
        QrStatus::Success => println!("登录成功: {}", source.nickname()),
        QrStatus::Expired => println!("二维码已过期，请重新运行"),
        other => println!("未完成登录，当前状态: {}", other.text()),
    }
    Ok(())
}
