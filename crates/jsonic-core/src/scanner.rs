//! 只读 JSON 结构扫描器。
//!
//! 整个模块只有一套状态机,`skip_value`(跳过一个值)和 `children`(列出容器的直接子项)
//! 都建立在它之上,所以两者的语法判断完全一致。
//!
//! @author tangwan
//! @version v0.1
//! created on 2026-11-28

use crate::error::{Reason, ScanError};
use memchr::memchr2;

/// 嵌套深度上限。迭代实现,不会栈溢出;上限只是用来挡住恶意构造的输入。
pub const MAX_DEPTH: usize = 100_000;

/// 值的类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
}

/// 容器的一个直接子项。只记录它在原文中的位置,不持有内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// 对象成员的 key 区间 `[start, end)`,包含两侧引号;数组元素为 `None`。
    pub key: Option<(usize, usize)>,
    /// 值的区间 `[start, end)`。
    pub start: usize,
    /// 值的区间 `[start, end)` 的结束位置(不含)。
    pub end: usize,
    pub kind: Kind,
}

/// 容器的一个直接子项的「起点」。`child_starts` 在子容器刚打开、内容一个字节都没扫的时候就把它报告出来,
/// 所以这里没有终点。需要终点时用 `skip_value(src, start)` 现算(代价是扫完这个子项)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildStart {
    /// 对象成员的 key 区间 `[start, end)`,包含两侧引号;数组元素为 `None`。
    pub key: Option<(usize, usize)>,
    /// 值的起点。
    pub start: usize,
    pub kind: Kind,
}

/// 跳过 JSON 空白(空格、制表符、换行、回车),返回第一个非空白字节的位置。
#[inline]
pub fn skip_ws(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

/// 跳过一个字符串。`s[i]` 必须是双引号,返回结尾引号之后的位置。
pub(crate) fn skip_string(s: &[u8], i: usize) -> Result<usize, ScanError> {
    let mut j = i + 1;
    loop {
        // 字符串内部只会出现两种需要处理的字节:结尾引号和转义起始的反斜杠
        let k = memchr2(b'"', b'\\', &s[j..])
            .ok_or_else(|| ScanError::new(s.len(), Reason::UnterminatedString))?;
        if s[j + k] == b'"' {
            let end = j + k + 1;
            // JSON 不允许字符串里出现未转义的控制字符(0x00~0x1F)。找到结尾后再整体查一遍,
            // 这段循环可以被自动向量化,比对每个字节逐个判断更快。
            if s[i + 1..j + k].iter().any(|&b| b < 0x20) {
                return Err(ScanError::new(j, Reason::RawControlChar));
            }
            return Ok(end);
        }
        j += k;
        match s.get(j + 1) {
            // 常见转义:两个字节
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => j += 2,
            // \uXXXX:六个字节,后四位必须是十六进制
            Some(b'u') => {
                if j + 6 > s.len() {
                    return Err(ScanError::new(j, Reason::UnterminatedString));
                }
                if !s[j + 2..j + 6].iter().all(u8::is_ascii_hexdigit) {
                    return Err(ScanError::new(j, Reason::InvalidEscape));
                }
                j += 6;
            }
            Some(_) => return Err(ScanError::new(j, Reason::InvalidEscape)),
            None => return Err(ScanError::new(s.len(), Reason::UnterminatedString)),
        }
    }
}

/// 跳过一个数字,返回结束位置。
pub(crate) fn skip_number(s: &[u8], i: usize) -> Result<usize, ScanError> {
    let mut j = i;
    if s.get(j) == Some(&b'-') {
        j += 1;
    }
    match s.get(j) {
        // 0 后面不能再跟整数位
        Some(b'0') => {
            j += 1;
            if matches!(s.get(j), Some(b'0'..=b'9')) {
                return Err(ScanError::new(j, Reason::InvalidNumber));
            }
        }
        Some(b'1'..=b'9') => {
            j += 1;
            while matches!(s.get(j), Some(b'0'..=b'9')) {
                j += 1;
            }
        }
        _ => return Err(ScanError::new(j, Reason::InvalidNumber)),
    }
    if s.get(j) == Some(&b'.') {
        j += 1;
        if !matches!(s.get(j), Some(b'0'..=b'9')) {
            return Err(ScanError::new(j, Reason::InvalidNumber));
        }
        while matches!(s.get(j), Some(b'0'..=b'9')) {
            j += 1;
        }
    }
    if matches!(s.get(j), Some(b'e' | b'E')) {
        j += 1;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if !matches!(s.get(j), Some(b'0'..=b'9')) {
            return Err(ScanError::new(j, Reason::InvalidNumber));
        }
        while matches!(s.get(j), Some(b'0'..=b'9')) {
            j += 1;
        }
    }
    Ok(j)
}

/// `s[i]` 处是标量(字符串、数字、字面量)时,返回它的结束位置和类型。
pub(crate) fn scalar_end(s: &[u8], i: usize, c: u8) -> Result<(usize, Kind), ScanError> {
    match c {
        b'"' => skip_string(s, i).map(|end| (end, Kind::String)),
        b'-' | b'0'..=b'9' => skip_number(s, i).map(|end| (end, Kind::Number)),
        b't' if s.get(i..i + 4) == Some(b"true") => Ok((i + 4, Kind::Bool)),
        b'f' if s.get(i..i + 5) == Some(b"false") => Ok((i + 5, Kind::Bool)),
        b'n' if s.get(i..i + 4) == Some(b"null") => Ok((i + 4, Kind::Null)),
        _ => Err(ScanError::new(i, Reason::UnexpectedByte)),
    }
}

/// 扫描状态机的状态,描述「当前容器」(最里层未闭合的那个)正在等什么。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum St {
    /// 数组刚打开:等元素或 `]`。
    #[default]
    ArrEmpty,
    /// 等数组的下一个元素。
    ArrNext,
    /// 数组的元素刚结束:等 `,` 或 `]`。
    ArrEnd,
    ObjEmpty,
    ObjNext,
    /// 对象的 key 刚读完:等 `:`。
    ObjColon,
    /// 冒号之后:等值。
    ObjValue,
    ObjEnd,
    /// 起点容器的一个直接子项刚结束(扫描在此暂停,等调用方取走)。
    RootDone,
    /// 起点容器已闭合。
    Closed,
}

