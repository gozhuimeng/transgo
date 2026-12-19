//! 中性语种代码解析与规范化。
//!
//! 规范代码以 ISO 639-1 为主：`zh` = 简体中文，`zh-TW` = 繁体中文，`ja` = 日语，`ko` = 韩语等。
//! 大小写、下划线、常见别名在入口统一归一化。

/// 规范化单个语种代码。`None` 表示不是已知/合法代码。
pub fn normalize(code: &str) -> Option<String> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase().replace('_', "-");
    let mapped: &str = match lower.as_str() {
        "auto" | "autodetect" | "detect" | "自动" => return Some("auto".to_string()),
        // 中文
        "zh" | "zh-cn" | "zh-hans" | "zh-sg" | "chs" | "zh-chs" | "cn" | "chinese" => "zh",
        "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" | "cht" | "zh-cht" => "zh-TW",
        // 常见别名
        "jp" | "jpn" | "ja-jp" => "ja",
        "kr" | "kor" | "ko-kr" => "ko",
        "eng" | "en-us" | "en-gb" | "en-au" | "en-ca" => "en",
        "fr-fr" | "fra" | "fre" => "fr",
        "de-de" | "deu" | "ger" => "de",
        "es-es" | "spa" => "es",
        "pt-pt" | "pt-br" | "por" => "pt",
        "it-it" | "ita" => "it",
        "ru-ru" | "rus" => "ru",
        "ar-sa" | "ara" => "ar",
        "th-th" | "tha" => "th",
        "vi-vn" | "vie" => "vi",
        "nl-nl" | "nld" | "dut" => "nl",
        "pl-pl" | "pol" => "pl",
        "sv-se" | "swe" => "sv",
        "da-dk" | "dan" => "da",
        "fi-fi" | "fin" => "fi",
        "el-gr" | "ell" | "gre" => "el",
        "cs-cz" | "ces" | "cze" => "cs",
        "ro-ro" | "ron" | "rum" => "ro",
        "iw" | "he-il" => "he",
        "in" => "id",
        "zh-min-nan" => "nan",
        other => other,
    };
    if mapped == "auto" {
        return Some("auto".to_string());
    }
    // 只接受 2~3 个 ASCII 字母，或形如 xx-YY/xx-xxx 的带地区代码。
    if is_valid_code(mapped) {
        Some(canonical_case(mapped))
    } else {
        None
    }
}

/// 判断规范代码是否合法（调用方通常已用 [`normalize`]）。
pub fn is_valid_code(code: &str) -> bool {
    if code == "auto" {
        return true;
    }
    let mut parts = code.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    let primary_ok =
        (2..=3).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_alphabetic());
    if !primary_ok {
        return false;
    }
    parts.all(|part| {
        (2..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn canonical_case(code: &str) -> String {
    let mut parts = code.split('-');
    let primary = parts.next().unwrap_or("").to_ascii_lowercase();
    let mut out = primary;
    for part in parts {
        out.push('-');
        if part.len() == 2 {
            out.push_str(&part.to_ascii_uppercase());
        } else {
            let mut chars = part.chars();
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
                out.extend(chars.map(|c| c.to_ascii_lowercase()));
            }
        }
    }
    out
}

/// 规范化 `from` 输入：`None` / `"auto"` 都表示自动。
pub fn normalize_from(code: Option<&str>) -> Option<String> {
    match code {
        None => None,
        Some(c) if c.trim().is_empty() => None,
        Some(c) => match normalize(c) {
            Some(norm) if norm == "auto" => None,
            other => other,
        },
    }
}

/// 规范化 `to` 输入：`None` / `"auto"` 表示自动档。
pub fn normalize_to(code: Option<&str>) -> Option<String> {
    match code {
        None => None,
        Some(c) if c.trim().is_empty() => None,
        Some(c) => match normalize(c) {
            Some(norm) if norm == "auto" => None,
            other => other,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_aliases() {
        assert_eq!(normalize("zh-CN").as_deref(), Some("zh"));
        assert_eq!(normalize("zh_Hans").as_deref(), Some("zh"));
        assert_eq!(normalize("chs").as_deref(), Some("zh"));
        assert_eq!(normalize("zh-Hant").as_deref(), Some("zh-TW"));
        assert_eq!(normalize("JP").as_deref(), Some("ja"));
        assert_eq!(normalize("kor").as_deref(), Some("ko"));
        assert_eq!(normalize("en-GB").as_deref(), Some("en"));
        assert_eq!(normalize("ru-RU").as_deref(), Some("ru"));
        assert_eq!(normalize("iw").as_deref(), Some("he"));
        assert_eq!(normalize("auto").as_deref(), Some("auto"));
    }

    #[test]
    fn rejects_invalid_codes() {
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("123"), None);
        assert_eq!(normalize("not a code"), None);
        assert_eq!(normalize("toolong"), None);
    }

    #[test]
    fn from_to_auto_maps_to_none() {
        assert_eq!(normalize_from(Some("auto")), None);
        assert_eq!(normalize_from(None), None);
        assert_eq!(normalize_to(Some("zh-CN")), Some("zh".to_string()));
        assert_eq!(normalize_to(Some("auto")), None);
    }
}
