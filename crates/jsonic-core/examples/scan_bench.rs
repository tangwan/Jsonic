//! M0 预研基准:量出只读扫描器在内存映射文件上的吞吐量、首屏耗时、内存占用,
//! 以及后台低优先级线程对前台的影响。
//!
//! 用法:`cargo run --release -p jsonic-core --example scan_bench -- [--lowpri] <JSON 文件>...`
//! 每个文件输出一行 JSON;带 `--lowpri` 时,最后针对最大的文件做一次「后台扫描时前台是否卡顿」的实验。
//! 样本文件用 `gen_samples` 生成。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use jsonic_core::{child_starts, children, format_write, member, skip_ws, validate};
use memmap2::Mmap;
use serde_json::{json, Value};
use std::io::Write;
use std::time::{Duration, Instant};

const MB: f64 = 1024.0 * 1024.0;
const PAGE: usize = 200;

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 100.0).round() / 100.0
}

fn gbps(bytes: usize, d: Duration) -> f64 {
    (bytes as f64 / MB / 1024.0 / d.as_secs_f64() * 100.0).round() / 100.0
}

fn mb(bytes: f64) -> f64 {
    (bytes / MB * 10.0).round() / 10.0
}

/// 解析 `848 KB`、`12.3 MB` 这样的尺寸;没有单位时按字节算。
#[cfg(target_os = "macos")]
fn parse_size(text: &str) -> f64 {
    let mut parts = text.trim().split(' ');
    let n: f64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    n * match parts.next() {
        Some("KB") => 1024.0,
        Some("MB") => MB,
        Some("GB") => MB * 1024.0,
        _ => 1.0,
    }
}

/// 当前进程的物理内存足迹(字节)和常驻内存(字节)。
/// 前者基本等于「真正占着的内存」,后者包含映射进来的文件页。
#[cfg(target_os = "macos")]
fn memory() -> (f64, f64) {
    let pid = std::process::id().to_string();
    let foot = std::process::Command::new("/usr/bin/footprint")
        .args(["-p", &pid])
        .output()
        .expect("无法运行 footprint");
    let foot = String::from_utf8_lossy(&foot.stdout);
    let footprint = foot
        .lines()
        .find_map(|l| l.split_once("Footprint:"))
        .map(|(_, size)| parse_size(size))
        .unwrap_or(0.0);
    // ps 的 rss 单位是 KB
    let ps = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .expect("无法运行 ps");
    let rss = parse_size(&String::from_utf8_lossy(&ps.stdout)) * 1024.0;
    (footprint, rss)
}