impl St {
    /// 当前容器的一个子项刚结束,它接下来应回到的状态。
    #[inline]
    fn after_child(self) -> Self {
        if self == Self::ObjValue {
            Self::ObjEnd
        } else {
            Self::ArrEnd
        }
    }

    /// 这个状态下能否用 `c` 闭合当前容器。
    #[inline]
    fn accepts_close(self, c: u8) -> bool {
        matches!(
            (self, c),
            (Self::ArrEmpty | Self::ArrEnd, b']') | (Self::ObjEmpty | Self::ObjEnd, b'}')
        )
    }
}

/// 一个未闭合的嵌套容器(不含起点容器)。
#[derive(Clone, Copy, Default)]
struct Frame {
    /// 它闭合之后,外面一层容器应回到的状态。
    resume: St,
    /// 它在原文中的起始位置。
    start: usize,
}

/// 带内联缓冲的栈。绝大多数文档深度不超过 16,这部分放在内联数组里,避免每次扫描都分配内存。
#[derive(Clone)]
struct InlineStack<T: Copy + Default, const N: usize> {
    inline: [T; N],
    len: usize,
    heap: Vec<T>,
}

impl<T: Copy + Default, const N: usize> InlineStack<T, N> {
    fn new() -> Self {
        Self {
            inline: [T::default(); N],
            len: 0,
            heap: Vec::new(),
        }
    }

    fn len(&self) -> usize {
        self.len
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, item: T) {
        if self.len < N {
            self.inline[self.len] = item;
        } else {
            self.heap.push(item);
        }
        self.len += 1;
    }

    fn pop(&mut self) -> Option<T> {
        self.len = self.len.checked_sub(1)?;
        Some(if self.len < N {
            self.inline[self.len]
        } else {
            self.heap.pop().unwrap()
        })
    }
}

/// 一次扫描的进度,可以暂停后从断点继续(分页就靠它)。
///
/// 以某个容器为「起点」。`stack` 里是起点以内所有未闭合的嵌套容器,起点自己不入栈;
/// 所以一个子项结束时若栈是空的,它就是起点的直接子项,会被报告给调用方。
struct ScanState<'a> {
    s: &'a [u8],
    /// 下一个待处理字节的位置。
    j: usize,
    st: St,
    stack: InlineStack<Frame, 16>,
    /// 对象成员刚读到的 key 区间。
    key: Option<(usize, usize)>,
    /// 作为扫描起点的容器是否为对象。
    is_obj: bool,
    /// 是否在直接子容器刚打开时就报告它(起点模式)。
    at_start: bool,
    /// 起点模式下,是否有一个直接子容器已经按「起点」报告过、但还没闭合。
    pending: bool,
}

