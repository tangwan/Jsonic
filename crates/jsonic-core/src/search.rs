//! 流式搜索:直接在原文上找,不建索引。
//!
//! 命中数有上限:结果太多时截断并告知调用方,避免把上千万个位置传到界面。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use memchr::memmem;

/// 搜索选项。
#[derive(Clone, Copy, Debug)]
pub struct SearchOptions {
    /// 把查询当作正则表达式。
    pub regex: bool,
    /// 忽略大小写。
    pub ignore_case: bool,
    /// 最多收集多少个命中位置。
    pub max_hits: usize,
}

/// 搜索结果。
#[derive(Debug)]
pub struct SearchResult {
    /// 命中位置(字节偏移),已排序。
    pub offsets: Vec<usize>,
    /// 是否因为超过上限而被截断。
    pub truncated: bool,
}

/// 把文本转成它在 JSON 字符串里的转义写法,非 ASCII 字符一律写成 `\uXXXX`。
///
/// 原文里的中文可能是 `中` 这种形态,直接搜原文会搜不到,所以两种写法都要找。
pub(crate) fn json_escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x80 => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out
}

/// 在 `src` 里搜索 `query`,返回命中位置。
pub fn search(src: &[u8], query: &str, opt: &SearchOptions) -> Result<SearchResult, String> {
    let mut patterns = vec![query.to_string(), json_escaped(query)];
    patterns.dedup();
    let mut offsets: Vec<usize> = Vec::new();
    if opt.regex || opt.ignore_case {
        // 正则模式:表达式本身原样使用,另外并上「把表达式当成普通文字、再转成 JSON 转义写法」的那一种。
        // 忽略大小写交给正则处理。
        let body = if opt.regex {
            format!("(?:{})|(?:{})", query, regex::escape(&json_escaped(query)))
        } else {
            patterns
                .iter()
                .map(|p| regex::escape(p))
                .collect::<Vec<_>>()
                .join("|")
        };
        let pattern = format!("{}({body})", if opt.ignore_case { "(?i)" } else { "" });
        let re = regex::bytes::Regex::new(&pattern)
            .map_err(|e| format!("正则表达式无效:{}", ferrify(e.to_string())))?;
        for m in re.find_iter(src).take(opt.max_hits + 1) {
            offsets.push(m.start());
        }
    } else {
        for p in &patterns {
            let finder = memmem::Finder::new(p.as_bytes());
            offsets.extend(finder.find_iter(src).take(opt.max_hits + 1));
        }
        offsets.sort_unstable();
        offsets.dedup();
    }
    let truncated = offsets.len() > opt.max_hits;
    offsets.truncate(opt.max_hits);
    Ok(SearchResult { offsets, truncated })
}

/// 正则库的报错里带多余的位置信息,这里只保留人类可读的部分。
fn ferrify(msg: String) -> String {
    msg.lines().next().unwrap_or(&msg).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPT: SearchOptions = SearchOptions {
        regex: false,
        ignore_case: false,
        max_hits: 1000,
    };

    fn find(src: &str, query: &str) -> Vec<usize> {
        search(src.as_bytes(), query, &OPT).unwrap().offsets
    }

    #[test]
    fn finds_literal_in_raw_and_escaped_forms() {
        assert_eq!(find(r#"{"a":"x"}"#, "x"), vec![6]);
        // 原文里是原样写法,或者 \uXXXX 转义写法,都要能找到
        assert_eq!(find("\"中文\"", "中文"), vec![1]);
        assert_eq!(find(r#""\u4e2d\u6587""#, "中文"), vec![1]);
        // 两种形态各出现一次
        assert_eq!(find("\"中文\",\"\\u4e2d\\u6587\"", "中文").len(), 2);
        assert!(find(r#"{"a":"x"}"#, "y").is_empty());
    }

    #[test]
    fn supports_regex_and_case_insensitive() {
        let r = search(
            b"[abc,ABC]",
            "a.c",
            &SearchOptions {
                regex: true,
                ignore_case: false,
                max_hits: 1000,
            },
        )
        .unwrap();
        assert_eq!(r.offsets, vec![1]);
        let i = search(
            b"[abc,ABC]",
            "abc",
            &SearchOptions {
                regex: false,
                ignore_case: true,
                max_hits: 1000,
            },
        )
        .unwrap();
        assert_eq!(i.offsets, vec![1, 5]);
        assert!(search(
            b"[1]",
            "(",
            &SearchOptions {
                regex: true,
                ignore_case: false,
                max_hits: 10
            }
        )
        .is_err());
    }

    #[test]
    fn truncates_when_too_many_hits() {
        let r = search(
            &vec![b'1'; 5000],
            "1",
            &SearchOptions {
                max_hits: 10,
                ..OPT
            },
        )
        .unwrap();
        assert_eq!((r.offsets.len(), r.truncated), (10, true));
    }

    #[test]
    fn escapes_for_json_string() {
        assert_eq!(json_escaped("a\"b\\c\n\u{1}"), "a\\\"b\\\\c\\n\\u0001");
        assert_eq!(json_escaped("中😀"), "\\u4e2d\\ud83d\\ude00");
    }
}
