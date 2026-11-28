//! 扫描错误类型。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

/// 错误原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// 遇到不该出现的字节,或输入提前结束。
    UnexpectedByte,
    /// 字符串没有闭合。
    UnterminatedString,
    /// 字符串里出现非法转义,例如 `\x`。
    InvalidEscape,
    /// 字符串里出现未转义的控制字符(如换行、制表符)。
    RawControlChar,
    /// 输入不是合法的 UTF-8。
    InvalidUtf8,
    /// 数字不符合 JSON 语法,例如前导零、`1.`。
    InvalidNumber,
    /// `true` / `false` / `null` 拼写不完整。
    InvalidLiteral,
    /// 嵌套深度超过上限。
    DepthLimit,
    /// 顶层值之后还有多余内容。
    TrailingBytes,
}

/// 扫描错误,带出错位置(字节偏移)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanError {
    /// 出错位置在原文中的字节偏移。
    pub offset: usize,
    /// 错误原因。
    pub reason: Reason,
}

impl ScanError {
    pub(crate) fn new(offset: usize, reason: Reason) -> Self {
        Self { offset, reason }
    }
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self.reason {
            Reason::UnexpectedByte => "遇到意外字符或输入提前结束",
            Reason::UnterminatedString => "字符串没有闭合",
            Reason::InvalidEscape => "字符串里存在非法转义",
            Reason::RawControlChar => "字符串里存在未转义的控制字符",
            Reason::InvalidUtf8 => "输入不是合法的 UTF-8",
            Reason::InvalidNumber => "数字格式不正确",
            Reason::InvalidLiteral => "字面量拼写不完整",
            Reason::DepthLimit => "嵌套深度超过上限",
            Reason::TrailingBytes => "JSON 之后还有多余内容",
        };
        write!(f, "{}(第 {} 字节)", msg, self.offset)
    }
}

impl std::error::Error for ScanError {}
