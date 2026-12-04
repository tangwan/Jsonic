//! Jsonic 桌面应用入口与 IPC 命令。
//!
//! 界面在前端(`src/`),这里只提供数据:原文始终以内存映射的方式留在 Rust 这边,
//! 前端每次只拿到一页子项(每页 200 行),格式化和搜索的结果也不整块回传。
//!
//! 命令行:`jsonic <文件路径> [--scan]`。启动即打开指定文件;带 `--scan` 时再把整个文件校验一遍
//! 并发出事件,用于自动化测量内存。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jsonic_core::{
    child_starts, format_write, locate, member, search, skip_value, skip_ws, unescape_layers,
    validate, ChildStart, SearchOptions,
};
use jsonic_net::{parse_curl, send, RequestSpec};
use memmap2::Mmap;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

/// 一页的子项数。
const PAGE: usize = 200;
/// 标量预览最多读多少字节。
const PREVIEW_BYTES: usize = 160;
/// 搜索最多收集多少个命中位置。
const MAX_HITS: usize = 10_000;
/// 格式化结果不超过这个大小才进剪贴板,更大的只落文件。
const CLIPBOARD_LIMIT: u64 = 50 << 20;
/// HTTP 超时秒数。
const HTTP_TIMEOUT_S: u64 = 30;

/// 已打开的文档:编号 → 内存映射。原文只在映射里,堆上没有拷贝。
#[derive(Default)]
struct Docs {
    next_id: u32,
    maps: HashMap<u32, Mmap>,
}

/// 树里的一行。只带起点;容器不读内容,标量只读开头一小段。
#[derive(Clone, Serialize)]
struct Row {
    index: usize,
    /// 对象成员的 key;数组元素为空。
    key: Option<String>,
    kind: &'static str,
    /// 值在原文中的字节偏移。
    start: usize,
    preview: String,
}

#[derive(Serialize)]
struct Page {
    rows: Vec<Row>,
    /// 这个容器后面还有没有子项。
    more: bool,
}

#[derive(Clone, Serialize)]
struct Doc {
    id: u32,
    label: String,
    bytes: u64,
    root_kind: &'static str,
    /// 首屏展示的容器的字节偏移(通常是 `data.list`)。
    container: usize,
    rows: Vec<Row>,
    /// 取第一页时发现的语法错误。
    error: Option<String>,
    unescape_layers: usize,
    status: Option<u16>,
    elapsed_ms: f64,
}

fn ms(d: std::time::Duration) -> f64 {
    // 耗时只报到整数毫秒
    (d.as_secs_f64() * 1000.0).round()
}

fn kind_name(src: &[u8], at: usize) -> &'static str {
    match src.get(at) {
        Some(b'{') => "object",
        Some(b'[') => "array",
        Some(b'"') => "string",
        Some(b't') | Some(b'f') => "bool",
        Some(b'n') => "null",
        Some(_) => "number",
        None => "empty",
    }
}

fn row_of(src: &[u8], index: usize, child: ChildStart) -> Row {
    let key = child.key.map(|(s, e)| {
        String::from_utf8_lossy(&src[s + 1..e.saturating_sub(1)])
            .chars()
            .take(80)
            .collect()
    });
    let preview = match src.get(child.start) {
        Some(b'{') => "{…}".to_string(),
        Some(b'[') => "[…]".to_string(),
        _ => {
            // 预览不能越过这个值自己的结尾,否则会把后面的兄弟项也带出来
            let value_end = skip_value(src, child.start).unwrap_or(child.start);
            let end = value_end.min(child.start + PREVIEW_BYTES).min(src.len());
            String::from_utf8_lossy(&src[child.start..end]).into_owned()
        }
    };
    Row {
        index,
        key,
        kind: kind_name(src, child.start),
        start: child.start,
        preview,
    }
}

/// 从 `container` 处的容器取第 `page_index` 页子项。
fn page(src: &[u8], container: usize, page_index: usize) -> Result<Page, String> {
    let mut rows = Vec::new();
    let mut more = false;
    let children = child_starts(src, container).map_err(|e| e.to_string())?;
    for (i, child) in children.skip(page_index * PAGE).take(PAGE + 1).enumerate() {
        if i == PAGE {
            more = true;
            break;
        }
        rows.push(row_of(
            src,
            page_index * PAGE + i,
            child.map_err(|e| e.to_string())?,
        ));
    }
    Ok(Page { rows, more })
}

