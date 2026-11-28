//! 与 `serde_json` 的差分测试:同一份输入,两个解析器的「合法 / 非法」判断必须一致;
//! 判定合法时,我们格式化出来的结果必须和原文语义相同。
//!
//! 生成用的随机数是一个很小的线性同余发生器,避免为此引入随机数库。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use jsonic_core::{child_starts, children, format_write, skip_value, validate, Child, Kind};
use serde_json::Value;

/// 线性同余伪随机数发生器,种子固定,测试可重复。
struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    /// `[0, n)` 内的整数。
    fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n
    }
}

/// 随机生成一个 JSON 值。刻意包含各种边界:空容器、长数字、转义字符、重复 key。
fn random_value(rng: &mut Lcg, depth: u32) -> Value {
    random_value_with(rng, depth, false)
}

/// 同上,但对象的 key 全部唯一。结构核对要用 serde_json 解析出的值当标准答案,
/// 而 serde_json 遇到重复 key 只保留最后一个,没法逐个核对,所以那项测试只用唯一的 key。
fn random_value_unique(rng: &mut Lcg, depth: u32) -> Value {
    random_value_with(rng, depth, true)
}

fn random_value_with(rng: &mut Lcg, depth: u32, unique_keys: bool) -> Value {
    // 越深越倾向生成标量
    let max_kind = if depth >= 6 { 6 } else { 8 };
    match rng.below(max_kind) {
        0 => Value::Null,
        1 => Value::Bool(rng.below(2) == 0),
        2 => Value::from(rng.next_u32() as i64),
        3 => Value::from(-(rng.next_u32() as i64)),
        4 => Value::from((rng.next_u32() as f64) / 1000.0),
        5 => Value::String(random_string(rng)),
        6 => {
            let n = rng.below(4);
            Value::Array((0..n).map(|_| random_value(rng, depth + 1)).collect())
        }
        _ => {
            let n = rng.below(4);
            let mut map = serde_json::Map::new();
            for _ in 0..n {
                // key 只从很小的集合里取,制造出重复 key
                let key = if unique_keys {
                    format!("k{n}_{}", rng.next_u32())
                } else {
                    ["a", "b", "c", "", "k k"][rng.below(5) as usize].to_string()
                };
                map.insert(key, random_value(rng, depth + 1));
            }
            Value::Object(map)
        }
    }
}

fn random_string(rng: &mut Lcg) -> String {
    // 同时覆盖普通 ASCII、需要转义的字符、中文、四字节字符
    let pieces = [
        "",
        "abc",
        "0",
        " ",
        "\\n",
        "\\t",
        "\\\"",
        "\\\\",
        "\\/",
        "中文",
        "é",
        "😀",
        "\\u0000",
        "\\b\\f\\r",
        "{}[],:",
        "-1.5e3",
        "null",
        "a\\u0001b",
    ];
    let n = rng.below(4);
    (0..n)
        .map(|_| pieces[rng.below(pieces.len() as u32) as usize])
        .collect()
}

