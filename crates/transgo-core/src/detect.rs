//! 自动语言判定：中文 / 拉丁 / 其他非拉丁三分支。
//!
//! 规则见 `docs/design/language-detection.md`：
//! - 忽略 Markdown 代码块、行内代码、URL、邮箱、空白、标点、数字、emoji；
//! - 汉字每字 +1（中文分）；拉丁词每词 +2（拉丁分）；
//! - 假名/谚文/泰文等逐字符 +1，西里尔/希腊/阿拉伯等按词每词 +2（第三语言分）；
//! - 中文分 ≥ 拉丁分且 ≥ 第三语言分（并列归中文）→ 中文为主；
//! - 否则拉丁分 ≥ 第三语言分 → 拉丁为主；否则第三语言为主。

use unicode_script::{Script, UnicodeScript};

use crate::lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageCategory {
    Chinese,
    Latin,
    Third,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectionResult {
    pub category: LanguageCategory,
    pub zh_score: u32,
    pub latin_score: u32,
    pub third_score: u32,
}

/// 判定文本所属的主类别（预处理 + 计分）。
pub fn detect(text: &str) -> DetectionResult {
    let cleaned = preprocess(text);
    let scores = score(&cleaned);
    DetectionResult {
        category: decide(scores.zh, scores.latin, scores.third),
        zh_score: scores.zh,
        latin_score: scores.latin,
        third_score: scores.third,
    }
}

/// 自动档目标语言：中文为主 → `en`；拉丁为主 → `zh`；第三语言/无字母 → `default_lang`。
pub fn auto_target(text: &str, default_lang: &str) -> String {
    match detect(text).category {
        LanguageCategory::Chinese => "en".to_string(),
        LanguageCategory::Latin => "zh".to_string(),
        LanguageCategory::Third => match lang::normalize(default_lang).as_deref() {
            Some("zh") => "zh".to_string(),
            Some("en") => "en".to_string(),
            _ => "en".to_string(),
        },
    }
}

/// 引擎未返回检测源语时的本地展示回退：中文→`zh`，拉丁→`en`，第三语言→`None`。
pub fn fallback_source_code(text: &str) -> Option<&'static str> {
    match detect(text).category {
        LanguageCategory::Chinese => Some("zh"),
        LanguageCategory::Latin => Some("en"),
        LanguageCategory::Third => None,
    }
}

/// 预处理：移除不参与计分的片段，替换为空格避免相邻文本粘词。
pub fn preprocess(text: &str) -> String {
    let without_fences = strip_fenced_code_blocks(text);
    let without_inline = strip_inline_code(&without_fences);
    strip_urls_and_emails(&without_inline)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scores {
    zh: u32,
    latin: u32,
    third: u32,
}

fn decide(zh: u32, latin: u32, third: u32) -> LanguageCategory {
    if zh == 0 && latin == 0 && third == 0 {
        return LanguageCategory::Third;
    }
    if zh >= latin && zh >= third {
        LanguageCategory::Chinese
    } else if latin >= third {
        LanguageCategory::Latin
    } else {
        LanguageCategory::Third
    }
}

fn score(text: &str) -> Scores {
    let mut zh = 0u32;
    let mut latin_words = 0u32;
    let mut third = 0u32;
    let mut in_latin = false;
    let mut in_other_word = false;

    for ch in text.chars() {
        let script = ch.script();
        if script == Script::Inherited {
            // 组合变音符号等：不单独计分，也不打断当前单词
            continue;
        }
        if !ch.is_alphabetic() {
            in_latin = false;
            in_other_word = false;
            continue;
        }
        match script {
            Script::Han => {
                zh += 1;
                in_latin = false;
                in_other_word = false;
            }
            Script::Hiragana | Script::Katakana | Script::Hangul => {
                third += 1;
                in_latin = false;
                in_other_word = false;
            }
            Script::Thai | Script::Lao | Script::Khmer | Script::Myanmar | Script::Tibetan => {
                // 不以空格分词的非拉丁文字：逐字符 +1
                third += 1;
                in_latin = false;
                in_other_word = false;
            }
            Script::Latin => {
                if !in_latin {
                    latin_words += 1;
                    in_latin = true;
                }
                in_other_word = false;
            }
            _ => {
                // 其他字母文字（西里尔、希腊、阿拉伯、希伯来、天城文等）：按词 +2
                if !in_other_word {
                    third += 2;
                    in_other_word = true;
                }
                in_latin = false;
            }
        }
    }

    Scores {
        zh,
        latin: latin_words * 2,
        third,
    }
}

/// 移除 Markdown 围栏代码块（``` 或 ~~~；未闭合延伸至文末）。
fn strip_fenced_code_blocks(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut fence: Option<(char, usize)> = None;

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence_info = leading_fence(trimmed);
        match fence {
            None => {
                if let Some(info) = fence_info {
                    fence = Some(info);
                } else {
                    output.push_str(line);
                }
            }
            Some((ch, len)) => {
                if let Some((close_ch, close_len)) = fence_info {
                    if close_ch == ch && close_len >= len && trimmed[close_len..].trim().is_empty()
                    {
                        fence = None;
                    }
                }
            }
        }
    }
    output
}