/// 登记一份映射并取出第一页。首屏只读文件开头的一小段。
fn add(
    docs: &mut Docs,
    mmap: Mmap,
    label: String,
    status: Option<u16>,
    unescape_layers: usize,
    elapsed_ms: f64,
) -> Doc {
    let id = docs.next_id;
    docs.next_id += 1;
    docs.maps.insert(id, mmap);
    let t = Instant::now();
    let src: &[u8] = &docs.maps[&id];
    let root = skip_ws(src, 0);
    // 常见接口响应的形状是 {"data":{"list":[...]}};不是这个形状就展示根
    let list = if src.get(root) == Some(&b'{') {
        member(src, root, "data")
            .ok()
            .flatten()
            .and_then(|d| member(src, d, "list").ok().flatten())
    } else {
        None
    };
    let container = list
        .filter(|&p| matches!(src.get(p), Some(b'{') | Some(b'[')))
        .unwrap_or(root);
    let (rows, error) = match page(src, container, 0) {
        Ok(p) => (p.rows, None),
        Err(e) => (vec![], Some(e)),
    };
    Doc {
        id,
        label,
        bytes: src.len() as u64,
        root_kind: kind_name(src, root),
        container,
        rows,
        error,
        unescape_layers,
        status,
        elapsed_ms: (elapsed_ms + ms(t.elapsed())).round(),
    }
}

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("无法确定缓存目录: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建缓存目录: {e}"))?;
    Ok(dir)
}

/// 把一份内容写进缓存文件再映射:粘贴内容和网络响应都走这里,之后与打开文件完全一样。
fn map_bytes(
    app: &AppHandle,
    docs: &mut Docs,
    bytes: &[u8],
    label: String,
    status: Option<u16>,
    elapsed_ms: f64,
) -> Result<Doc, String> {
    let id = docs.next_id;
    let path = cache_dir(app)?.join(format!("doc-{id}.json"));
    std::fs::write(&path, bytes).map_err(|e| format!("无法写入临时文件: {e}"))?;
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let mmap = unsafe { Mmap::map(&file) }.map_err(|e| format!("无法映射临时文件: {e}"))?;
    Ok(add(docs, mmap, label, status, 0, elapsed_ms))
}

// ---------------------------------------------------------------------------
// IPC 命令
// ---------------------------------------------------------------------------

#[tauri::command]
fn open_path(docs: State<'_, Mutex<Docs>>, path: String) -> Result<Doc, String> {
    let file = std::fs::File::open(&path).map_err(|e| format!("无法打开 {}: {e}", path))?;
    let mmap = unsafe { Mmap::map(&file) }.map_err(|e| format!("无法映射 {}: {e}", path))?;
    let label = Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(path);
    let mut docs = docs.lock().unwrap();
    Ok(add(&mut docs, mmap, label, None, 0, 0.0))
}

/// 打开粘贴的文本。整体是「被当成字符串包起来的 JSON」时自动去转义(最多 5 层)。
#[tauri::command]
fn open_text(
    app: AppHandle,
    docs: State<'_, Mutex<Docs>>,
    text: String,
    label: String,
) -> Result<Doc, String> {
    let mut docs = docs.lock().unwrap();
    let (bytes, layers) = unescape_layers(text.as_bytes());
    map_bytes(&app, &mut docs, &bytes, label, None, 0.0).map(|mut d| {
        d.unescape_layers = layers;
        d
    })
}

/// 只去转义、不打开文档:把去掉转义后的文本原样还给界面。输入不是「被当成字符串包起来的 JSON」时报错。
#[tauri::command]
fn unescape_text(text: String) -> Result<Value, String> {
    let (bytes, layers) = unescape_layers(text.as_bytes());
    if layers == 0 {
        return Err("输入区的内容不是带转义的 JSON 字符串".into());
    }
    let text = String::from_utf8(bytes.into_owned())
        .map_err(|_| "去转义后的内容不是合法的 UTF-8".to_string())?;
    Ok(serde_json::json!({ "text": text, "layers": layers }))
}