/// 状态机停下来时要报告的东西。
enum Yield {
    /// 一个直接子项结束,终点已知。
    Complete(Child),
    /// 一个直接子容器刚开始,内容尚未扫描。
    Start(ChildStart),
}

impl<'a> ScanState<'a> {
    /// 从 `open` 处的 `{` 或 `[` 之后开始扫描。
    fn inside(s: &'a [u8], open: usize, at_start: bool) -> Self {
        let is_obj = s[open] == b'{';
        Self {
            s,
            j: open + 1,
            st: if is_obj { St::ObjEmpty } else { St::ArrEmpty },
            stack: InlineStack::new(),
            key: None,
            is_obj,
            at_start,
            pending: false,
        }
    }

    /// 起点容器在一个直接子项结束后应回到的状态。
    fn root_end(&self) -> St {
        if self.is_obj {
            St::ObjEnd
        } else {
            St::ArrEnd
        }
    }

    /// 起点容器的一个直接子项结束:记下断点并把它报告出去。
    fn report_direct(&mut self, start: usize, end: usize, kind: Kind) -> Child {
        self.st = St::RootDone;
        let key = if self.is_obj { self.key } else { None };
        Child {
            key,
            start,
            end,
            kind,
        }
    }

    /// 遇到闭合括号 `c`(位于 `j`)。闭合的是起点容器时置为 `Closed` 并返回 `None`。
    fn on_close(&mut self, j: usize, c: u8) -> Result<Option<Yield>, ScanError> {
        if !self.st.accepts_close(c) {
            return Err(ScanError::new(j, Reason::UnexpectedByte));
        }
        self.j = j + 1;
        match self.stack.pop() {
            // 栈里没有别的容器了:闭合的就是起点容器
            None => {
                self.st = St::Closed;
                Ok(None)
            }
            // 闭合的是一个嵌套容器
            Some(frame) => {
                let kind = if c == b']' { Kind::Array } else { Kind::Object };
                if !self.stack.is_empty() {
                    self.st = frame.resume;
                    return Ok(None);
                }
                // 它外面只有起点容器,所以它是起点的直接子项
                if self.pending {
                    // 起点模式下它已经按「起点」报告过,这里只是补上了终点,不重复报告
                    self.pending = false;
                    self.st = self.root_end();
                    Ok(None)
                } else {
                    Ok(Some(Yield::Complete(self.report_direct(
                        frame.start,
                        self.j,
                        kind,
                    ))))
                }
            }
        }
    }