fn leading_fence(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|c| *c == first).count();
    if count >= 3 {
        Some((first, count))
    } else {
        None
    }
}

/// 移除行内代码（成对反引号，支持多反引号）；未闭合反引号按普通标点保留。
fn strip_inline_code(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '`' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut run = 0;
        while i + run < chars.len() && chars[i + run] == '`' {
            run += 1;
        }
        // 寻找完全相同长度的闭合反引号串
        let mut j = i + run;
        let mut found = None;
        while j < chars.len() {
            if chars[j] == '`' {
                let mut close_run = 0;
                while j + close_run < chars.len() && chars[j + close_run] == '`' {
                    close_run += 1;
                }
                if close_run == run {
                    found = Some(j);
                    break;
                }
                j += close_run;
            } else {
                j += 1;
            }
        }
        if let Some(close_start) = found {
            out.push(' ');
            i = close_start + run;
        } else {
            for _ in 0..run {
                out.push('`');
            }
            i += run;
        }
    }
    out
}

/// 移除 URL 与邮箱（简单、确定性的常见形式）。
fn strip_urls_and_emails(text: &str) -> String {
    let without_urls = strip_urls(text);
    strip_emails(&without_urls)
}

fn strip_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if (i == 0 || !prev_char_is_word(text, i))
            && (starts_with_ignore_case(rest, "http://")
                || starts_with_ignore_case(rest, "https://")
                || starts_with_ignore_case(rest, "ftp://"))
        {
            let mut end = i;
            for (offset, ch) in rest.char_indices() {
                if ch.is_whitespace()
                    || matches!(
                        ch,
                        '"' | '\'' | '<' | '>' | '，' | '。' | '；' | '、' | '）' | '】' | '」'
                    )
                {
                    break;
                }
                end = i + offset + ch.len_utf8();
            }
            out.push(' ');
            i = end;
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn prev_char_is_word(text: &str, idx: usize) -> bool {
    text[..idx]
        .chars()
        .next_back()
        .map(|c| c.is_ascii_alphanumeric())
        .unwrap_or(false)
}

fn starts_with_ignore_case(haystack: &str, prefix: &str) -> bool {
    haystack
        .get(..prefix.len())
        .map(|s| s.eq_ignore_ascii_case(prefix))
        .unwrap_or(false)
}

fn strip_emails(text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '@' {
            i += 1;
            continue;
        }
        let mut start = i;
        while start > 0 && is_email_local_char(chars[start - 1]) {
            start -= 1;
        }
        let mut end = i + 1;
        while end < chars.len() && is_email_domain_char(chars[end]) {
            end += 1;
        }
        let local: String = chars[start..i].iter().collect();
        let domain: String = chars[i + 1..end].iter().collect();
        if is_valid_email(&local, &domain) {
            for slot in &mut chars[start..end] {
                *slot = ' ';
            }
            i = end;
        } else {
            i += 1;
        }
    }
    chars.into_iter().collect()
}

fn is_email_local_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

fn is_email_domain_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-')
}