/// 发送请求(GET 或 curl),响应体边下载边写入临时文件。
#[tauri::command]
fn open_request(
    app: AppHandle,
    docs: State<'_, Mutex<Docs>>,
    spec: RequestSpec,
    follow: bool,
    label: String,
) -> Result<Doc, String> {
    let mut docs = docs.lock().unwrap();
    let id = docs.next_id;
    let path = cache_dir(&app)?.join(format!("doc-{id}.json"));
    let t = Instant::now();
    let status = send(&spec, follow, HTTP_TIMEOUT_S, &path)?;
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let mmap = unsafe { Mmap::map(&file) }.map_err(|e| format!("无法映射响应: {e}"))?;
    let doc = add(&mut docs, mmap, label, Some(status), 0, ms(t.elapsed()));
    match doc.status {
        Some(200..=299) => Ok(doc),
        Some(s) => Err(format!("HTTP {s}:{}", doc.error.unwrap_or_default())),
        None => Ok(doc),
    }
}

#[tauri::command]
fn parse_curl_cmd(text: String) -> Result<RequestSpec, String> {
    parse_curl(&text)
}

#[tauri::command]
fn doc_rows(
    docs: State<'_, Mutex<Docs>>,
    id: u32,
    container: usize,
    page_index: usize,
) -> Result<Page, String> {
    let docs = docs.lock().unwrap();
    let mmap = docs.maps.get(&id).ok_or("文档已关闭")?;
    page(mmap, container, page_index)
}

#[tauri::command]
fn doc_search(
    docs: State<'_, Mutex<Docs>>,
    id: u32,
    query: String,
    regex: bool,
    ignore_case: bool,
) -> Result<Value, String> {
    let docs = docs.lock().unwrap();
    let mmap = docs.maps.get(&id).ok_or("文档已关闭")?;
    let t = Instant::now();
    let result = search(
        mmap,
        &query,
        &SearchOptions {
            regex,
            ignore_case,
            max_hits: MAX_HITS,
        },
    )?;
    Ok(serde_json::json!({
        "offsets": result.offsets,
        "truncated": result.truncated,
        "elapsed_ms": ms(t.elapsed()),
    }))
}

/// 某个字节偏移落在哪条路径上,用于把搜索命中定位到树里的那一行。
#[tauri::command]
fn doc_locate(
    docs: State<'_, Mutex<Docs>>,
    id: u32,
    container: usize,
    offset: usize,
) -> Result<Vec<Loc>, String> {
    let docs = docs.lock().unwrap();
    let mmap = docs.maps.get(&id).ok_or("文档已关闭")?;
    Ok(locate(mmap, container, offset)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| Loc {
            container: s.container,
            index: s.index,
            start: s.start,
        })
        .collect())
}

/// 定位结果里的一步:偏移量落在 `container` 的第 `index` 个子项里,那个子项从 `start` 开始。
#[derive(Serialize)]
struct Loc {
    container: usize,
    index: usize,
    start: usize,
}

/// 格式化(或压缩成单行)后写入临时文件;不超过 50MB 时同时放进剪贴板。
#[tauri::command]
fn doc_format(
    app: AppHandle,
    docs: State<'_, Mutex<Docs>>,
    id: u32,
    indent: String,
    compact: bool,
    copy: bool,
) -> Result<Value, String> {
    let docs = docs.lock().unwrap();
    let mmap = docs.maps.get(&id).ok_or("文档已关闭")?;
    let indent: &[u8] = match indent.as_str() {
        "tab" => b"\t",
        "4" => b"    ",
        _ => b"  ",
    };
    let path = cache_dir(&app)?.join(format!("formatted-{id}.json"));
    let t = Instant::now();
    let write = || -> std::io::Result<()> {
        let mut w = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&path)?);
        format_write(mmap, indent, compact, &mut w).map_err(std::io::Error::other)?;
        w.flush()
    };
    if let Err(e) = write() {
        std::fs::remove_file(&path).ok();
        return Err(format!("格式化失败: {e}"));
    }
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    let mut f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    // 压缩视图只回传开头一小段作预览,完整内容在文件里
    let mut head = vec![0u8; 64 << 10];
    let n = f.read(&mut head).map_err(|e| e.to_string())?;
    let preview = String::from_utf8_lossy(&head[..n]).into_owned();
    // 「压缩」只要预览,不进剪贴板;「复制」才写剪贴板
    let copied = if copy && size <= CLIPBOARD_LIMIT {
        let mut text = String::new();
        std::fs::File::open(&path)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        app.clipboard()
            .write_text(text)
            .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        true
    } else {
        false
    };
    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "size": size,
        "copied": copied,
        "preview": preview,
        "elapsed_ms": ms(t.elapsed()),
    }))
}