    /// 推进到需要向调用方报告的时刻;起点容器闭合时返回 `None`。
    ///
    /// 普通模式下,一个直接子项结束时报告它,终点已知。起点模式下,直接子容器一打开就报告它的起点,
    /// 这时它的内容一个字节都没扫——所以从根走到很深的一层,不必把外面几层扫完。
    fn advance(&mut self) -> Result<Option<Yield>, ScanError> {
        match self.st {
            St::Closed => return Ok(None),
            // 上次在一个直接子项结束处停下,现在继续:回到起点容器等分隔符的状态
            St::RootDone => self.st = self.root_end(),
            _ => {}
        }
        loop {
            // 起点容器可能在上一轮闭合,此时文件可能也已读到末尾,必须先判断状态再取字节
            if self.st == St::Closed {
                return Ok(None);
            }
            let j = skip_ws(self.s, self.j);
            let c = match self.s.get(j) {
                Some(c) => *c,
                None => return Err(ScanError::new(j, Reason::UnexpectedByte)),
            };
            self.j = j;
            match self.st {
                // 此处应为一个值
                St::ArrEmpty | St::ArrNext | St::ObjValue => match c {
                    b'{' | b'[' => {
                        // 已打开的容器数 = 栈长 + 起点容器
                        if self.stack.len() + 1 >= MAX_DEPTH {
                            return Err(ScanError::new(j, Reason::DepthLimit));
                        }
                        let direct = self.stack.is_empty();
                        self.stack.push(Frame {
                            resume: self.st.after_child(),
                            start: j,
                        });
                        self.st = if c == b'{' {
                            St::ObjEmpty
                        } else {
                            St::ArrEmpty
                        };
                        self.j = j + 1;
                        if self.at_start && direct {
                            self.pending = true;
                            let key = if self.is_obj { self.key } else { None };
                            let kind = if c == b'{' { Kind::Object } else { Kind::Array };
                            return Ok(Some(Yield::Start(ChildStart {
                                key,
                                start: j,
                                kind,
                            })));
                        }
                    }
                    // 空容器的闭合括号;若此处本应是冒号后的值,会判定为错误
                    b'}' | b']' => {
                        if let Some(item) = self.on_close(j, c)? {
                            return Ok(Some(item));
                        }
                    }
                    _ => {
                        let (end, kind) = scalar_end(self.s, j, c)?;
                        self.j = end;
                        self.st = self.st.after_child();
                        // 栈非空说明这个标量在嵌套容器里,不是起点的直接子项
                        if self.stack.is_empty() {
                            let child = self.report_direct(j, end, kind);
                            return Ok(Some(Yield::Complete(child)));
                        }
                    }
                },
                // 此处应为对象的 key 或空对象的右花括号
                St::ObjEmpty | St::ObjNext => match c {
                    b'"' => {
                        let end = skip_string(self.s, j)?;
                        // 栈为空说明当前容器就是起点,这个 key 属于它的直接成员,报告子项时要用;
                        // 嵌套对象里的 key 不能记,否则会把直接成员的 key 覆盖掉
                        if self.stack.is_empty() {
                            self.key = Some((j, end));
                        }
                        self.j = end;
                        self.st = St::ObjColon;
                    }
                    b'}' => {
                        if let Some(item) = self.on_close(j, c)? {
                            return Ok(Some(item));
                        }
                    }
                    _ => return Err(ScanError::new(j, Reason::UnexpectedByte)),
                },
                St::ObjColon => match c {
                    b':' => {
                        self.st = St::ObjValue;
                        self.j = j + 1;
                    }
                    _ => return Err(ScanError::new(j, Reason::UnexpectedByte)),
                },
                // 一个子项刚结束,此处应是逗号或闭合括号
                St::ArrEnd | St::ObjEnd => match c {
                    b',' => {
                        self.st = if self.st == St::ArrEnd {
                            St::ArrNext
                        } else {
                            St::ObjNext
                        };
                        self.j = j + 1;
                    }
                    b'}' | b']' => {
                        if let Some(item) = self.on_close(j, c)? {
                            return Ok(Some(item));
                        }
                    }
                    _ => return Err(ScanError::new(j, Reason::UnexpectedByte)),
                },
                // 起点容器闭合由 on_close 置为 Closed,循环回到这里结束
                St::Closed => return Ok(None),
                St::RootDone => unreachable!("函数开头已把 RootDone 切回分隔符状态"),
            }
        }
    }
}

/// 容器直接子项的迭代器(带终点)。每取一个子项,就只扫描这个子项覆盖的字节;不迭代就不扫描。
///
/// 注意子项要等它**结束**才报告,所以取第 N 个子项必须先扫完前 N-1 个。
/// 只需要起点时用 `child_starts`。
pub struct Children<'a>(ScanState<'a>);

impl Iterator for Children<'_> {
    type Item = Result<Child, ScanError>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.0.advance() {
            Ok(Some(Yield::Complete(child))) => Some(Ok(child)),
            // 普通模式不会产生 Start
            Ok(Some(Yield::Start(_))) | Ok(None) => None,
            // 出错后迭代器结束,不会把同一个错误反复吐出来
            Err(e) => {
                self.0.st = St::Closed;
                Some(Err(e))
            }
        }
    }
}

/// 容器直接子项的迭代器(只报起点)。直接子容器一打开就报告,不扫它的内容。
pub struct ChildStarts<'a>(ScanState<'a>);

impl Iterator for ChildStarts<'_> {
    type Item = Result<ChildStart, ScanError>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.0.advance() {
            Ok(Some(Yield::Start(child))) => Some(Ok(child)),
            // 标量很短,状态机总是读完才报告;对外同样只暴露起点
            Ok(Some(Yield::Complete(child))) => Some(Ok(ChildStart {
                key: child.key,
                start: child.start,
                kind: child.kind,
            })),
            Ok(None) => None,
            Err(e) => {
                self.0.st = St::Closed;
                Some(Err(e))
            }
        }
    }
}

