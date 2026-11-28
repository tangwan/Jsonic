//! Jsonic 核心库:只读 JSON 结构扫描、按需分页索引、流式格式化与搜索。
//!
//! 设计原则(见 design/tech-plan.md 第 3 节):
//! - 只读:所有函数都作用于 `&[u8]`,不要求可变缓冲区,可以直接用于内存映射的文件;
//! - 可从任意位置开始:扫描多少算多少,不需要先处理整个输入;
//! - 只记录位置:数值和字符串一律存字节区间,不复制、不转换,格式化时原样输出;
//! - 不递归:容器嵌套用显式状态实现,深度再大也不会栈溢出。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

mod error;
mod format;
mod scanner;
mod search;
mod unescape;

pub use error::{Reason, ScanError};
pub use format::{format_write, FmtError};
pub use scanner::{
    child_starts, children, locate, member, skip_value, skip_ws, validate, Child, ChildStart, Kind,
    Step,
};
pub use search::{search, SearchOptions, SearchResult};
pub use unescape::unescape_layers;
