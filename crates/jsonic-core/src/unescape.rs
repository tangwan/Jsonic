//! 去转义:把「被当成 JSON 字符串包起来的 JSON」一层层剥开。
//!
//! 例如 `"{\"a\":1}"` 剥一层得到 `{"a":1}`。每剥一层都产出一份新内容,最多剥 `MAX_LAYERS` 层。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use std::borrow::Cow;

/// 最多剥多少层。
pub const MAX_LAYERS: usize = 5;

/// 如果 `src` 整体是一个 JSON 字符串,就把它解码后返回;否则返回 `None`。
///
/// 只有确认解出来的内容仍然是合法 JSON(或仍是字符串)时才算成功,
/// 避免把普通的字符串值(比如 `"hello"`)误当成被转义的文档。
pub fn unescape_string(src: &[u8]) -> Option<Cow<'_, [u8]>> {
    let text = std::str::from_utf8(src).ok()?;
    let trimmed = text.trim();
    let inner = trimmed.strip_prefix('"')?.strip_suffix('"')?;
    // 去掉首尾空白后,开头和结尾的引号必须是成对的外层引号:结尾那个前面不能是奇数个反斜杠
    let mut backslashes = 0;
    for b in inner.bytes().rev() {
        if b == b'\\' {
            backslashes += 1;
        } else {
            break;
        }
    }
    if backslashes % 2 == 1 {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(inner.len());
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'\\' => {
                let (decoded, len) = decode_escape(&bytes[i + 1..])?;
                out.extend_from_slice(&decoded);
                i += 1 + len;
            }
            // 字符串里不允许出现未转义的控制字符
            0x00..=0x1f => return None,
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    // 解码结果必须仍然是一个 JSON 文档,或者仍然是一个「包着文档的字符串」;
    // 否则它只是个普通字符串值(例如 "hello"),不是被转义的文档
    let trimmed_out = String::from_utf8_lossy(&out);
    let head = trimmed_out.trim_start().as_bytes().first().copied();
    let is_document = matches!(head, Some(b'{') | Some(b'['));
    let is_wrapped = matches!(head, Some(b'"')) && unescape_string(&out).is_some();
    if !is_document && !is_wrapped {
        return None;
    }
    Some(Cow::Owned(out))
}

/// 解码 `\\` 后面那一段,返回解码出的字节和这一段消耗的长度(不含 `\\`)。
fn decode_escape(rest: &[u8]) -> Option<(Vec<u8>, usize)> {
    let out = |s: &str| Some((s.as_bytes().to_vec(), 1));
    match rest.first()? {
        b'"' => out("\""),
        b'\\' => out("\\"),
        b'/' => out("/"),
        b'b' => out("\u{8}"),
        b'f' => out("\u{c}"),
        b'n' => out("\n"),
        b'r' => out("\r"),
        b't' => out("\t"),
        b'u' => {
            let hex = std::str::from_utf8(rest.get(1..5)?).ok()?;
            let unit = u16::from_str_radix(hex, 16).ok()?;
            let c = if (0xd800..0xdc00).contains(&unit) {
                // 高代理项后面必须紧跟一个 \uXXXX 的低代理项
                if rest.get(5..7) != Some(b"\\u") {
                    return None;
                }
                let low = std::str::from_utf8(rest.get(7..11)?).ok()?;
                let low = u16::from_str_radix(low, 16).ok()?;
                char::from_u32(0x10000 + ((unit as u32 - 0xd800) << 10) + (low as u32 - 0xdc00))?
            } else {
                char::from_u32(unit as u32)?
            };
            let mut buf = [0u8; 4];
            // 代理对一共占 11 个字节(uXXXX + \uXXXX),单个占 5 个
            let len = if (0xd800..0xdc00).contains(&unit) {
                11
            } else {
                5
            };
            Some((c.encode_utf8(&mut buf).as_bytes().to_vec(), len))
        }
        _ => None,
    }
}

/// 反复剥掉外层的字符串包装,返回(剥好的内容, 剥了几层)。不需要剥时层数为 0。
pub fn unescape_layers(src: &[u8]) -> (Cow<'_, [u8]>, usize) {
    let mut layers = 0;
    let mut owned: Option<Vec<u8>> = None;
    while layers < MAX_LAYERS {
        let current: &[u8] = owned.as_deref().unwrap_or(src);
        let Some(next) = unescape_string(current) else {
            break;
        };
        owned = Some(next.into_owned());
        layers += 1;
    }
    match owned {
        Some(v) => (Cow::Owned(v), layers),
        None => (Cow::Borrowed(src), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(text: &str) -> (String, usize) {
        let (out, n) = unescape_layers(text.as_bytes());
        (String::from_utf8(out.into_owned()).unwrap(), n)
    }

    #[test]
    fn peels_nested_string_wrappers() {
        assert_eq!(layers(r#""{\"a\":1}""#), (r#"{"a":1}"#.to_string(), 1));
        assert_eq!(layers(r#"""{\"a\":1}"" "#), (r#"{"a":1}"#.to_string(), 2));
        assert_eq!(layers(r#"{"a":1}"#), (r#"{"a":1}"#.to_string(), 0));
        assert_eq!(
            layers(r#""hello""#),
            (r#""hello""#.to_string(), 0),
            "普通字符串不是被包起来的文档"
        );
        assert_eq!(layers(r#""[1,2]""#), (r#"[1,2]"#.to_string(), 1));
    }

    #[test]
    fn decodes_escapes() {
        assert_eq!(
            layers(r#""{\"s\":\"a\\nb\"}""#),
            (r#"{"s":"a\nb"}"#.to_string(), 1)
        );
        assert_eq!(decode_escape(b"u4e2d").unwrap().0, "中".as_bytes());
        assert_eq!(
            decode_escape(b"ud83d\\ude00").unwrap(),
            ("😀".as_bytes().to_vec(), 11)
        );
        assert!(decode_escape(b"ud800x").is_none(), "孤立的高代理项");
        assert!(decode_escape(b"x41").is_none(), "不认识的转义");
        assert!(
            unescape_string(
                br#""a
b""#
            )
            .is_none(),
            "字符串里不能有原始换行"
        );
    }
}
