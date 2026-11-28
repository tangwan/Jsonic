//! 流式格式化。
//!
//! 只调整空白,字符串、数字、字面量原样复制——所以大整数、长小数、转义写法都不会被改写。
//! 边读边写,不在内存里拼接整块结果。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use crate::error::{Reason, ScanError};
use crate::scanner::{scalar_end, skip_string, skip_ws};
use std::io::Write;

/// 格式化错误:要么输入不是合法 JSON,要么写输出失败。
#[derive(Debug)]
pub enum FmtError {
    Scan(ScanError),
    Io(std::io::Error),
}

impl From<ScanError> for FmtError {
    fn from(e: ScanError) -> Self {
        Self::Scan(e)
    }
}

impl From<std::io::Error> for FmtError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl std::fmt::Display for FmtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scan(e) => write!(f, "输入不是合法 JSON:{}", e),
            Self::Io(e) => write!(f, "写出失败:{}", e),
        }
    }
}

impl std::error::Error for FmtError {}

/// 缩进字符串最多缓存到这个深度。缓存第 d 层要占 d 倍缩进宽度的内存,总占用随深度平方增长,
/// 所以设一个上限;更深的层级按需逐层写,不做缓存。
const INDENT_CACHE_MAX_DEPTH: usize = 64;

/// 写一个换行加 `depth` 层缩进。
/// 常见深度(不超过 `INDENT_CACHE_MAX_DEPTH`)直接写预先拼好的缓存;更深的层级分两段写,
/// 内存占用有上限,不随文档深度增长。
fn write_indent(
    out: &mut dyn Write,
    indent: &[u8],
    depth: usize,
    cache: &mut Vec<Box<[u8]>>,
) -> Result<(), FmtError> {
    // 第 0 层是空串,所以缓存要先放一个空元素
    if cache.is_empty() {
        cache.push(Vec::new().into_boxed_slice());
    }
    while cache.len() <= depth.min(INDENT_CACHE_MAX_DEPTH) {
        let mut s = Vec::with_capacity(indent.len() * (cache.len() + 1));
        if let Some(prev) = cache.last() {
            s.extend_from_slice(prev);
        }
        s.extend_from_slice(indent);
        cache.push(s.into_boxed_slice());
    }
    out.write_all(b"\n")?;
    let cached = depth.min(INDENT_CACHE_MAX_DEPTH);
    out.write_all(&cache[cached])?;
    for _ in cached..depth {
        out.write_all(indent)?;
    }
    Ok(())
}