/// 复制单个节点:从 `start` 到这个值结束,格式化后写进剪贴板。不管节点折叠与否,复制的都是完整内容。
#[tauri::command]
fn copy_node(
    app: AppHandle,
    docs: State<'_, Mutex<Docs>>,
    id: u32,
    start: usize,
) -> Result<Value, String> {
    let docs = docs.lock().unwrap();
    let mmap = docs.maps.get(&id).ok_or("文档已关闭")?;
    let end = skip_value(mmap, start).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    format_write(&mmap[start..end], b"  ", false, &mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > CLIPBOARD_LIMIT {
        return Err(format!(
            "这个节点格式化后有 {} 字节,超过 50MB 上限",
            out.len()
        ));
    }
    let text = String::from_utf8(out).map_err(|_| "节点内容不是合法的 UTF-8".to_string())?;
    app.clipboard()
        .write_text(text)
        .map_err(|e| format!("写入剪贴板失败: {e}"))?;
    Ok(serde_json::json!({ "size": end - start }))
}

/// 项目主页,「关于」里的 GitHub 图标点开的就是它。
const HOME: &str = "https://github.com/tangwan/Jsonic";
/// 最新 release 页面。GitHub 会把它转到当前最新的那一条。
const RELEASE: &str = "https://github.com/tangwan/Jsonic/releases/latest";

/// 用系统默认浏览器打开地址。
/// Windows 的 `start` 第一个带引号的参数会被当成窗口标题,所以先给一个空的;
/// Linux 上用 `spawn` 非阻塞启动,避免 `xdg-open` 阻塞主线程,并在 AppImage 环境下移除
/// 注入的 `LD_LIBRARY_PATH`,防止系统浏览器加载到不兼容的动态库。
fn open_in_browser(url: &str) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(url);
        if std::env::var_os("APPIMAGE").is_some() {
            cmd.env_remove("LD_LIBRARY_PATH");
        }
        cmd.spawn().map_err(|e| format!("无法打开浏览器: {e}"))?;
        return Ok(());
    }
    let (program, prefix): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("cmd", &["/C", "start", ""])
    } else {
        ("open", &[])
    };
    let status = std::process::Command::new(program)
        .args(prefix)
        .arg(url)
        .status()
        .map_err(|e| format!("无法打开浏览器: {e}"))?;
    if !status.success() {
        return Err("无法打开浏览器".into());
    }
    Ok(())
}

/// 应用版本号。
#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 用系统浏览器打开项目主页。
#[tauri::command]
fn open_home() -> Result<(), String> {
    open_in_browser(HOME)
}

/// 用系统浏览器打开 GitHub 最新 release 页面。
#[tauri::command]
fn open_release() -> Result<(), String> {
    open_in_browser(RELEASE)
}

/// 把前端报的错追加到日志文件,窗口空白时用来定位原因.
#[tauri::command]
fn log_error(app: AppHandle, message: String) {
    let line = format!("[{}] {}\n", chrono_now(), message);
    if let Ok(dir) = cache_dir(&app) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("errors.log"))
        {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

/// 当前时间的简单格式化,不为此引入时间库。
fn chrono_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", secs)
}

/// 启动时通过命令行参数打开的文档,等前端加载完来取(只能取一次)。
#[derive(Default)]
struct Startup(Mutex<Option<Doc>>);