/// 从 `open` 处的容器开始,迭代它的直接子项(子项结束时报告,带终点)。
pub fn children(s: &[u8], open: usize) -> Result<Children<'_>, ScanError> {
    check_open(s, open)?;
    Ok(Children(ScanState::inside(s, open, false)))
}

/// 在 `open` 处的对象里找名为 `name` 的成员,返回它的值的起始位置;没有这个成员返回 `None`。
///
/// 只看起点:走到那个成员时立刻返回,不扫它的内容;排在它前面的成员仍然要扫完才能走到它。
/// 沿着一串成员名往里走(例如 `data` → `list`),代价只取决于沿途排在前面的小标量,与文件大小无关。
pub fn member(src: &[u8], open: usize, name: &str) -> Result<Option<usize>, ScanError> {
    check_open(src, open)?;
    if src[open] != b'{' {
        return Ok(None);
    }
    let wanted = format!("\"{name}\"");
    for child in child_starts(src, open)? {
        let child = child?;
        if child
            .key
            .is_some_and(|(s, e)| &src[s..e] == wanted.as_bytes())
        {
            return Ok(Some(child.start));
        }
    }
    Ok(None)
}

/// 从 `open` 处的容器开始,迭代它的直接子项(子容器刚打开就报告,只有起点)。
///
/// 这是「打开大文件不必扫完整个文件」的关键:沿着 `data` → `list` 往里走时,
/// 每一层只要读到那个成员的开括号就能继续往下,不用等它闭合。
pub fn child_starts(s: &[u8], open: usize) -> Result<ChildStarts<'_>, ScanError> {
    check_open(s, open)?;
    Ok(ChildStarts(ScanState::inside(s, open, true)))
}

fn check_open(s: &[u8], open: usize) -> Result<(), ScanError> {
    match s.get(open) {
        Some(b'{') | Some(b'[') => Ok(()),
        _ => Err(ScanError::new(open, Reason::UnexpectedByte)),
    }
}

/// 跳过 `i` 处的一个值,返回它结束后的位置。
pub fn skip_value(s: &[u8], i: usize) -> Result<usize, ScanError> {
    let c = match s.get(i) {
        Some(c) => *c,
        None => return Err(ScanError::new(i, Reason::UnexpectedByte)),
    };
    match c {
        b'{' | b'[' => {
            let mut state = ScanState::inside(s, i, false);
            while state.advance()?.is_some() {}
            Ok(state.j)
        }
        _ => scalar_end(s, i, c).map(|(end, _)| end),
    }
}