/// 非 macOS 平台退回 getrusage 的峰值常驻内存,两个数相同,仅作参考。
#[cfg(not(target_os = "macos"))]
fn memory() -> (f64, f64) {
    let mut ru = unsafe { std::mem::zeroed::<libc::rusage>() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    // Linux 上 ru_maxrss 单位是 KB,Windows 上的 libc 不提供 getrusage,这里不会编译
    let peak = ru.ru_maxrss as f64 * 1024.0;
    (peak, peak)
}

/// 找到文档里「最大的那个容器」:样本和常见接口响应都是 `{"data":{"list":[...]}}` 的形状,
/// 不是这个形状就把根当作它。全程只看起点,所以代价与文件大小无关。
fn biggest_container(src: &[u8]) -> usize {
    let root = skip_ws(src, 0);
    if src.get(root) == Some(&b'{') {
        member(src, root, "data")
            .ok()
            .flatten()
            .and_then(|d| member(src, d, "list").ok().flatten())
            .unwrap_or(root)
    } else {
        root
    }
}

/// 模拟「打开文件到首屏」:映射之后沿 `data` → `list` 走到大数组,取第一页子项(只要起点)。
/// 返回(子项数, 为此扫描的字节数)。
fn first_page(src: &[u8]) -> Result<(usize, usize), String> {
    let list = biggest_container(src);
    let mut pos = list;
    let mut n = 0;
    for c in child_starts(src, list).map_err(|e| e.to_string())? {
        pos = c.map_err(|e| e.to_string())?.start;
        n += 1;
        if n == PAGE {
            break;
        }
    }
    Ok((n, pos.saturating_sub(list)))
}

/// 把最大容器的直接子项完整枚举一遍(每个子项都扫到结束),返回个数。
fn count_children(src: &[u8]) -> usize {
    let mut n = 0usize;
    for c in children(src, biggest_container(src)).expect("子项枚举失败") {
        c.expect("子项扫描出错");
        n += 1;
    }
    n
}

/// 把整个文档流式格式化后写到临时文件,返回(耗时, 输出字节数)。
fn format_to_file(src: &[u8], compact: bool) -> (Duration, usize) {
    let path = std::env::temp_dir().join(format!("jsonic_bench_{}.out", std::process::id()));
    let t = Instant::now();
    let mut w = std::io::BufWriter::with_capacity(
        1 << 20,
        std::fs::File::create(&path).expect("无法创建输出文件"),
    );
    format_write(src, b"  ", compact, &mut w).expect("格式化失败");
    w.flush().expect("写出失败");
    let elapsed = t.elapsed();
    let size = std::fs::metadata(&path).expect("无法读取输出大小").len() as usize;
    std::fs::remove_file(&path).ok();
    (elapsed, size)
}

fn bench_file(path: &str) -> Value {
    let name = path.rsplit('/').next().unwrap_or(path);
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("无法打开 {path}: {e}"));
    let len = file.metadata().expect("无法读取文件信息").len() as usize;

    let t = Instant::now();
    let mmap = unsafe { Mmap::map(&file).expect("无法映射文件") };
    let t_mmap = t.elapsed();
    let src: &[u8] = &mmap;

    let (foot0, rss0) = memory();
    // 首屏:此刻文件页一个都还没碰过,是真正的冷状态
    let t = Instant::now();
    let (n_first, bytes_first) = first_page(src).unwrap_or_else(|e| panic!("{name} 首屏失败: {e}"));
    let t_first = t.elapsed();
    let (foot1, rss1) = memory();

    // 整体校验跑三遍:第一遍是这个映射里第一次通读整个文件(每一页都要缺页调入),后两遍是热态
    let mut validate_ms = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        validate(src).unwrap_or_else(|e| panic!("{name} 校验失败: {e}"));
        validate_ms.push(ms(t.elapsed()));
    }
    let (foot2, rss2) = memory();

    // 全量子项枚举跑两遍,都是热态
    let mut children_ms = Vec::new();
    let mut n_children = 0;
    for _ in 0..2 {
        let t = Instant::now();
        n_children = count_children(src);
        children_ms.push(ms(t.elapsed()));
    }
    let (foot3, rss3) = memory();

    let (t_pretty, pretty_len) = format_to_file(src, false);
    let (t_compact, compact_len) = format_to_file(src, true);
    let (foot4, rss4) = memory();

    let warm_gbps = |times: &[f64]| {
        gbps(
            len,
            Duration::from_secs_f64(times[times.len() - 1] / 1000.0),
        )
    };
    json!({
        "file": name,
        "size_mb": mb(len as f64),
        "mmap_ms": ms(t_mmap),
        "first_page_ms": ms(t_first),
        "first_page_children": n_first,
        "first_page_bytes_scanned": bytes_first,
        "validate_ms": validate_ms,
        "validate_gbps_warm": warm_gbps(&validate_ms),
        "children_total": n_children,
        "children_ms": children_ms,
        "children_gbps_warm": warm_gbps(&children_ms),
        "pretty_ms": ms(t_pretty),
        "pretty_gbps": gbps(len, t_pretty),
        "pretty_out_mb": mb(pretty_len as f64),
        "compact_ms": ms(t_compact),
        "compact_gbps": gbps(len, t_compact),
        "compact_out_mb": mb(compact_len as f64),
        "footprint_mb": {
            "start": mb(foot0),
            "after_first_page": mb(foot1),
            "after_validate": mb(foot2),
            "after_children": mb(foot3),
            "end": mb(foot4),
        },
        "rss_mb": {
            "start": mb(rss0),
            "after_first_page": mb(rss1),
            "after_validate": mb(rss2),
            "after_children": mb(rss3),
            "end": mb(rss4),
        },
    })
}