/// 把值渲染成文本:一半概率紧凑,一半概率在记号之间随机插入空白。
///
/// 空白只插在字符串外面。JSON 允许任意两个记号之间有空白,而字符串里出现未转义的控制字符是非法的,
/// 所以「不进字符串」是保证渲染结果合法的关键——结构核对那项测试依赖这一点。
fn render(rng: &mut Lcg, value: &Value) -> Vec<u8> {
    let compact = value.to_string();
    if rng.below(2) == 0 {
        return compact.into_bytes();
    }
    let spaces: [&[u8]; 5] = [b" ", b"\n", b"\t", b"\r\n", b"  "];
    let mut out = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for (i, b) in compact.bytes().enumerate() {
        if in_string {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        let boundary = matches!(b, b'{' | b'[' | b',' | b':' | b'}' | b']');
        if i > 0 && boundary && rng.below(3) == 0 {
            out.extend_from_slice(spaces[rng.below(spaces.len() as u32) as usize]);
        }
        out.push(b);
        if b == b'"' {
            in_string = true;
        }
        if boundary && rng.below(3) == 0 {
            out.extend_from_slice(spaces[rng.below(spaces.len() as u32) as usize]);
        }
    }
    out
}

/// 改动时可以注入的可打印字节:结构字符、数字和字面量的组成字符。
const ALPHABET: &[u8] = b"{}[],:\"\\0123456789.-+eEtrufalsn";

/// 对合法输入做随机改动:替换、删除、插入、截断,以及插入一个原始控制字符。
///
/// 除了最后一种,改动都保持输入是合法 UTF-8。控制字符(0x00~0x1F)落在字符串里是非法的,
/// 落在记号之间则是合法空白——两种情况都要求两个解析器判断一致。
fn mutate(rng: &mut Lcg, input: &[u8]) -> Vec<u8> {
    let mut bytes = input.to_vec();
    match rng.below(5) {
        0 if !bytes.is_empty() => {
            let i = rng.below(bytes.len() as u32) as usize;
            bytes[i] = ALPHABET[rng.below(ALPHABET.len() as u32) as usize];
        }
        1 if !bytes.is_empty() => {
            let i = rng.below(bytes.len() as u32) as usize;
            bytes.remove(i);
        }
        2 => {
            let i = rng.below(bytes.len() as u32 + 1) as usize;
            bytes.insert(i, ALPHABET[rng.below(ALPHABET.len() as u32) as usize]);
        }
        3 => {
            let i = rng.below(bytes.len() as u32 + 1) as usize;
            bytes.insert(i, rng.below(0x20) as u8);
        }
        _ => {
            let n = rng.below(bytes.len() as u32 + 1) as usize;
            bytes.truncate(n);
        }
    }
    bytes
}

/// 断言两个解析器对同一份输入的判断一致;合法时再检查格式化结果。
fn check(input: &[u8], context: &str) {
    let theirs = serde_json::from_slice::<Value>(input);
    let ours = validate(input);
    match (theirs, ours) {
        (Ok(expected), Ok(())) => {
            for (label, indent, compact) in [
                ("pretty2", "  ", false),
                ("prettyTab", "\t", false),
                ("compact", "  ", true),
            ] {
                let mut out = Vec::new();
                format_write(input, indent.as_bytes(), compact, &mut out).unwrap_or_else(|e| {
                    panic!(
                        "{context}: {label} 格式化失败: {e}\n输入: {:?}",
                        String::from_utf8_lossy(input)
                    )
                });
                validate(&out)
                    .unwrap_or_else(|e| panic!("{context}: {label} 的输出不是合法 JSON: {e}"));
                let actual: Value = serde_json::from_slice(&out).unwrap_or_else(|e| {
                    panic!(
                        "{context}: {label} 的输出 serde_json 解析失败: {e}\n输出: {:?}",
                        String::from_utf8_lossy(&out)
                    )
                });
                assert_eq!(
                    actual,
                    expected,
                    "{context}: {label} 输出与原文语义不同\n输入: {:?}",
                    String::from_utf8_lossy(input)
                );
            }
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(e)) => panic!(
            "{context}: serde_json 判定合法,我们判定非法: {e}\n输入: {:?}",
            String::from_utf8_lossy(input)
        ),
        (Err(e), Ok(())) => {
            // 两处有意的差异,见文件末尾「与 serde_json 的已知差异」
            let known = e.to_string().contains("number out of range") || has_lone_surrogate(input);
            assert!(
                known,
                "{context}: serde_json 判定非法({e}),我们判定合法\n输入: {:?}",
                String::from_utf8_lossy(input)
            );
            // 我们接受时,输出必须仍然合法,且再次格式化结果不变
            let mut first = Vec::new();
            format_write(input, b"  ", true, &mut first).unwrap();
            let mut second = Vec::new();
            format_write(&first, b"  ", true, &mut second).unwrap();
            assert_eq!(first, second, "{context}: 压缩结果不稳定");
            validate(&first).unwrap();
        }
    }
}

/// 输入里是否有「不成对」的 `\uXXXX` 代理项转义。
fn has_lone_surrogate(input: &[u8]) -> bool {
    fn unit_at(s: &[u8], i: usize) -> Option<u32> {
        let hex = std::str::from_utf8(s.get(i..i + 4)?).ok()?;
        u32::from_str_radix(hex, 16).ok()
    }
    let mut i = 0;
    while let Some(k) = input[i..].iter().position(|&b| b == b'\\') {
        let at = i + k;
        if input.get(at + 1) == Some(&b'u') {
            if let Some(u) = unit_at(input, at + 2) {
                if (0xD800..0xDC00).contains(&u) {
                    // 高代理项后面必须紧跟一个低代理项
                    let ok = input.get(at + 6..at + 8) == Some(b"\\u")
                        && unit_at(input, at + 8).is_some_and(|v| (0xDC00..0xE000).contains(&v));
                    if !ok {
                        return true;
                    }
                    i = at + 12;
                    continue;
                }
                if (0xDC00..0xE000).contains(&u) {
                    return true;
                }
            }
        }
        i = at + 2;
    }
    false
}

#[test]
fn agrees_with_serde_json_on_random_documents() {
    let mut rng = Lcg(0x5eed_1234_abcd_0001);
    for i in 0..20_000 {
        let value = random_value(&mut Lcg(rng.next_u32() as u64 | 1), 0);
        let text = render(&mut rng, &value);
        check(&text, &format!("第 {i} 个随机文档"));
    }
}

#[test]
fn agrees_with_serde_json_on_mutated_documents() {
    let mut rng = Lcg(0x5eed_0000_0000_0002);
    for i in 0..60_000 {
        let value = random_value(&mut Lcg(rng.next_u32() as u64 | 1), 0);
        let text = render(&mut rng, &value);
        let mutated = mutate(&mut rng, &text);
        check(&mutated, &format!("第 {i} 个改动文档"));
    }
}

#[test]
fn agrees_with_serde_json_on_edge_cases() {
    let cases: &[&[u8]] = &[
        b"",
        b" ",
        b"null",
        b"true",
        b"false",
        b"0",
        b"-0",
        b"0.0",
        b"-0.0e0",
        b"1e0",
        b"1E+2",
        b"1e-2",
        b"0e0",
        b"00",
        b"01",
        b"-",
        b"-01",
        b"1.",
        b".1",
        b"1e",
        b"1e+",
        b"+1",
        b"1.0.0",
        b"0x10",
        b"Infinity",
        b"NaN",
        b"nul",
        b"tru",
        b"True",
        b"NULL",
        b"\"",
        b"\"\"",
        b"\"\\\"",
        b"\"\\\\\"",
        b"\"\\/\"",
        b"\"\\u0000\"",
        b"\"\\uFFFF\"",
        b"\"\\uD800\"",
        b"\"\\u00e9\"",
        b"\"\\uD800\\uDC00\"",
        b"\"\\uD7FF\"",
        b"\"\\uE000\"",
        b"\"\\x41\"",
        b"\"\\u00\"",
        b"\"\\uZZZZ\"",
        b"\"\\U0041\"",
        b"\"a\nb\"",
        b"\"a\tb\"",
        b"\"a\0b\"",
        b"\"a\x7fb\"",
        b"\"\xC3\xA9\"",
        b"\"\xE4\xB8\xAD\"",
        b"\"\xF0\x9F\x98\x80\"",
        b"\"\xFF\"",
        b"\"\xC3\"",
        b"\"\xE4\xB8\"",
        b"\"\xED\xA0\x80\"",
        b"[]",
        b"[ ]",
        b"[,]",
        b"[1,]",
        b"[,1]",
        b"[1 2]",
        b"[1,,2]",
        b"[[[1]]]",
        b"[1",
        b"[1}",
        b"]",
        b"}",
        b"{}",
        b"{ }",
        b"{,}",
        b"{\"a\"}",
        b"{\"a\":}",
        b"{\"a\":1,}",
        b"{\"a\":,1}",
        b"{\"a\"::1}",
        b"{a:1}",
        b"{\"a\" 1}",
        b"{\"a\":1,\"b\":2}",
        b"{\"a\":1 \"b\":2}",
        b"{\"a\":1,\"a\":2}",
        b"{\"a\":1]",
        b"{",
        b"{\"a\":1",
        b"\xEF\xBB\xBF{}",
        b"\t\r\n [1] \n",
        b"[] {}",
        b"{}[]",
        b"[1]x",
        b"nulll",
        b"[900719925474099312345]",
        b"[18446744073709551616]",
        b"[-9223372036854775809]",
        b"[1.7976931348623157e308]",
        b"[0.1]",
        b"[123456789012345678901234567890.12345678901234567890]",
        b"[1e-3]",
        b"[2.5e300]",
    ];
    for input in cases {
        check(
            input,
            &format!("边界用例 {:?}", String::from_utf8_lossy(input)),
        );
    }
}

#[test]
fn copies_numbers_verbatim_even_beyond_f64_precision() {
    // 我们只搬运字节,不做数值转换;这一条不依赖 serde_json 的行为
    let input = b"[9007199254740993, 1.2300, 1e+400, -0.0, 123456789012345678901234567890]";
    let mut out = Vec::new();
    format_write(input, b"  ", true, &mut out).unwrap();
    assert_eq!(
        out,
        b"[9007199254740993,1.2300,1e+400,-0.0,123456789012345678901234567890]"
    );
    let mut out = Vec::new();
    format_write(input, b"  ", false, &mut out).unwrap();
    assert_eq!(out, b"[\n  9007199254740993,\n  1.2300,\n  1e+400,\n  -0.0,\n  123456789012345678901234567890\n]");
}

// ---------------------------------------------------------------------------
// 与 serde_json 的已知差异(都是有意的,上面两个「判定一致」的断言对它们放行):
//
// 1. 数值超出 f64 范围(如 `1e885`):serde_json 报错;我们接受。
//    Jsonic 是查看器,只搬运字节、不做数值转换,不应该因为一个很大的数就拒绝打开文件。
// 2. 不成对的代理项转义(如 `"\uD800"`):serde_json 报错;我们接受。
//    JavaScript 的 JSON.stringify 会产出这种写法,显示时按替换字符处理即可。
//
// 除此之外,随机生成的 6 万份文档和全部边界用例上,两者的判断完全一致。

// ---------------------------------------------------------------------------
// 结构核对:`children()` 报告的每一个直接子项,都必须与 serde_json 解析出来的值对得上。
// 这项测试是补上的:早先有一个缺陷——嵌套对象里的 key 会把直接成员的 key 覆盖掉——
// 只检查「合法 / 非法」和「格式化结果」的测试发现不了它。
// ---------------------------------------------------------------------------

fn kind_of(value: &Value) -> Kind {
    match value {
        Value::Null => Kind::Null,
        Value::Bool(_) => Kind::Bool,
        Value::Number(_) => Kind::Number,
        Value::String(_) => Kind::String,
        Value::Array(_) => Kind::Array,
        Value::Object(_) => Kind::Object,
    }
}

/// 递归核对:位于 `open` 处的容器,它的直接子项必须与 `expected` 的成员一一对应。
fn check_children(src: &[u8], open: usize, expected: &Value, context: &str) {
    let actual: Vec<Child> = children(src, open)
        .unwrap_or_else(|e| panic!("{context}: 无法枚举子项: {e}"))
        .map(|c| c.unwrap_or_else(|e| panic!("{context}: 子项扫描出错: {e}")))
        .collect();
    match expected {
        Value::Object(map) => {
            assert_eq!(actual.len(), map.len(), "{context}: 对象成员个数不一致");
            for child in &actual {
                let (ks, ke) = child
                    .key
                    .unwrap_or_else(|| panic!("{context}: 对象成员缺少 key"));
                let key: String = serde_json::from_slice(&src[ks..ke])
                    .expect("key 区间应是一个合法的 JSON 字符串");
                let value = map
                    .get(&key)
                    .unwrap_or_else(|| panic!("{context}: 多出了成员 {key:?}"));
                check_child(src, child, value, context);
            }
        }
        Value::Array(items) => {
            assert_eq!(actual.len(), items.len(), "{context}: 数组元素个数不一致");
            for (child, value) in actual.iter().zip(items) {
                assert!(child.key.is_none(), "{context}: 数组元素不应有 key");
                check_child(src, child, value, context);
            }
        }
        other => panic!("{context}: 期望是容器,实际是 {other}"),
    }
    check_starts(src, open, &actual, context);
}

/// 起点模式与普通模式对同一个容器必须给出相同的子项序列(同样的 key、起点、类型);
/// 从起点用 `skip_value` 现算出的终点,必须等于普通模式给出的终点。
fn check_starts(src: &[u8], open: usize, complete: &[Child], context: &str) {
    let starts: Vec<jsonic_core::ChildStart> = child_starts(src, open)
        .unwrap_or_else(|e| panic!("{context}: 无法按起点枚举子项: {e}"))
        .map(|c| c.unwrap_or_else(|e| panic!("{context}: 起点枚举出错: {e}")))
        .collect();
    assert_eq!(
        starts.len(),
        complete.len(),
        "{context}: 起点模式与普通模式的子项个数不一致"
    );
    for (start, child) in starts.iter().zip(complete) {
        assert_eq!(
            (start.key, start.start, start.kind),
            (child.key, child.start, child.kind),
            "{context}: 起点模式的子项与普通模式不一致"
        );
        let end = skip_value(src, start.start)
            .unwrap_or_else(|e| panic!("{context}: 从起点算终点失败: {e}"));
        assert_eq!(
            end, child.end,
            "{context}: 从起点算出的终点与普通模式不一致"
        );
    }
}

/// 核对一个子项:类型一致;它的字节区间恰好是一个完整的值(前面不多、后面不少);容器则继续向下核对。
fn check_child(src: &[u8], child: &Child, value: &Value, context: &str) {
    assert_eq!(child.kind, kind_of(value), "{context}: 子项类型不一致");
    // from_slice 在值之后还有多余内容时会报错,所以这一步同时验证了区间既不缺也不多
    let reparsed: Value =
        serde_json::from_slice(&src[child.start..child.end]).unwrap_or_else(|e| {
            panic!(
                "{context}: 子项区间不是完整的值: {e}\n区间内容: {:?}",
                String::from_utf8_lossy(&src[child.start..child.end])
            )
        });
    assert_eq!(
        &reparsed, value,
        "{context}: 子项区间解析出的值与原文不一致"
    );
    if matches!(child.kind, Kind::Object | Kind::Array) {
        check_children(src, child.start, value, context);
    }
}

#[test]
fn children_match_serde_json_structure() {
    let mut rng = Lcg(0x5eed_0000_0000_0003);
    for i in 0..3000 {
        let value = random_value_unique(&mut Lcg(rng.next_u32() as u64 | 1), 0);
        let text = render(&mut rng, &value);
        let context = format!("第 {i} 个随机文档");
        validate(&text).unwrap_or_else(|e| panic!("{context}: 自身校验失败: {e}"));
        // 根是标量的文档没有子项可核对
        if value.is_object() || value.is_array() {
            check_children(&text, 0, &value, &context);
        }
    }
}

#[test]
fn children_report_direct_member_key_not_nested_key() {
    let src = br#"{"data": {"list": [{"id": 0}, {"id": 1}], "n": 2}}"#;
    let roots: Vec<Child> = children(src, 0).unwrap().map(|c| c.unwrap()).collect();
    assert_eq!(roots.len(), 1);
    assert_eq!(
        &src[roots[0].key.unwrap().0..roots[0].key.unwrap().1],
        b"\"data\""
    );
    let data: Vec<Child> = children(src, roots[0].start)
        .unwrap()
        .map(|c| c.unwrap())
        .collect();
    let keys: Vec<&[u8]> = data
        .iter()
        .map(|c| &src[c.key.unwrap().0..c.key.unwrap().1])
        .collect();
    assert_eq!(keys, vec![&br#""list""#[..], &br#""n""#[..]]);
}
