//! 内部小工具。

use serde_json::Value;

/// 把 JSON 标量转成字符串（字符串原样、数字 / 布尔转字面量、其它为空）。
pub(crate) fn value_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// 去掉酷狗搜索返回的 `<em>` 高亮标签并 trim。
pub(crate) fn clean_em(s: &str) -> String {
    s.replace("<em>", "")
        .replace("</em>", "")
        .trim()
        .to_string()
}

/// 把不适合作为文件名的字符替换成 `_`。
pub fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '、' => '_',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn value_string_handles_scalars() {
        assert_eq!(value_string(Some(&json!("a"))), "a");
        assert_eq!(value_string(Some(&json!(12))), "12");
        assert_eq!(value_string(Some(&json!(true))), "true");
        assert_eq!(value_string(Some(&json!(null))), "");
        assert_eq!(value_string(None), "");
    }

    #[test]
    fn clean_em_strips_tags() {
        assert_eq!(clean_em("<em>晴天</em>"), "晴天");
        assert_eq!(clean_em("  <em>周杰伦</em> "), "周杰伦");
    }

    #[test]
    fn sanitize_replaces_bad_chars() {
        assert_eq!(sanitize_filename("a/b\\c:d、e"), "a_b_c_d_e");
    }
}