/// 把 `src` 按 `indent` 缩进后流式写入 `out`。
///
/// `compact` 为 true 时输出单行(去掉所有空白,冒号后不加空格)。
/// 输入应当是合法 JSON;遇到无法识别的结构时返回错误。逗号、冒号的位置不在这里校验。
/// `out` 最好套一层 `BufWriter`。
pub fn format_write(
    src: &[u8],
    indent: &[u8],
    compact: bool,
    out: &mut dyn Write,
) -> Result<(), FmtError> {
    let mut indents: Vec<Box<[u8]>> = Vec::new();
    // 未闭合容器:(对应的闭合括号, 是否还没有任何子项)
    let mut stack: Vec<(u8, bool)> = Vec::with_capacity(16);
    let mut j = 0;
    // 冒号之后紧跟的是值,前面不换行
    let mut after_colon = false;

    // 写一个值之前调用:按需要在前面补换行和缩进,并标记所在容器非空
    macro_rules! before_value {
        () => {
            if !stack.is_empty() {
                // 未闭合容器的个数 = 这个值所在的缩进层级
                let depth = stack.len();
                if after_colon {
                    after_colon = false;
                } else if !compact {
                    write_indent(out, indent, depth, &mut indents)?;
                }
                stack.last_mut().unwrap().1 = false;
            }
        };
    }

    loop {
        j = skip_ws(src, j);
        let c = match src.get(j) {
            Some(c) => *c,
            None => break,
        };
        match c {
            b'{' | b'[' => {
                before_value!();
                out.write_all(&[c])?;
                stack.push((if c == b'{' { b'}' } else { b']' }, true));
                j += 1;
            }
            b'}' | b']' => {
                let (close, empty) = stack
                    .pop()
                    .ok_or_else(|| ScanError::new(j, Reason::UnexpectedByte))?;
                if close != c {
                    return Err(ScanError::new(j, Reason::UnexpectedByte).into());
                }
                if !empty && !compact {
                    write_indent(out, indent, stack.len(), &mut indents)?;
                }
                out.write_all(&[c])?;
                j += 1;
            }
            b',' => {
                out.write_all(b",")?;
                j += 1;
            }
            b':' => {
                out.write_all(b":")?;
                if !compact {
                    out.write_all(b" ")?;
                }
                after_colon = true;
                j += 1;
            }
            b'"' => {
                let end = skip_string(src, j)?;
                before_value!();
                out.write_all(&src[j..end])?;
                j = end;
            }
            b'-' | b'0'..=b'9' | b't' | b'f' | b'n' => {
                let end = scalar_end(src, j, c)?.0;
                before_value!();
                out.write_all(&src[j..end])?;
                j = end;
            }
            _ => return Err(ScanError::new(j, Reason::UnexpectedByte).into()),
        }
    }
    if !stack.is_empty() {
        return Err(ScanError::new(src.len(), Reason::UnexpectedByte).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 格式化后返回内部使用的缩进缓存,用来检查它的条目数有上限。
    fn indent_cache_after_format(src: &[u8]) -> Vec<Box<[u8]>> {
        let mut cache = Vec::new();
        let mut out = Vec::new();
        // 直接驱动缓存:对文档里出现过的最大深度写一次缩进
        write_indent(
            &mut out,
            b"  ",
            src.iter().filter(|&&b| b == b'[').count(),
            &mut cache,
        )
        .unwrap();
        cache
    }

    fn fmt(src: &str, indent: &str, compact: bool) -> String {
        let mut out = Vec::new();
        format_write(src.as_bytes(), indent.as_bytes(), compact, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn pretty_prints() {
        assert_eq!(
            fmt(r#"{ "a" : 1 , "b" : [ true , null ] }"#, "  ", false),
            "{\n  \"a\": 1,\n  \"b\": [\n    true,\n    null\n  ]\n}"
        );
        assert_eq!(fmt("[1,2]", "\t", false), "[\n\t1,\n\t2\n]");
    }

    #[test]
    fn keeps_empty_containers_on_one_line() {
        assert_eq!(
            fmt("{ \"a\": { }, \"b\": [ ] }", "  ", false),
            "{\n  \"a\": {},\n  \"b\": []\n}"
        );
        assert_eq!(fmt("{}", "  ", false), "{}");
        assert_eq!(fmt("[]", "  ", false), "[]");
    }

    #[test]
    fn compact_removes_all_whitespace() {
        assert_eq!(
            fmt("{\n  \"a\" : 1,\n  \"b\": [ 1, 2 ]\n}", "  ", true),
            r#"{"a":1,"b":[1,2]}"#
        );
    }

    #[test]
    fn does_not_touch_whitespace_inside_strings() {
        assert_eq!(
            fmt(r#"{ "a b" : "x  y\n z" }"#, "  ", true),
            r#"{"a b":"x  y\n z"}"#
        );
    }

    #[test]
    fn copies_scalars_verbatim() {
        assert_eq!(
            fmt(
                "[900719925474099312345, 1.2300, 1e+09, \"\\u00e9\"]",
                "  ",
                false
            ),
            "[\n  900719925474099312345,\n  1.2300,\n  1e+09,\n  \"\\u00e9\"\n]"
        );
    }

    #[test]
    fn formats_top_level_scalar() {
        assert_eq!(fmt(" 42 ", "  ", false), "42");
        assert_eq!(fmt(" \"a\" ", "  ", false), "\"a\"");
    }

    #[test]
    fn deep_nesting_does_not_grow_the_indent_cache() {
        // 缩存有上限:深度一万层的文档,缓存里最多只留 65 个条目
        let depth = 10_000;
        let mut src = vec![b'['; depth];
        src.extend(std::iter::repeat_n(b']', depth));
        let cache = indent_cache_after_format(&src);
        assert_eq!(cache.len(), 65);
        // 输出仍然正确:括号数量不变、能通过校验,并且第 n 行的缩进正好是 n 层
        let mut out = Vec::new();
        format_write(&src, b"  ", false, &mut out).unwrap();
        assert_eq!(out.iter().filter(|&&b| b == b'[').count(), depth);
        assert_eq!(out.iter().filter(|&&b| b == b']').count(), depth);
        crate::validate(&out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let line = text.lines().nth(5000).unwrap();
        assert_eq!(line, format!("{}[", " ".repeat(5000 * 2)));
    }

    #[test]
    fn rejects_malformed_input() {
        // 逗号、冒号的位置不在这里校验,由调用方先校验输入
        for input in ["{]", "[1", "\"a", "[x]", "[}"] {
            assert!(
                format_write(input.as_bytes(), b"  ", false, &mut Vec::new()).is_err(),
                "应报错: {input:?}"
            );
        }
    }
}