/// 后台线程执行 `work`(它返回自己的耗时)的同时,前台线程每 1ms 醒一次,
/// 记录每次「晚醒」了多少毫秒。最多观察 `cap` 这么久,保证不同模式的采样时长可比。
fn foreground_jitter(
    work: impl FnOnce() -> (Duration, usize) + Send,
    cap: Duration,
) -> (Value, Duration, usize) {
    std::thread::scope(|scope| {
        let handle = scope.spawn(work);
        let mut lateness = Vec::new();
        let start = Instant::now();
        while !handle.is_finished() && start.elapsed() < cap {
            let t = Instant::now();
            std::thread::sleep(Duration::from_millis(1));
            lateness.push(ms(t.elapsed()) - 1.0);
        }
        let observed = start.elapsed();
        let (per_pass, passes) = handle.join().unwrap();
        lateness.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let round = |x: f64| (x * 100.0).round() / 100.0;
        // 已排序,按分位数取值
        let at = |q: usize| round(lateness[(lateness.len().saturating_sub(1)) * q / 100]);
        let jitter = json!({
            "observed_ms": ms(observed),
            "samples": lateness.len(),
            "jitter_p50_ms": at(50),
            "jitter_p99_ms": at(99),
            "jitter_max_ms": round(*lateness.last().unwrap_or(&0.0)),
        });
        (jitter, per_pass, passes)
    })
}

/// 每种模式都观察这么久,三个模式的采样窗口一样长,抖动才可比。
const OBSERVE_CAP: Duration = Duration::from_secs(8);

/// 后台线程扫描的同时前台是否卡顿。三种模式交替各跑 3 轮,每轮都观察满 `OBSERVE_CAP`:
/// - `idle`:没有任何后台工作,作为这台机器「前台定时器本身的抖动」的基线;
/// - `normal`:后台线程用普通优先级,全速扫描,一遍接一遍;
/// - `background`:后台线程先降为系统「后台」优先级再扫描,一遍接一遍。
fn low_priority_experiment(path: &str) -> Value {
    let file = std::fs::File::open(path).expect("无法打开文件");
    let mmap = unsafe { Mmap::map(&file).expect("无法映射文件") };
    let src: &[u8] = &mmap;
    let modes: [(&str, u8); 3] = [("idle", 0), ("normal", 1), ("background", 2)];
    let mut runs = Vec::new();
    for rep in 0..3 {
        for (name, kind) in modes {
            let (jitter, per_pass, passes) = foreground_jitter(
                || {
                    if kind == 2 {
                        set_background_priority();
                    }
                    let start = Instant::now();
                    let mut passes = 0usize;
                    // 一直跑到观察时限;最后那一遍可能没跑完就被扣掉,所以至少要跑两遍
                    while start.elapsed() < OBSERVE_CAP || passes < 2 {
                        match kind {
                            0 => std::thread::sleep(Duration::from_millis(1)),
                            _ => validate(src).expect("校验失败"),
                        }
                        passes += 1;
                    }
                    (start.elapsed() / ((passes - 1) as u32), passes)
                },
                OBSERVE_CAP,
            );
            runs.push(json!({
                "rep": rep,
                "mode": name,
                "scan_ms_per_pass": ms(per_pass),
                "passes": passes,
                "jitter": jitter,
            }));
        }
    }
    json!({
        "experiment": "foreground_jitter_during_background_scan",
        "file": path.rsplit('/').next().unwrap_or(path),
        "observe_cap_s": OBSERVE_CAP.as_secs(),
        "runs": runs,
    })
}

/// 把当前线程降为系统「后台」优先级。macOS 上见 sys/resource.h 里的 PRIO_DARWIN_THREAD / PRIO_DARWIN_BG。
#[cfg(target_os = "macos")]
fn set_background_priority() {
    const PRIO_DARWIN_THREAD: libc::c_int = 3;
    const PRIO_DARWIN_BG: libc::c_int = 0x1000;
    unsafe {
        libc::setpriority(PRIO_DARWIN_THREAD, 0, PRIO_DARWIN_BG);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_background_priority() {}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lowpri = args.iter().any(|a| a == "--lowpri");
    let files: Vec<&String> = args.iter().filter(|a| *a != "--lowpri").collect();
    assert!(
        !files.is_empty(),
        "用法:scan_bench [--lowpri] <JSON 文件>..."
    );

    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for path in &files {
        writeln!(out, "{}", bench_file(path)).unwrap();
    }
    if lowpri {
        // 实验用「不超过 250MB 的最大文件」:后台优先级模式下扫描会慢很多,太大的文件要等太久
        let biggest = files
            .iter()
            .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .unwrap();
        let small_enough = files
            .iter()
            .filter(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) <= 250 * 1024 * 1024)
            .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        writeln!(
            out,
            "{}",
            low_priority_experiment(small_enough.unwrap_or(biggest))
        )
        .unwrap();
    }
}
