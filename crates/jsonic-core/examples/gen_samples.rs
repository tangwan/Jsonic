//! 生成 M0 预研用的 JSON 样本文件。
//!
//! 用法:`cargo run --release -p jsonic-core --example gen_samples -- <输出目录> [full|small]`
//! - `small`(默认):只生成 100MB 级样本,约 600MB;
//! - `full`:额外生成 500MB 与 2GB 样本,合计约 3.2GB。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

/// 写一个文件:先写 `head`,再重复写 `block` 直到达到 `target_bytes`,最后写 `tail`。
fn write_repeating(
    path: &Path,
    head: &[u8],
    block: &[u8],
    tail: &[u8],
    target_bytes: usize,
) -> std::io::Result<u64> {
    let mut w = BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    w.write_all(head)?;
    let mut written = head.len() as u64;
    while written + block.len() as u64 + (tail.len() as u64) < target_bytes as u64 {
        w.write_all(block)?;
        written += block.len() as u64;
    }
    w.write_all(tail)?;
    written += tail.len() as u64;
    w.flush()?;
    Ok(written)
}

const MB: usize = 1024 * 1024;

/// 一个样本生成器:给定输出路径和目标字节数。
type Gen = fn(&Path, usize) -> std::io::Result<u64>;

/// 最常见的形态:顶层对象里一个大数组,每个元素是嵌套两三层的小对象(约 200 字节)。
fn sample_objects(path: &Path, bytes: usize) -> std::io::Result<u64> {
    let mut block = Vec::new();
    for i in 0..1000 {
        block.extend_from_slice(
            format!(
                r#"{{"id":{i},"name":"订单_{i}","amount":{amount},"paid":{paid},"tags":["急","包邮"],"address":{{"city":"杭州{city}","street":"文一西路{i}号"}},"note":null}},"#,
                amount = (i * 37 % 9999) as f64 / 100.0,
                paid = i % 2 == 0,
                city = i % 20
            )
            .as_bytes(),
        );
    }
    // 把最后一个元素的逗号换成数组和对象的收尾
    let tail: &[u8] = br#"{"id":0}],"total":1000000}}"#;
    write_repeating(
        path,
        br#"{"code":0,"message":"ok","data":{"total":1000000,"list":["#,
        &block,
        tail,
        bytes,
    )
}

/// 最坏密度:全是小数字,平均每个元素只占两三个字节。
fn sample_dense(path: &Path, bytes: usize) -> std::io::Result<u64> {
    let mut block = String::new();
    for i in 0..1000 {
        block.push_str(&format!("{},", i % 10));
    }
    write_repeating(path, b"[", block.as_bytes(), b"0]", bytes)
}

/// 字符串占绝对多数:每个元素是一个约 70KB、带大量转义的字符串。
fn sample_strings(path: &Path, bytes: usize) -> std::io::Result<u64> {
    // 一个元素 = 1000 行带转义的文本(约 70KB)。块的结构是「内容 + 收尾引号 + 逗号 + 开头引号」,
    // 所以头部只需 `[` 加一个开头引号,尾部只需一个收尾引号加 `]`
    let mut one = String::new();
    for i in 0..1000 {
        one.push_str(&format!(
            "第{i}行内容 abcdefghijklmnopqrstuvwxyz 0123456789 中文内容 {{}} [] \\\\ \\\" \\n\\t"
        ));
    }
    one.push_str("\",\"");
    write_repeating(path, b"[\"", one.as_bytes(), b"\"]", bytes)
}

/// 单个超大字符串:整个文件就是一个约 100MB 的字符串值。
fn sample_one_big_string(path: &Path, bytes: usize) -> std::io::Result<u64> {
    let mut one = String::new();
    for i in 0..2000 {
        one.push_str(&format!(
            "chunk-{i} 文本内容 with \\\"quotes\\\" and \\\\ backslash and \\n newline "
        ));
    }
    write_repeating(path, b"[\"", one.as_bytes(), b"\"]", bytes)
}

/// 深度嵌套:5000 层数组,文件很小,用来确认不会栈溢出。
fn sample_deep(path: &Path, _bytes: usize) -> std::io::Result<u64> {
    let mut s = Vec::new();
    s.extend(std::iter::repeat_n(b'[', 5000));
    s.extend_from_slice(br#"{"k":"v"}"#);
    s.extend(std::iter::repeat_n(b']', 5000));
    std::fs::write(path, &s)?;
    Ok(s.len() as u64)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(
        args.next()
            .expect("用法:gen_samples <输出目录> [full|small]"),
    );
    let full = args.next().as_deref() == Some("full");
    std::fs::create_dir_all(&dir).expect("无法创建输出目录");

    let mut plan: Vec<(&str, usize, Gen)> = vec![
        ("objects_100m.json", 100 * MB, sample_objects),
        ("dense_100m.json", 100 * MB, sample_dense),
        ("strings_100m.json", 100 * MB, sample_strings),
        ("one_big_string_100m.json", 100 * MB, sample_one_big_string),
        ("deep_5000.json", 0, sample_deep),
    ];
    if full {
        let extra: Vec<(&str, usize, Gen)> = vec![
            ("objects_500m.json", 500 * MB, sample_objects),
            ("objects_2g.json", 2 * 1024 * MB, sample_objects),
            ("dense_500m.json", 500 * MB, sample_dense),
        ];
        plan.extend(extra);
    }

    for (name, bytes, gen) in plan {
        let path = dir.join(name);
        let t = Instant::now();
        let written = gen(&path, bytes).unwrap_or_else(|e| panic!("生成 {name} 失败: {e}"));
        println!("{name}\t{written}\t{} ms", t.elapsed().as_millis());
    }
}
