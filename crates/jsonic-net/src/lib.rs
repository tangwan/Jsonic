//! Jsonic 网络层:解析 curl 命令、执行 HTTP 请求并把响应体流式写入文件。
//!
//! 响应体不整体读进内存,而是边下载边写文件,所以内存占用与响应大小无关。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use reqwest::blocking::{Client, Response};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// 一个 HTTP 请求。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestSpec {
    pub method: String,
    pub url: String,
    /// 请求头,顺序与出现顺序一致。
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

/// 这些选项后面跟一个值,但我们用不上,解析时跳过。
const IGNORED_WITH_VALUE: &[&str] = &[
    "-o",
    "--output",
    "-m",
    "--max-time",
    "--connect-timeout",
    "-w",
    "--write-out",
    "-D",
    "--dump-header",
    "-c",
    "--cookie-jar",
    "-x",
    "--proxy",
    "--retry",
    "-T",
    "--upload-file",
    "-F",
    "--form",
    "--cacert",
    "--cert",
    "--key",
    "--unix-socket",
    "--resolve",
    "--limit-rate",
];
/// 这些选项不带值,直接忽略。
const IGNORED_FLAGS: &[&str] = &[
    "-s",
    "--silent",
    "-S",
    "--show-error",
    "-L",
    "--location",
    "-k",
    "--insecure",
    "-v",
    "--verbose",
    "-i",
    "--include",
    "-#",
    "--progress-bar",
    "--compressed",
    "-g",
    "--globoff",
    "-f",
    "--fail",
    "-N",
    "--no-buffer",
    "--http1.1",
    "--http2",
];
const BODY_OPTS: &[&str] = &[
    "-d",
    "--data",
    "--data-raw",
    "--data-binary",
    "--data-ascii",
    "--data-urlencode",
];

/// 解析一条 curl 命令。支持 bash / zsh 的写法,也兼容 Windows 下 `^` 续行。
pub fn parse_curl(cmd: &str) -> Result<RequestSpec, String> {
    // 按 shell 规则切分,引号里的空白不会被切开;什么都切不出来时退回按空白切分
    let shell_tokens: Vec<String> = shlex::Shlex::new(cmd.trim()).collect();
    let tokens: Vec<String> = if shell_tokens.is_empty() {
        cmd.split_whitespace().map(str::to_string).collect()
    } else {
        shell_tokens
    };
    let mut tokens: Vec<String> = tokens
        .into_iter()
        .map(|t| t.trim_start_matches('^').trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.first().map(String::as_str) == Some("curl") {
        tokens.remove(0);
    }

    let mut spec = RequestSpec {
        method: String::new(),
        url: String::new(),
        headers: vec![],
        body: None,
    };
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].clone();
        let value = || tokens.get(i + 1).cloned();
        let mut skip = 0;
        if tok == "-X" || tok == "--request" {
            spec.method = value().ok_or("-X 后面缺少方法")?.to_uppercase();
            skip = 1;
        } else if tok == "-H" || tok == "--header" {
            let h = value().ok_or("-H 后面缺少请求头")?;
            let (k, v) = h
                .split_once(':')
                .ok_or_else(|| format!("请求头格式不对: {h}"))?;
            spec.headers
                .push((k.trim().to_string(), v.trim().to_string()));
            skip = 1;
        } else if BODY_OPTS.contains(&tok.as_str()) || tok == "--json" {
            let b = value().ok_or(format!("{tok} 后面缺少内容"))?;
            spec.body = Some(match &spec.body {
                Some(prev) => format!("{prev}&{b}"),
                None => b,
            });
            if tok == "--json" {
                spec.headers
                    .push(("Content-Type".into(), "application/json".into()));
            }
            skip = 1;
        } else if tok == "-u" || tok == "--user" {
            let cred = value().ok_or("-u 后面缺少账号")?;
            spec.headers.push((
                "Authorization".into(),
                format!("Basic {}", base64(cred.as_bytes())),
            ));
            skip = 1;
        } else if tok == "-b" || tok == "--cookie" {
            spec.headers
                .push(("Cookie".into(), value().ok_or("-b 后面缺少 Cookie")?));
            skip = 1;
        } else if tok == "-A" || tok == "--user-agent" {
            spec.headers
                .push(("User-Agent".into(), value().ok_or("-A 后面缺少值")?));
            skip = 1;
        } else if tok == "-e" || tok == "--referer" {
            spec.headers
                .push(("Referer".into(), value().ok_or("-e 后面缺少值")?));
            skip = 1;
        } else if IGNORED_WITH_VALUE.contains(&tok.as_str()) {
            skip = 1;
        } else if IGNORED_FLAGS.contains(&tok.as_str())
            || tok.starts_with("--")
            || tok.starts_with('-') && tok.len() > 1
        {
            // 其余选项:不认识的一律忽略
        } else if spec.url.is_empty() {
            spec.url = tok;
        }
        i += skip + 1;
    }
    if spec.url.is_empty() {
        return Err("curl 命令里没有找到 URL".into());
    }
    if !(spec.url.starts_with("http://") || spec.url.starts_with("https://")) {
        return Err(format!("不是 http(s) 地址: {}", spec.url));
    }
    if spec.method.is_empty() {
        spec.method = if spec.body.is_some() { "POST" } else { "GET" }.into();
    }
    Ok(spec)
}