#[tauri::command]
fn take_startup_document(startup: State<'_, Startup>) -> Option<Doc> {
    startup.0.lock().unwrap().take()
}

#[tauri::command]
fn close_document(docs: State<'_, Mutex<Docs>>, id: u32) {
    docs.lock().unwrap().maps.remove(&id);
}

/// 读取配置文件(分组与请求、设置)。文件不存在或损坏时返回 `None`。
#[tauri::command]
fn store_load(app: AppHandle, name: String) -> Option<Value> {
    let path = cache_dir(&app).ok()?.join(format!("{name}.json"));
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// 写入配置文件:先写临时文件再改名,避免写到一半留下坏文件。
#[tauri::command]
fn store_save(app: AppHandle, name: String, value: Value) -> Result<(), String> {
    let dir = cache_dir(&app)?;
    let path = dir.join(format!("{name}.json"));
    let tmp = dir.join(format!("{name}.json.tmp"));
    std::fs::write(&tmp, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// macOS 原生菜单:接管 ⌘N(新建标签)和 ⌘W(关闭当前标签),避免默认菜单拦截 ⌘W 直接关窗,
/// 同时保留标准编辑菜单(复制/粘贴/撤销/全选等)使输入框快捷键正常工作。
#[cfg(target_os = "macos")]
fn build_macos_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
    let app_menu = SubmenuBuilder::new(app, app.package_info().name.clone())
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let new_tab = MenuItemBuilder::with_id("tab-new", "New Tab")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;
    let close_tab = MenuItemBuilder::with_id("tab-close", "Close Tab")
        .accelerator("CmdOrCtrl+W")
        .build(app)?;
    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&new_tab)
        .item(&close_tab)
        .build()?;
    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .item(&PredefinedMenuItem::maximize(app, None)?)
        .separator()
        .fullscreen()
        .build()?;
    Menu::with_items(app, &[&app_menu, &file_menu, &edit_menu, &window_menu])
}

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        // 记住上次的窗口大小和位置:关闭时保存,下次启动时恢复。
        // 必须注册在这里而不是 setup 里:主窗口在 setup 执行之前就已创建,
        // 放在 setup 里插件就收不到「窗口已就绪」,退出时什么都存不下来
        .plugin(tauri_plugin_window_state::Builder::default().build());

    #[cfg(target_os = "macos")]
    let builder = builder.menu(build_macos_menu).on_menu_event(|app, event| {
        use tauri::Emitter;
        let action = match event.id().as_ref() {
            "tab-new" => "new",
            "tab-close" => "close",
            _ => return,
        };
        let _ = app.emit("tab-action", action);
    });

    builder
        .manage(Mutex::new(Docs {
            next_id: 1,
            maps: HashMap::new(),
        }))
        .manage(Startup(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            open_path,
            open_text,
            unescape_text,
            open_request,
            parse_curl_cmd,
            doc_rows,
            doc_search,
            doc_locate,
            doc_format,
            copy_node,
            open_home,
            open_release,
            app_version,
            close_document,
            store_load,
            store_save,
            log_error,
            take_startup_document,
        ])
        .setup(|app| {
            // 命令行参数:启动即打开指定文件。结果先存起来,等前端加载完再来取——
            // 这时窗口还没加载完,用事件发过去会丢
            let args: Vec<String> = std::env::args().skip(1).collect();
            let Some(path) = args.first().filter(|a| !a.starts_with("--")).cloned() else {
                return Ok(());
            };
            let file = std::fs::File::open(&path)?;
            let mmap = unsafe { Mmap::map(&file)? };
            let label = Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(path);
            let docs = app.state::<Mutex<Docs>>();
            let info = add(&mut docs.lock().unwrap(), mmap, label, None, 0, 0.0);
            // 带 --scan 时把整个文件校验一遍,用于自动化测量内存
            if args.iter().any(|a| a == "--scan") {
                validate(&docs.lock().unwrap().maps[&info.id]).map_err(|e| e.to_string())?;
            }
            *app.state::<Startup>().0.lock().unwrap() = Some(info);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Jsonic 启动失败");
}