/// 校验整份输入是否是合法 JSON。
///
/// 这是唯一会通读整份输入的函数,需要时才调用(打开文件时不调用)。
/// 除了结构,还检查输入是否是合法的 UTF-8;按需扫描的 `children` / `skip_value` 只管结构。
pub fn validate(s: &[u8]) -> Result<(), ScanError> {
    if let Err(e) = std::str::from_utf8(s) {
        return Err(ScanError::new(e.valid_up_to(), Reason::InvalidUtf8));
    }
    let start = skip_ws(s, 0);
    let end = skip_value(s, start)?;
    let rest = skip_ws(s, end);
    if rest == s.len() {
        Ok(())
    } else {
        Err(ScanError::new(rest, Reason::TrailingBytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (key 区间, 值起点, 值终点, 类型)
    type ChildTuple = (Option<(usize, usize)>, usize, usize, Kind);

    fn children_of(s: &str, open: usize) -> Vec<ChildTuple> {
        children(s.as_bytes(), open)
            .unwrap()
            .map(|c| {
                let c = c.unwrap();
                (c.key, c.start, c.end, c.kind)
            })
            .collect()
    }

    #[test]
    fn skips_whitespace() {
        assert_eq!(skip_ws(b" \t\r\nx", 0), 4);
        assert_eq!(skip_ws(b"   ", 0), 3);
    }

    #[test]
    fn lists_array_children() {
        let s = "[1, \"a\\\"b\", true, null, {\"k\": [2]}, []]";
        assert_eq!(
            children_of(s, 0),
            vec![
                (None, 1, 2, Kind::Number),
                (None, 4, 10, Kind::String),
                (None, 12, 16, Kind::Bool),
                (None, 18, 22, Kind::Null),
                (None, 24, 34, Kind::Object),
                (None, 36, 38, Kind::Array),
            ]
        );
    }

    #[test]
    fn lists_object_children_with_keys() {
        let s = "{\"a\": 1, \"b\": [2, 3]}";
        assert_eq!(
            children_of(s, 0),
            vec![
                (Some((1, 4)), 6, 7, Kind::Number),
                (Some((9, 12)), 14, 20, Kind::Array)
            ]
        );
    }

    #[test]
    fn lists_nested_containers_as_single_children() {
        let s = "[[1, [2]], {\"k\": {}}, [[[]]]]";
        assert_eq!(
            children_of(s, 0),
            vec![
                (None, 1, 9, Kind::Array),
                (None, 11, 20, Kind::Object),
                (None, 22, 28, Kind::Array),
            ]
        );
        // 从中间任意一层开始扫也可以
        assert_eq!(
            children_of(s, 1),
            vec![(None, 2, 3, Kind::Number), (None, 5, 8, Kind::Array)]
        );
        assert_eq!(
            children_of(s, 11),
            vec![(Some((12, 15)), 17, 19, Kind::Object)]
        );
    }

    /// 起点模式的子项:(key 区间, 值起点, 类型)
    type StartTuple = (Option<(usize, usize)>, usize, Kind);

    fn starts_of(s: &str, open: usize) -> Vec<StartTuple> {
        child_starts(s.as_bytes(), open)
            .unwrap()
            .map(|c| {
                let c = c.unwrap();
                (c.key, c.start, c.kind)
            })
            .collect()
    }

    #[test]
    fn child_starts_reports_every_child_at_its_start() {
        assert_eq!(
            starts_of("[{}, [], 3, \"s\"]", 0),
            vec![
                (None, 1, Kind::Object),
                (None, 5, Kind::Array),
                (None, 9, Kind::Number),
                (None, 12, Kind::String),
            ]
        );
        assert_eq!(
            starts_of("{\"a\": {\"x\": 1}, \"b\": [1]}", 0),
            vec![
                (Some((1, 4)), 6, Kind::Object),
                (Some((16, 19)), 21, Kind::Array)
            ]
        );
    }

    #[test]
    fn child_starts_does_not_scan_container_content() {
        // 第一个子容器里是坏数据。只报起点时,它照样能被报告出来;错误要到继续往下扫时才暴露。
        let mut it = child_starts(b"[{?}, 1]", 0).unwrap();
        let first = it.next().unwrap().unwrap();
        assert_eq!((first.start, first.kind), (1, Kind::Object));
        assert!(it.next().unwrap().is_err());
    }

    #[test]
    fn child_starts_reaches_deep_container_through_broken_outer_layers() {
        // 最里层之后有坏数据,但只要沿路的成员开括号还在,就能走到最里层并取出它的前几项
        let src = String::from(r#"{"data":{"list":[{"a":1},"x":?],"tail":1}}"#);
        let bytes = src.as_bytes();
        let named = |open: usize, name: &str| {
            child_starts(bytes, open)
                .unwrap()
                .find(|c| {
                    c.as_ref()
                        .unwrap()
                        .key
                        .is_some_and(|k| &bytes[k.0..k.1] == format!("\"{name}\"").as_bytes())
                })
                .unwrap()
                .unwrap()
                .start
        };
        let data = named(0, "data");
        let list = named(data, "list");
        let items: Vec<_> = child_starts(bytes, list).unwrap().collect();
        assert_eq!(items.len(), 3, "两个正常的子项,加一个错误");
        assert_eq!(items[0].as_ref().unwrap().kind, Kind::Object);
        assert_eq!(items[1].as_ref().unwrap().kind, Kind::String);
        assert!(items[2].is_err());
        // 对照:带终点的枚举必须先扫完 data 的全部内容,所以在 data 这一层就会出错
        assert!(children(bytes, 0).unwrap().last().unwrap().is_err());
    }

    #[test]
    fn finds_member_by_name_without_scanning_it() {
        let src = String::from(r#"{"code":0,"data":{"list":[1,2,?],"n":1},"x":1}"#);
        let bytes = src.as_bytes();
        let data = member(bytes, 0, "data").unwrap().unwrap();
        // data 的值从它自己的左花括号开始
        assert_eq!(bytes[data], b'{');
        let list = member(bytes, data, "list").unwrap().unwrap();
        assert_eq!(bytes[list], b'[');
        // 「没有这个成员」只有把其余成员都扫过才能下结论;其余成员里有坏数据时,错误会在这里暴露
        assert!(member(bytes, 0, "nope").is_err());
        assert_eq!(member(bytes, list, "data").unwrap(), None, "数组里没有成员");
        assert!(member(bytes, 6, "data").is_err(), "起点不是容器");
        let ok = br#"{"a":1,"b":{"c":2}}"#;
        assert_eq!(member(ok, 0, "zzz").unwrap(), None);
        let b = member(ok, 0, "b").unwrap().unwrap();
        assert_eq!(&ok[b..b + 3], b"{\"c", "b 的值从它自己的左花括号开始");
    }

    #[test]
    fn locates_offset_along_the_path() {
        let src = br#"{"a": 1, "b": [10, {"c": "x"}]}"#;
        let off = |pat: &[u8]| src.windows(pat.len()).position(|w| w == pat).unwrap();
        let path = |o: usize| {
            locate(src, 0, o)
                .unwrap()
                .iter()
                .map(|s| (s.container, s.index, s.start))
                .collect::<Vec<_>>()
        };
        let b = member(src, 0, "b").unwrap().unwrap();
        let c = off(b"{\"c\"");
        assert_eq!(path(off(b"1")), vec![(0, 0, off(b"1"))]);
        assert_eq!(path(off(b"10")), vec![(0, 1, b), (b, 0, off(b"10"))]);
        assert_eq!(
            path(off(b"\"x\"")),
            vec![(0, 1, b), (b, 1, c), (c, 0, off(b"\"x\""))]
        );
        assert!(path(src.len() - 1).is_empty(), "结尾的括号不属于任何子项");
    }

    #[test]
    fn nested_keys_do_not_overwrite_direct_child_key() {
        // 成员的值是容器,容器里还有同名的 key:直接成员的 key 必须保持不变
        let s = r#"{"a": {"a": [1, {"b": 2}]}, "c": [{"c": 1}]}"#;
        assert_eq!(
            children_of(s, 0),
            vec![
                (Some((1, 4)), 6, 26, Kind::Object),
                (Some((28, 31)), 33, 43, Kind::Array)
            ]
        );
    }

    #[test]
    fn empty_containers_have_no_children() {
        assert!(children_of("[]", 0).is_empty());
        assert!(children_of("{ }", 0).is_empty());
        assert!(children_of("[[], {}]", 0).len() == 2);
    }

    #[test]
    fn children_is_lazy() {
        // 取了一个子项之后就不再扫描:后面的内容有问题也不会被发现
        let mut it = children(b"[1, ?", 0).unwrap();
        assert!(it.next().unwrap().is_ok());
        assert!(it.next().unwrap().is_err());
    }

    #[test]
    fn skip_value_returns_end_of_nested_value() {
        let s = b" {\"a\": [1, {\"b\": [2]}]}, 2]";
        assert_eq!(skip_value(s, 1).unwrap(), 23);
        assert_eq!(skip_value(s, 7).unwrap(), 22);
        // 字符串里的括号和转义引号不能干扰结构判断
        let t = br#""a\"}]{""#;
        assert_eq!(skip_value(t, 0).unwrap(), t.len());
        assert_eq!(skip_value(b"  \"x\\u0041\" ", 2).unwrap(), 11);
        assert_eq!(skip_value(b"true ", 0).unwrap(), 4);
        assert_eq!(skip_value(b"-1.5e+10 ", 0).unwrap(), 8);
        assert_eq!(skip_value(b"[] ", 0).unwrap(), 2);
    }

    #[test]
    fn rejects_malformed_input() {
        let cases: &[(&str, Reason)] = &[
            ("", Reason::UnexpectedByte),
            ("[1,]", Reason::UnexpectedByte),
            ("[1 2]", Reason::UnexpectedByte),
            ("[\"a\nb\"]", Reason::RawControlChar),
            ("{\"a\" 1}", Reason::UnexpectedByte),
            ("{\"a\": 1,}", Reason::UnexpectedByte),
            ("{\"a\": 1 \"b\": 2}", Reason::UnexpectedByte),
            ("{\"a\": }", Reason::UnexpectedByte),
            ("{a: 1}", Reason::UnexpectedByte),
            ("{\"a\"}", Reason::UnexpectedByte),
            ("[1}", Reason::UnexpectedByte),
            ("{\"a\": 1]", Reason::UnexpectedByte),
            ("[[1]", Reason::UnexpectedByte),
            ("[1", Reason::UnexpectedByte),
            ("[", Reason::UnexpectedByte),
            ("\"abc", Reason::UnterminatedString),
            ("\"a\\x\"", Reason::InvalidEscape),
            ("\"a\\u12z4\"", Reason::InvalidEscape),
            ("\"a\\u12\"", Reason::UnterminatedString),
            ("\"a\\", Reason::UnterminatedString),
            ("[01]", Reason::InvalidNumber),
            ("[1.]", Reason::InvalidNumber),
            ("[-]", Reason::InvalidNumber),
            ("[1e]", Reason::InvalidNumber),
            ("[.5]", Reason::UnexpectedByte),
            ("[tru]", Reason::UnexpectedByte),
            ("nul", Reason::UnexpectedByte),
            ("1 2", Reason::TrailingBytes),
            ("[] []", Reason::TrailingBytes),
            ("{}x", Reason::TrailingBytes),
        ];
        for (input, reason) in cases {
            assert_eq!(
                validate(input.as_bytes()).unwrap_err().reason,
                *reason,
                "输入: {input:?}"
            );
        }
    }

    #[test]
    fn accepts_valid_documents() {
        assert_eq!(
            validate(b"".as_slice()).unwrap_err().reason,
            Reason::UnexpectedByte
        );
        for input in [
            "null",
            "true",
            "false",
            "0",
            "-0",
            "1.5",
            "1e10",
            "1E-10",
            "1e+10",
            "\"\"",
            "\"\\u00e9\"",
            "[]",
            "{}",
            " \r\n\t[ 1 , 2 ] \n",
            "[[[[]]]]",
            "{\"a\":{\"b\":[{}]}}",
            "[[],{}]",
            "\"a\\/b\\n\\t\\r\\f\\b\\\\\\\"\"",
        ] {
            assert!(validate(input.as_bytes()).is_ok(), "应判定合法: {input:?}");
        }
    }

    #[test]
    fn handles_deep_nesting_without_stack_overflow() {
        let mut s = vec![b'['; MAX_DEPTH];
        s.extend(std::iter::repeat_n(b']', MAX_DEPTH));
        assert!(validate(&s).is_ok());
        s.insert(0, b'[');
        s.push(b']');
        assert_eq!(validate(&s).unwrap_err().reason, Reason::DepthLimit);
    }

    #[test]
    fn exercises_inline_and_heap_stacks() {
        for depth in [8usize, 24, 100] {
            let mut s = String::new();
            for _ in 0..depth {
                s.push_str("[1,{\"k\":");
            }
            s.push_str("null");
            for _ in 0..depth {
                s.push_str("}]");
            }
            assert!(validate(s.as_bytes()).is_ok());
            assert_eq!(skip_value(s.as_bytes(), 0).unwrap(), s.len());
        }
    }

    #[test]
    fn reports_error_offset() {
        assert_eq!(validate(b"[1, 2, x]").unwrap_err().offset, 7);
        assert_eq!(validate(b"[1, 2").unwrap_err().offset, 5);
    }
}

/// 定位结果里的一步:偏移量落在 `container` 的第 `index` 个子项里,那个子项从 `start` 开始。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub container: usize,
    pub index: usize,
    pub start: usize,
}

/// 从 `container` 往里找,返回 `offset` 所在的那条路径(由外到内),最后一项是包含它的最深层子项。
///
/// 每一层都要把排在前面兄弟项扫过才能走到目标,所以目标越靠后越慢。
pub fn locate(src: &[u8], mut container: usize, offset: usize) -> Result<Vec<Step>, ScanError> {
    let mut path = Vec::new();
    loop {
        let mut found = None;
        for (index, child) in children(src, container)?.enumerate() {
            let child = child?;
            let in_key = child.key.is_some_and(|(s, e)| s <= offset && offset < e);
            // 左闭右开的区间,这样紧跟在值后面的分隔符不会被算进来
            if (child.start <= offset && offset < child.end) || in_key {
                found = Some((index, child));
                break;
            }
            if child.start > offset {
                break;
            }
        }
        let Some((index, child)) = found else { break };
        path.push(Step {
            container,
            index,
            start: child.start,
        });
        let is_container = matches!(child.kind, Kind::Object | Kind::Array);
        if !is_container || offset <= child.start {
            break;
        }
        container = child.start;
    }
    Ok(path)
}