/// 标准的 Base64 编码(只用于 Basic 鉴权头)。
fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// 执行请求,把响应体流式写入 `out`。返回 HTTP 状态码;网络层面的失败才返回错误。
pub fn send(spec: &RequestSpec, follow: bool, timeout_s: u64, out: &Path) -> Result<u16, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(timeout_s))
        .redirect(if follow {
            reqwest::redirect::Policy::limited(10)
        } else {
            reqwest::redirect::Policy::none()
        })
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;
    let method = reqwest::Method::from_bytes(spec.method.as_bytes())
        .map_err(|_| format!("不认识的请求方法: {}", spec.method))?;
    let mut headers = HeaderMap::new();
    for (k, v) in &spec.headers {
        let name =
            HeaderName::from_bytes(k.as_bytes()).map_err(|_| format!("请求头名称无效: {k}"))?;
        let value = HeaderValue::from_str(v).map_err(|_| format!("请求头内容无效: {k}"))?;
        headers.insert(name, value);
    }
    let mut request = client.request(method, &spec.url).headers(headers);
    if let Some(body) = &spec.body {
        request = request.body(body.clone());
    }
    let mut response: Response = request.send().map_err(|e| format!("请求失败: {e}"))?;
    let status = response.status().as_u16();
    let mut writer = std::io::BufWriter::with_capacity(
        1 << 20,
        std::fs::File::create(out).map_err(|e| format!("无法写入临时文件: {e}"))?,
    );
    response
        .copy_to(&mut writer)
        .map_err(|e| format!("读取响应失败: {e}"))?;
    writer.flush().map_err(|e| e.to_string())?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_get_and_post() {
        let get = parse_curl("curl 'https://a.example/x?y=1' -s").unwrap();
        assert_eq!(
            (get.method.as_str(), get.url.as_str()),
            ("GET", "https://a.example/x?y=1")
        );
        let post = parse_curl(r#"curl -X POST 'https://a.example/x' -H 'Content-Type: application/json' -H 'A-B: c' --data-raw '{"a":1}'"#).unwrap();
        assert_eq!(post.method, "POST");
        assert_eq!(
            post.headers,
            vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("A-B".into(), "c".into())
            ]
        );
        assert_eq!(post.body.as_deref(), Some(r#"{"a":1}"#));
    }

    #[test]
    fn infers_post_from_body_and_handles_windows_continuation() {
        let spec = parse_curl(
            "curl ^\n  -u me:pw ^\n  -b \"sid=1\" ^\n  -d 'a=1' ^\n  \"https://a.example/p\"",
        )
        .unwrap();
        assert_eq!(spec.method, "POST");
        assert_eq!(spec.url, "https://a.example/p");
        assert_eq!(spec.headers[0].0, "Authorization");
        assert_eq!(spec.headers[1], ("Cookie".to_string(), "sid=1".to_string()));
        assert_eq!(base64(b"me:pw"), "bWU6cHc=");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_curl("curl -s").is_err());
        assert!(parse_curl("curl ftp://a.example").is_err());
        assert!(parse_curl("curl -X").is_err());
    }
}
