// 「格式化」按钮下一步该做什么:纯判断,不依赖界面,src/formatAction.check.ts 会直接测它 @author tangwan created on 2026-11-29

/** 判断时需要用到的标签状态 */
export type FormatInput = { compact: string | null; input: string; opened: string }

/**
 * 压缩视图下点「格式化」:输入区的内容和打开当前文档时一样,就直接回到树视图;
 * 内容变过(比如粘贴了新的 JSON),才按新内容重新格式化。
 *
 * 输入区里常常留着 curl 命令——发请求后它不会清掉——所以不能拿「输入区是不是空的」来判断,
 * 否则压缩之后再点「格式化」,会把 curl 当成 JSON 去解析而报语法错误。
 */
export const formatAction = (t: FormatInput): 'tree' | 'reopen' =>
  t.compact !== null && t.input === t.opened ? 'tree' : 'reopen'
