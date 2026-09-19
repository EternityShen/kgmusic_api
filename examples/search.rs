//! 搜索示例：`cargo run --example search -- "晴天"`
//!
//! 搜索不需要登录。

use kgmusic_api::{Api, Paths};

fn main() -> kgmusic_api::Result<()> {
    let keyword = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "晴天".to_string());
    let api = Api::new(Paths::current())?;

    let results = api.search(&keyword, 10)?;
    if results.is_empty() {
        println!("未找到 '{keyword}' 的搜索结果");
        return Ok(());
    }
    println!("搜索 '{keyword}' 共 {} 条结果:\n", results.len());
    for (i, s) in results.iter().enumerate() {
        let tag = if s.sq_hash.is_empty() {
            ""
        } else {
            " [无损]"
        };
        println!("{}. {} - {} | {}{}", i + 1, s.name, s.artist, s.album, tag);
        println!("   hash: {}", s.hash);
    }
    Ok(())
}