fn is_valid_email(local: &str, domain: &str) -> bool {
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    if labels
        .iter()
        .any(|l| l.is_empty() || l.starts_with('-') || l.ends_with('-'))
    {
        return false;
    }
    labels
        .last()
        .map(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scores(text: &str) -> (u32, u32, u32) {
        let r = detect(text);
        (r.zh_score, r.latin_score, r.third_score)
    }

    #[test]
    fn pure_cases() {
        assert_eq!(detect("你好世界").category, LanguageCategory::Chinese);
        assert_eq!(detect("你好世界").zh_score, 4);
        assert_eq!(
            detect("Knowledge is power").category,
            LanguageCategory::Latin
        );
        assert_eq!(detect("Knowledge is power").latin_score, 6);
        assert_eq!(auto_target("你好世界", "en"), "en");
        assert_eq!(auto_target("Knowledge is power", "en"), "zh");
    }

    #[test]
    fn mixed_and_tie_rules() {
        assert_eq!(scores("把 getUserById 改成 getUserInfo 吧"), (4, 4, 0));
        assert_eq!(
            detect("把 getUserById 改成 getUserInfo 吧").category,
            LanguageCategory::Chinese
        );
        assert_eq!(scores("Hello 你好"), (2, 2, 0));
        assert_eq!(detect("Hello 你好").category, LanguageCategory::Chinese);
        assert_eq!(scores("The error says 无法连接"), (4, 6, 0));
        assert_eq!(
            detect("The error says 无法连接").category,
            LanguageCategory::Latin
        );
        assert_eq!(scores("Привет 你好"), (2, 0, 2));
        assert_eq!(detect("Привет 你好").category, LanguageCategory::Chinese);
    }

    #[test]
    fn third_language_branch() {
        let r = detect("今日はいい天気ですね");
        assert_eq!((r.zh_score, r.latin_score, r.third_score), (4, 0, 6));
        assert_eq!(r.category, LanguageCategory::Third);
        assert_eq!(auto_target("今日はいい天気ですね", "en"), "en");
        assert_eq!(auto_target("今日はいい天気ですね", "zh"), "zh");

        let ko = detect("안녕하세요");
        assert_eq!((ko.zh_score, ko.latin_score, ko.third_score), (0, 0, 5));
        assert_eq!(ko.category, LanguageCategory::Third);

        let ru = detect("Привет мир");
        assert_eq!((ru.zh_score, ru.latin_score, ru.third_score), (0, 0, 4));
        assert_eq!(ru.category, LanguageCategory::Third);
    }

    #[test]
    fn no_letters_falls_back_to_default_lang() {
        let r = detect("12345 !!! 😀");
        assert_eq!((r.zh_score, r.latin_score, r.third_score), (0, 0, 0));
        assert_eq!(r.category, LanguageCategory::Third);
        assert_eq!(auto_target("12345 !!!", "zh"), "zh");
        assert_eq!(auto_target("12345 !!!", "en"), "en");
    }

    #[test]
    fn ignores_urls_emails_code() {
        let url = detect("请看 https://example.com/a/very/long/path?x=1 这个链接");
        assert_eq!((url.zh_score, url.latin_score, url.third_score), (6, 0, 0));
        assert_eq!(url.category, LanguageCategory::Chinese);

        let inline = detect("运行 `cargo build --release` 后看结果");
        assert_eq!(
            (inline.zh_score, inline.latin_score, inline.third_score),
            (6, 0, 0)
        );
        assert_eq!(inline.category, LanguageCategory::Chinese);

        let fenced = detect("示例：\n```rust\nfn main() { println!(\"hello world\"); }\n```\n结束");
        assert_eq!(fenced.category, LanguageCategory::Chinese);
        assert_eq!(fenced.latin_score, 0);

        let tilde = detect("~~~\nhello world how are you\n~~~\n中文");
        assert_eq!(tilde.category, LanguageCategory::Chinese);
        assert_eq!(tilde.latin_score, 0);

        let unclosed = detect("正文\n```\nhello world forever");
        assert_eq!(unclosed.category, LanguageCategory::Chinese);
        assert_eq!(unclosed.latin_score, 0);

        let mail = detect("联系 user.name+tag@example.com 获取帮助");
        assert_eq!(mail.category, LanguageCategory::Chinese);
        assert_eq!(mail.latin_score, 0);
    }

    #[test]
    fn inline_code_backtick_rules() {
        assert_eq!(strip_inline_code("a `b` c"), "a   c");
        assert_eq!(strip_inline_code("``a ` b`` c"), "  c");
        assert_eq!(strip_inline_code("unclosed ` code"), "unclosed ` code");
    }

    #[test]
    fn url_edge_cases() {
        assert_eq!(strip_urls("xhttps://example.com"), "xhttps://example.com");
        assert_eq!(strip_urls("go https://a.test/x?y=1，谢谢"), "go  ，谢谢");
        assert_eq!(strip_urls("http://a.test 和 HTTPS://b.test"), "  和  ");
        assert_eq!(strip_emails("a@b"), "a@b");
        assert_eq!(strip_emails("mail a@b.co!"), "mail       !");
    }

    #[test]
    fn fallback_source_code_cases() {
        assert_eq!(fallback_source_code("你好"), Some("zh"));
        assert_eq!(fallback_source_code("hello"), Some("en"));
        assert_eq!(fallback_source_code("こんにちは"), None);
    }
}
