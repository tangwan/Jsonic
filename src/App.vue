<!-- Jsonic 主界面:分组侧栏、多标签、JSON 树(按页加载)、搜索、请求栏、设置 @author tangwan created on 2026-11-28 -->
<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { formatAction } from './formatAction'
import { tabKeyAction, type TabKeyAction } from './tabKey'
import { planTabClose, type TabCloseHow } from './tabClose'
import { isNewerVersion } from './version'
import { normalizeThemeMode, resolveIsLight, toNativeTheme, type ThemeMode } from './theme'

type Row = { index: number; key: string | null; kind: string; start: number; preview: string }
type Node = { row: Row; depth: number; children: Node[] | null; more: boolean; open: boolean; loading: boolean }
type DocR = { id: number; label: string; bytes: number; root_kind: string; container: number; rows: Row[]; error: string | null; unescape_layers: number; status: number | null; elapsed_ms: number }
type Spec = { method: string; url: string; headers: [string, string][]; body: string | null }
type Saved = { id: number; name: string; group: string; kind: 'GET' | 'CURL'; url: string; curl: string }
type Tab = {
  docId: number; title: string; bytes: number; root: Node | null; input: string; error: string | null
  compact: string | null; opened: string; hits: number[]; hitPos: number; searched: string; hitStarts: Set<number>; curStart: number; truncated: boolean
  status: string; statusOk: boolean
}

const PAGE = 200
const ROW = 22
// ---------- 多语言:文案表。值可以是字符串,也可以是带参数的函数 ----------
const zh = {
  ungrouped: '未分组', blank: '新标签', newTabMac: '新建标签（⌘N）', newTabWin: '新建标签（Ctrl+N）',
  closeTabMac: '关闭标签（⌘W）', closeTabWin: '关闭标签（Ctrl+W）',
  closeThis: '关闭当前标签', closeRight: '关闭右侧标签', closeLeft: '关闭左侧标签', closeAll: '关闭所有标签',
  reqGroups: '请求分组', renameGroup: '重命名分组', groupName: '分组名称', addGroup: '新增分组', settings: '设置',
  delGroupTip: '删除分组(组内请求移到「未分组」)', edit: '修改', del: '删除',
  delReq: (name: string) => `删除请求「${name}」?`, editReq: '修改请求', reqName: '请求名称',
  noGroups: '还没有分组。保存请求时会自动创建。', delGroup: (g: string, u: string) => `删除分组「${g}」?组内请求将移到「${u}」`,
  groupExists: (name: string) => `分组「${name}」已存在`, nameEmpty: '名称不能为空', savedTo: (g: string) => `已保存到「${g}」`,
  inGroup: '所属分组', about: '关于', updateHint: (v: string) => `最新版本 v${v}，点击升级`, cancel: '取消', ok: '确定',
  fmt: '格式化', unescFmt: '去转义', compact: '压缩', collapse: '折叠', expand: '展开', copyJson: '复制',
  copyTip: '把当前标签的完整 JSON 格式化后复制到剪贴板', searchPh: '搜索 key / 值,回车定位下一个', regex: '正则', ignoreCase: '忽略大小写', prev: '上一个', next: '下一个',
  sendCurl: '发送请求', saveReq: '保存请求',
  inputPh: '粘贴 JSON / 带转义的 JSON / curl 命令 / http(s) 地址,然后点「格式化」「去转义」或「发送请求」;也可以把文件拖进窗口', splitTip: '按住拖动调整两侧宽度(30% ~ 70%)',
  rawNote: '\n\n(只预览开头 64KB。再点「格式化」可回到树视图,点「复制」可复制完整的单行结果)',
  syntaxErr: 'JSON 有语法错误:', emptyHint: '拖入文件、粘贴 JSON 或发送请求,结果会显示在这里。',
  theme: '主题', lang: '语言', modes: { light: '浅色', dark: '深色', system: '跟随系统' } as Record<string, string>, accentTitle: '主题色',
  // 运行中的提示
  unescaped: (n: number) => `已去掉 ${n} 层转义,结果放回了输入区;点「格式化」可以展开成树`, pasted: '粘贴内容', firstScreen: (ms: number) => `首屏 ${ms} ms`, unescN: (n: number) => `去转义 ${n} 层`,
  expandConfirm: (total: number, budget: number) => `已经有 ${total} 个节点,超过 ${budget} 个的建议上限,全部展开会明显增加内存占用。\n仍要继续吗?`,
  expanding: '正在展开…', expandStop: (budget: number, total: number) => `节点数超过 ${budget} 个的上限,已停下,共 ${total} 个节点。再点一次可以继续。`,
  expandLevel: (level: number, total: number) => `已展开到第 ${level} 层,共 ${total} 个节点`, expandAll: (total: number) => `已经全部展开,共 ${total} 个节点`,
  backToTree: '已回到树视图', alreadyTree: '当前内容已经是格式化的树视图', needInput: '请先粘贴 JSON 文本,或打开一个文件',
  requesting: '请求中…', needRequest: '请输入 http(s):// 开头的地址,或粘贴 curl 命令', noCurl: '输入区里没有 curl 命令',
  confirmMethod: (m: string, url: string) => `这是一个 ${m} 请求,确定要发送吗?\n${url}`,
  compacting: '压缩中…', formatting: '格式化中…', minified: (size: string, ms: string) => `已压缩为单行 · ${size} · ${ms} ms`, noContent: '当前标签没有 JSON 内容',
  copy: '复制', nodeCopied: (size: string) => `已复制这个节点 · ${size}`,
  copied: (c: boolean, size: string, ms: string) => `已${c ? '压缩为单行并' : '格式化并'}复制到剪贴板 · ${size} · ${ms} ms`,
  tooBig: (size: string, path: string) => `结果 ${size} 超过 50MB,没有进剪贴板,已保存到 ${path}`,
  searching: '搜索中…', hitEnd: (last: boolean): string => last ? '已经是最后一处了' : '已经是第一处了', notFound: (q: string, ms: number) => `没有找到「${q}」· ${ms} ms`, hitTrunc: '(结果过多已截断)',
  noNode: (i: number) => `第 ${i} 处没有对应的树节点(可能落在分隔符上)`, hitFound: (q: string, text: string, ms?: number) => `「${q}」${text}${ms !== undefined ? ` · ${ms} ms` : ''}`,
  askNeedInput: '请先在输入区输入 http(s) 地址,或粘贴 curl 命令', saveCurl: '保存 curl 请求', saveGET: '保存 GET 请求',
}
const en: typeof zh = {
  ungrouped: 'Ungrouped', blank: 'New tab', newTabMac: 'New tab (⌘N)', newTabWin: 'New tab (Ctrl+N)',
  closeTabMac: 'Close tab (⌘W)', closeTabWin: 'Close tab (Ctrl+W)',
  closeThis: 'Close this tab', closeRight: 'Close tabs to the right', closeLeft: 'Close tabs to the left', closeAll: 'Close all tabs',
  reqGroups: 'Request groups', renameGroup: 'Rename group', groupName: 'Group name', addGroup: 'New group', settings: 'Settings',
  delGroupTip: 'Delete group (requests move to "Ungrouped")', edit: 'Edit', del: 'Delete',
  delReq: (name: string) => `Delete request "${name}"?`, editReq: 'Edit request', reqName: 'Request name',
  noGroups: 'No groups yet. One is created when you save a request.', delGroup: (g: string, u: string) => `Delete group "${g}"? Its requests move to "${u}"`,
  groupExists: (name: string) => `Group "${name}" already exists`, nameEmpty: 'Name cannot be empty', savedTo: (g: string) => `Saved to "${g}"`,
  inGroup: 'Group', about: 'About', updateHint: (v: string) => `Latest v${v}, click to update`, cancel: 'Cancel', ok: 'OK',
  fmt: 'Format', unescFmt: 'Unescape', compact: 'Minify', collapse: 'Collapse', expand: 'Expand', copyJson: 'Copy',
  copyTip: 'Format the full JSON of the current tab and copy it to the clipboard', searchPh: 'Search keys / values, Enter for next', regex: 'Regex', ignoreCase: 'Ignore case', prev: 'Previous', next: 'Next',
  sendCurl: 'Send request', saveReq: 'Save request',
  inputPh: 'Paste JSON / escaped JSON / a curl command / an http(s) URL, then click "Format", "Unescape" or "Send request"; or drop a file into the window', splitTip: 'Drag to resize both sides (30% ~ 70%)',
  rawNote: '\n\n(Only the first 64KB is previewed. Click "Format" to return to the tree view, or "Copy" to copy the full single-line result)',
  syntaxErr: 'JSON syntax error:', emptyHint: 'Drop a file, paste JSON or send a request; the result shows up here.',
  theme: 'Theme', lang: 'Language', modes: { light: 'Light', dark: 'Dark', system: 'System' }, accentTitle: 'Accent color',
  unescaped: (n: number) => `Removed ${n} layer${n > 1 ? 's' : ''} of escaping; the result is back in the input area. Click 'Format' to expand it into a tree`, pasted: 'Pasted text', firstScreen: (ms: number) => `first screen ${ms} ms`, unescN: (n: number) => `unescaped ${n} layer${n > 1 ? 's' : ''}`,
  expandConfirm: (total: number, budget: number) => `There are already ${total} nodes, above the recommended limit of ${budget}. Expanding everything will noticeably increase memory usage.\nContinue anyway?`,
  expanding: 'Expanding…', expandStop: (budget: number, total: number) => `Stopped at the limit of ${budget} nodes, ${total} nodes in total. Click again to continue.`,
  expandLevel: (level: number, total: number) => `Expanded to level ${level}, ${total} nodes in total`, expandAll: (total: number) => `Fully expanded, ${total} nodes in total`,
  backToTree: 'Back to tree view', alreadyTree: 'This content is already shown as a formatted tree', needInput: 'Paste some JSON text, or open a file first',
  requesting: 'Requesting…', needRequest: 'Enter a URL starting with http(s)://, or paste a curl command', noCurl: 'The input area has no curl command',
  confirmMethod: (m: string, url: string) => `This is a ${m} request. Send it?\n${url}`,
  compacting: 'Minifying…', formatting: 'Formatting…', minified: (size: string, ms: string): string => `Minified to a single line · ${size} · ${ms} ms`, noContent: 'The current tab has no JSON content',
  copy: 'Copy', nodeCopied: (size: string) => `Node copied · ${size}`,
  copied: (c: boolean, size: string, ms: string) => `${c ? 'Minified' : 'Formatted'} and copied to clipboard · ${size} · ${ms} ms`,
  tooBig: (size: string, path: string) => `The result (${size}) exceeds 50MB, so it was not copied to the clipboard. Saved to ${path}`,
  searching: 'Searching…', hitEnd: (last: boolean) => last ? 'This is the last match' : 'This is the first match', notFound: (q: string, ms: number) => `No match for "${q}" · ${ms} ms`, hitTrunc: ' (too many results, truncated)',
  noNode: (i: number) => `Match ${i} has no tree node (it may fall on a delimiter)`, hitFound: (q: string, text: string, ms?: number) => `"${q}" ${text}${ms !== undefined ? ` · ${ms} ms` : ''}`,
  askNeedInput: 'Enter an http(s) URL or paste a curl command into the input area first', saveCurl: 'Save curl request', saveGET: 'Save GET request',
}
const L = { zh, en }
/** 每种语言用自己的文字写出来的名字,不随界面语言变化 */
const NATIVE: Record<'zh' | 'en', string> = { zh: '简体中文', en: 'English' }
const tr = computed(() => L[settings.lang])
// 「未分组」只是显示用的名字,两种语言下保存的都视为同一组
const isUngrouped = (g: string) => g === zh.ungrouped || g === en.ungrouped
const isContainer = (n: Node) => n.row.kind === 'object' || n.row.kind === 'array'

const fmtBytes = (b: number) => b >= 1 << 30 ? `${(b / (1 << 30)).toFixed(2)} GB` : b >= 1 << 20 ? `${(b / (1 << 20)).toFixed(2)} MB` : `${(b / 1024).toFixed(1)} KB`

// ---------- 标签页 ----------
const tabs = ref<Tab[]>([])
const cur = ref(0)
const tab = computed(() => tabs.value[cur.value])
// ---------- 状态栏提示(按标签隔离,新建/切换标签互不串扰) ----------
const status = computed(() => tab.value?.status ?? '')
const statusOk = computed(() => tab.value?.statusOk ?? true)
function say(msg: string, ok = true, target: Tab | undefined = tab.value) {
  if (!target) return
  target.status = msg
  target.statusOk = ok
}
function blankTab(): Tab {
  return reactive({ docId: 0, title: '', bytes: 0, root: null, input: '', error: null, compact: null, opened: '', hits: [], hitPos: -1, searched: '', hitStarts: new Set<number>(), curStart: -1, truncated: false, status: '', statusOk: true })
}
function makeNode(row: Row, depth: number): Node { // 与原型一致:前两层(根和它的直接子项)默认展开
  return reactive({ row, depth, children: null, more: true, open: depth < 2, loading: false }) }
const inputEl = ref<HTMLTextAreaElement | null>(null)
function newTab() {
  tabs.value.push(blankTab())
  switchTo(tabs.value.length - 1)
  void nextTick(() => inputEl.value?.focus())
}
const isMac = /Mac|iPhone|iPad/i.test(navigator.platform)
const newTabTitle = computed(() => isMac ? tr.value.newTabMac : tr.value.newTabWin)
const closeTabTitle = computed(() => isMac ? tr.value.closeTabMac : tr.value.closeTabWin)
function handleTabAction(action: TabKeyAction) {
  if (modal.show) return
  if (action === 'new') newTab()
  else applyTabClose(cur.value, 'one')
}
function onWindowKey(e: KeyboardEvent) {
  const action = tabKeyAction(e, isMac)
  if (!action) return
  // 弹窗打开时也阻止默认行为,避免 Ctrl+N/W 触发 WebView 关窗或新开窗口
  e.preventDefault()
  handleTabAction(action)
}
const tabMenu = ref<{ i: number; x: number; y: number } | null>(null)
const tabMenuEl = ref<HTMLElement | null>(null)
function openTabMenu(e: MouseEvent, i: number) {
  tabMenu.value = { i, x: e.clientX, y: e.clientY }
  nextTick(() => {
    const el = tabMenuEl.value
    if (!el || tabMenu.value?.i !== i) return
    tabMenu.value = {
      i,
      x: Math.max(4, Math.min(e.clientX, window.innerWidth - el.offsetWidth - 4)),
      y: Math.max(4, Math.min(e.clientY, window.innerHeight - el.offsetHeight - 4)),
    }
  })
}
/** 关掉一批标签并释放对应文档。一个都不剩时补一个空标签。 */
function applyTabClose(i: number, how: TabCloseHow) {
  tabMenu.value = null
  const plan = planTabClose(tabs.value.length, cur.value, i, how)
  if (!plan.remove.length) return
  const gone = plan.remove.map(k => tabs.value[k])
  for (let n = gone.length - 1; n >= 0; n--) tabs.value.splice(plan.remove[n], 1)
  for (const t of gone) if (t.docId) invoke('close_document', { id: t.docId }).catch(() => {})
  if (!tabs.value.length) return newTab()
  // 关掉的是当前标签时要重建视图;只关掉旁边的标签时,当前这份内容不动
  if (how === 'one' || plan.remove.includes(cur.value)) switchTo(plan.cur)
  else cur.value = plan.cur
}
// 启动时就放一个空标签,保证任何一次渲染都有当前标签
tabs.value.push(blankTab())

function switchTo(i: number) { cur.value = i; query.value = ''; rebuild(); nextTick(resetScroll) }
function resetHits(t: Tab) { t.hits = []; t.searched = ''; t.hitPos = -1; t.curStart = -1; t.hitStarts = new Set<number>(); t.truncated = false }

/** 把 Rust 返回的文档装进当前标签,并替换原有内容 */
async function adopt(d: DocR, keepTitle = false) {
  const t = tab.value
  const root = makeNode({ index: 0, key: null, kind: d.root_kind, start: d.container, preview: '' }, 0)
  root.open = isContainer(root)
  root.children = d.rows.map(r => makeNode(r, 1))
  root.more = d.rows.length >= PAGE
  if (t.docId && t.docId !== d.id) invoke('close_document', { id: t.docId }).catch(() => {})
  t.docId = d.id; t.title = keepTitle ? t.title : d.label; t.bytes = d.bytes; t.root = root
  t.error = d.error; t.compact = null
  // 记下这份文档打开时输入区里的内容,之后「格式化」靠它判断输入区有没有变过
  t.opened = t.input
  resetHits(t)
  await expandShallow(t, root.children)
  rebuild(); nextTick(resetScroll)
  // 状态栏右侧已经在显示标题和大小,这里只报首屏耗时,不再把地址或文件名重复一遍
  const extra = d.error ? '' : [tr.value.firstScreen(d.elapsed_ms), d.unescape_layers ? tr.value.unescN(d.unescape_layers) : ''].filter(Boolean).join(' · ')
  say(extra, !d.error, t)
}

// ---------- 可见行(虚拟滚动) ----------
const tree = ref<HTMLElement | null>(null)
const visible = ref<Node[]>([])
const top = ref(0)
const height = ref(600)
/** 当前展开且后面还有子项没加载的节点,以及它们最后一个子项在可见行里的位置 */
let openMore: { node: Node; end: number }[] = []
function rebuild() {
  const t = tab.value
  if (!t?.root) { visible.value = []; openMore = []; return }
  const out: Node[] = []
  openMore = []
  const walk = (n: Node) => {
    out.push(n)
    if (isContainer(n) && n.open && n.children) {
      for (const c of n.children) walk(c)
      // 子项全部到齐才画结束括号,否则分页没取完的容器会在中途出现一个假的 `}`
      if (!n.more) out.push(closeOf(n))
      if (n.more) openMore.push({ node: n, end: out.length - 1 })
    }
  }
  walk(t.root)
  visible.value = out
}
const slice = computed(() => {
  const from = Math.max(0, Math.floor(top.value / ROW) - 5)
  return visible.value.slice(from, from + Math.ceil(height.value / ROW) + 12)
})
const offsetOf = (n: Node) => visible.value.indexOf(n)
/** 展开容器的结束括号那一行。只在可见行里,不进节点树;start 用负数,保证不会和真实节点重名 */
const closeOf = (n: Node): Node => ({ row: { index: 0, key: null, kind: 'close', start: -n.row.start - 1, preview: n.row.kind === 'object' ? '}' : ']' }, depth: n.depth, children: null, more: false, open: false, loading: false })
function resetScroll() { if (tree.value) { tree.value.scrollTop = 0; top.value = 0 } }
function onScroll() {
  const el = tree.value
  if (!el) return
  top.value = el.scrollTop
  // 快滚到某个已展开容器的末尾时,提前把它的下一页取来
  const limit = Math.floor(el.scrollTop / ROW) + Math.ceil(el.clientHeight / ROW) + 120
  for (const e of openMore) if (e.end < limit && !e.node.loading) void loadMore(tab.value, e.node)
}
watch(() => visible.value.length, () => onScroll())

async function loadMore(t: Tab, n: Node, quiet = false) {
  if (!n.children || !t.docId) return
  n.loading = true
  try {
    const res = await invoke<{ rows: Row[]; more: boolean }>('doc_rows', { id: t.docId, container: n.row.start, pageIndex: Math.floor(n.children.length / PAGE) })
    for (const r of res.rows) n.children.push(makeNode(r, n.depth + 1))
    n.more = res.more && res.rows.length > 0
    if (quiet) { await expandShallow(t, n.children.slice(-res.rows.length)); return }
    await expandShallow(t, n.children.slice(-res.rows.length))
    rebuild()
  } catch (e) {
    ;(window as any).__jsonicReport?.(`[loadMore failed] 容器=${n.row.start} 层=${n.depth} ${String(e)}`)
    say(String(e), false)
  } finally { n.loading = false }
}
/** 把默认展开的那一层(depth < 2)的容器子项加载出来,否则它们是展开状态却没有内容 */
async function expandShallow(t: Tab, nodes: Node[]) {
  await Promise.all(nodes.filter(n => isContainer(n) && n.depth < 2).map(n => ensureChildren(t, n, true)))
}
// quiet:不逐个重建可见行。由外层操作结束后统一重建一次。
// 否则取一页 200 个子项会触发 200 次整棵树的重建,文档一大就慢得像卡死。
async function ensureChildren(t: Tab, n: Node, quiet = false) {
  if (n.children === null) { n.children = []; await loadMore(t, n, quiet) }
}
async function toggle(n: Node) {
  if (!isContainer(n)) return
  n.open = !n.open
  if (n.open) await ensureChildren(tab.value, n)
  rebuild()
}
// ---------- 全部展开:每次往下展开一层,节点总数有上限 ----------
/** 节点数上限。每个节点在界面进程里约占 117 字节,20 万个约 23MB。 */
const EXPAND_BUDGET = 200_000
/** 一批同时发出的加载请求数。 */
const EXPAND_CONCURRENCY = 32

function countNodes(n: Node): number {
  return 1 + (n.children?.reduce((sum, c) => sum + countNodes(c), 0) ?? 0)
}

/** 把一个容器的所有分页都取完(通常容器不到 200 个子项,一次就够)。 */
async function loadAllPages(t: Tab, n: Node) {
  if (n.children === null) n.children = []
  while (n.more) {
    const before = n.children.length
    await loadMore(t, n, true)
    if (n.children.length === before) break
  }
}

/**
 * 把「已经展开的容器里面、还没展开的容器」全部展开,也就是整体往下多展开一层。
 * 累计节点数超过上限时停下来并提示;再点一次会先确认,确认后继续展开下一层。
 */
async function expandOneLevel() {
  const t = tab.value
  if (!t?.docId || !t.root) return
  // 已经展开、但后面还有分页没取来的容器(openMore 由 rebuild() 按树的先后顺序维护)
  let total = countNodes(t.root)
  if (total > EXPAND_BUDGET && !confirm(tr.value.expandConfirm(total, EXPAND_BUDGET))) return
  say(tr.value.expanding)
  let stopped = false
  // 第一步:把已展开容器里还没取来的分页取完。它们是同一层里靠后的兄弟项,不取就不算「全部」
  for (const { node } of openMore) {
    while (node.more && !stopped) {
      const before = node.children?.length ?? 0
      await loadMore(t, node, true)
      // 新取来的子项连同它们已经加载的后代一起计入
      for (const c of node.children!.slice(before)) total += countNodes(c)
      if (total > EXPAND_BUDGET) stopped = true
    }
    if (stopped) break
  }
  // 第二步:把还没展开的容器展开,也就是整体往下多展开一层
  const frontier: Node[] = []
  const walk = (n: Node) => {
    if (!isContainer(n)) return
    if (!n.open) { frontier.push(n); return }
    n.children?.forEach(walk)
  }
  walk(t.root)
  const level = frontier[0]?.depth ?? 0
  if (!stopped && frontier.length) {
    for (let i = 0; i < frontier.length; i += EXPAND_CONCURRENCY) {
      const batch = frontier.slice(i, i + EXPAND_CONCURRENCY)
      await Promise.all(batch.map(n => loadAllPages(t, n)))
      for (const n of batch) {
        n.open = true
        // 容器自己已经算过,这里只加它新显示出来的子项及其后代
        total += countNodes(n) - 1
        if (total > EXPAND_BUDGET) { stopped = true; break }
      }
      if (stopped) break
    }
  }
  total = countNodes(t.root)
  rebuild()
  const left = (() => { const rest: Node[] = []; const w = (n: Node) => { if (isContainer(n)) { if (!n.open) rest.push(n); else n.children?.forEach(w) } }; w(t.root); return rest.length })()
  say(stopped
    ? tr.value.expandStop(EXPAND_BUDGET, total)
    : left ? tr.value.expandLevel(level + 1, total) : tr.value.expandAll(total), true, t)
}

function collapseAll() {
  const t = tab.value
  if (!t?.root) return
  const walk = (n: Node) => { if (isContainer(n)) { n.open = false; n.children?.forEach(walk) } }
  walk(t.root)
  t.root.open = true
  resetHits(t); rebuild(); say(''); nextTick(resetScroll)
}

// ---------- 打开:文件 / 粘贴 / 请求 ----------
async function openPath(path: string) {
  try { await adopt(await invoke<DocR>('open_path', { path })) } catch (e) { say(String(e), false) }
}
/** 「去转义」:只把输入区里包在字符串中的 JSON 剥出来,结果放回输入区,不展开成树 */
async function unescapeInput() {
  const t = tab.value
  if (!t.input.trim()) return say(tr.value.needInput, false)
  try {
    const r = await invoke<{ text: string; layers: number }>('unescape_text', { text: t.input })
    t.input = r.text
    say(tr.value.unescaped(r.layers))
  } catch (e) { say(String(e), false) }
}
async function pasteOpen() {
  const t = tab.value
  // 压缩视图下点「格式化」,输入区没变过 = 回到树视图。要先判断这一条:
  // 通过请求打开的文档,输入区里是地址,下面的拦截会让它回不到树视图
  if (formatAction(t) === 'tree') {
    t.compact = null
    rebuild()
    await nextTick(resetScroll)
    return say(tr.value.backToTree)
  }
  // 输入区里是地址或 curl 命令时不去解析,它们归「发送请求」管;否则粘贴进来会立刻报语法错误并顶掉正在看的内容
  if (/^(https?:\/\/|curl\s)/i.test(t.input.trim())) return
  if (!t.input.trim()) return say(t.docId ? tr.value.alreadyTree : tr.value.needInput, false)
  try {
    await adopt(await invoke<DocR>('open_text', { text: t.input, label: tr.value.pasted }))
  } catch (e) { say(String(e), false) }
}
async function request(spec: Spec, label: string) {
  say(tr.value.requesting)
  try {
    await adopt(await invoke<DocR>('open_request', { spec, follow: true, label })) // 请求始终跟随重定向
  } catch (e) { say(String(e), false) }
}
/** 输入区里是一个 http(s) 地址:按 GET 发送,不带请求头和请求体 */
async function sendGet(url: string) {
  await request({ method: 'GET', url, headers: [], body: null }, `GET ${url}`)
}
/** 「发送请求」:输入区是 http(s) 地址就发 GET,是 curl 命令就按命令发 */
async function send() {
  const input = tab.value.input.trim()
  if (/^https?:\/\//.test(input)) return sendGet(input)
  if (/^\s*curl\s/i.test(input)) return sendCurl(input)
  return say(tr.value.needRequest, false)
}
async function sendCurl(text: string) {
  let spec: Spec
  try { spec = await invoke<Spec>('parse_curl_cmd', { text }) } catch (e) { return say(String(e), false) }
  if (spec.method !== 'GET' && !confirm(tr.value.confirmMethod(spec.method, spec.url))) return
  tab.value.input = text
  await request(spec, `${spec.method} ${spec.url}`)
}

// ---------- 输入区与结果区的分割条 ----------
/** 输入区占的百分比。默认左右各半,可拖到 30% ~ 70%。 */
const split = ref(50)
const splitEl = ref<HTMLElement | null>(null)
const SPLIT_MIN = 30
const SPLIT_MAX = 70
function startDrag(e: PointerEvent) {
  const el = splitEl.value
  if (!el) return
  e.preventDefault()
  const rect = el.getBoundingClientRect()
  const move = (ev: PointerEvent) => {
    const pct = ((ev.clientX - rect.left) / rect.width) * 100
    split.value = Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, Math.round(pct)))
  }
  const up = () => {
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', up)
    document.body.classList.remove('resizing')
    localStorage.setItem('jsonic-split', String(split.value))
  }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', up)
  // 拖动过程中禁用文本选择,否则鼠标划过文字会选中一片
  document.body.classList.add('resizing')
}

// ---------- 格式化结果:复制 / 压缩 ----------
/** 把当前文档格式化(或压缩成单行)。copy 为 true 时写进剪贴板。出错时提示并返回 null。 */
async function runFormat(compact: boolean, copy: boolean) {
  const t = tab.value
  if (!t?.docId) { say(tr.value.noContent, false); return null }
  say(compact ? tr.value.compacting : tr.value.formatting)
  try {
    return await invoke<{ path: string; size: number; copied: boolean; preview: string; elapsed_ms: string }>('doc_format', { id: t.docId, indent: '2', compact, copy })
  } catch (e) { say(String(e), false); return null }
}
/** 「压缩」:把结果区换成单行视图,不动剪贴板 */
async function minify() {
  const t = tab.value
  const r = await runFormat(true, false)
  if (!r || !t) return
  t.compact = r.preview
  say(tr.value.minified(fmtBytes(r.size), r.elapsed_ms))
}
/** 「复制」:格式化后写进剪贴板;压缩视图下复制的是压缩后的单行结果 */
async function copyJson() {
  const compact = tab.value?.compact !== null
  const r = await runFormat(compact, true)
  if (!r) return
  const size = fmtBytes(r.size)
  say(r.copied ? tr.value.copied(compact, size, r.elapsed_ms) : tr.value.tooBig(size, r.path), r.copied)
}

// ---------- 搜索 ----------
const query = ref('')
const regexOn = ref(false)
const ignoreOn = ref(false)
/** 当前搜索条件的指纹,用来判断已有结果是不是过期的 */
const searchKey = () => `${query.value.trim()}\u0000${regexOn.value}\u0000${ignoreOn.value}`
async function doSearch(dir: 1 | -1) {
  const t = tab.value
  if (!t?.docId) return
  const q = query.value.trim()
  if (!q) { resetHits(t); rebuild(); return say('', true, t) }
  say(tr.value.searching, true, t)
  try {
    const r = await invoke<{ offsets: number[]; truncated: boolean; elapsed_ms: number }>('doc_search', { id: t.docId, query: q, regex: regexOn.value, ignoreCase: ignoreOn.value })
    t.hits = r.offsets; t.searched = searchKey(); t.truncated = r.truncated; t.hitPos = -1; t.hitStarts = new Set<number>(); t.curStart = -1
    if (!t.hits.length) { rebuild(); return say(tr.value.notFound(q, r.elapsed_ms), true, t) }
    await goto(t, dir > 0 ? 0 : t.hits.length - 1, q, r.elapsed_ms)
  } catch (e) { say(String(e), false, t) }
}
/** 应用版本号,来自 Rust 这边 Cargo.toml 里的版本 */
const version = ref('')
/** 比当前版本更新的 release 号;空字符串表示没有可提示的更新 */
const newer = ref('')
/** 每次启动问一次 GitHub。这次没问到,下次打开再试。 */
async function checkUpdate() {
  try {
    const r = await fetch('https://api.github.com/repos/tangwan/Jsonic/releases/latest', { headers: { Accept: 'application/vnd.github+json' } })
    if (!r.ok) return
    const tag = String((await r.json()).tag_name ?? '')
    if (isNewerVersion(tag, version.value)) newer.value = tag.replace(/^v/i, '')
  } catch { /* 离线或没有 release 就不提示 */ }
}
/** 用系统浏览器打开项目主页,「关于」里的 GitHub 图标在用 */
async function openHome() {
  try { await invoke('open_home') } catch (e) { say(String(e), false) }
}
async function openRelease() {
  try { await invoke('open_release') } catch (e) { say(String(e), false) }
}
/** 复制单个节点(容器或标量)的完整 JSON,折叠的子项也会带上 */
async function copyNode(n: Node) {
  try {
    const r = await invoke<{ size: number }>('copy_node', { id: tab.value!.docId, start: n.row.start })
    say(tr.value.nodeCopied(fmtBytes(r.size)))
  } catch (e) { say(String(e), false) }
}
/** 「上一个 / 下一个」:在已有的搜索结果里前后走一格,不重新搜索 */
function step(dir: 1 | -1) {
  const t = tab.value
  // 还没搜过、被折叠清掉了,或者改了关键词 / 正则 / 忽略大小写:旧结果作废,先搜一次
  // 关键词清空了也要走搜索,由它清掉旧的高亮
  if (!query.value.trim() || !t?.hits.length || t.searched !== searchKey()) return doSearch(dir)
  const i = t.hitPos + dir
  if (i < 0 || i >= t.hits.length) return say(tr.value.hitEnd(dir > 0))
  void goto(t, i, query.value.trim())
}
async function goto(t: Tab, i: number, q: string, ms?: number) {
  const tv = settings.lang === 'en' ? en : zh // 参数 t 是标签,这里换个名字取文案
  t.hitPos = i
  const hitText = `${t.hitPos + 1} / ${t.hits.length}${t.truncated ? tv.hitTrunc : ''}`
  try {
    const path = await invoke<{ container: number; index: number; start: number }[]>('doc_locate', { id: t.docId, container: t.root!.row.start, offset: t.hits[i] })
    if (!path.length) { rebuild(); return say(tv.noNode(t.hitPos + 1), true, t) }
    let node: Node = t.root!
    for (let k = 0; k < path.length; k++) {
      const st = path[k]
      await ensureChildren(t, node)
      while (node.children!.length <= st.index && node.more) await loadMore(t, node)
      const child = node.children![st.index]
      if (!child) break
      if (k < path.length - 1) child.open = true
      node = child
    }
    t.hitStarts.add(node.row.start); t.curStart = node.row.start
    rebuild()
    await nextTick()
    if (tree.value) tree.value.scrollTop = Math.max(0, (offsetOf(node) - 10) * ROW)
    say(tv.hitFound(q, hitText, ms), true, t)
  } catch (e) { say(String(e), false, t) }
}
const rowClass = (n: Node) => { const t = tab.value; return t.hitStarts.has(n.row.start) ? (n.row.start === t.curStart ? 'row cur' : 'row hit') : 'row' }

// ---------- 分组与保存的请求 ----------
const store = reactive<{ groups: string[]; requests: Saved[] }>({ groups: [], requests: [] })
const closedGroups = reactive(new Set<string>())
const selectedReq = ref(0)
const SAMPLE_CURL = `curl -X POST 'https://api.example.com/orders/search' -H 'Content-Type: application/json' --data-raw '{"page":1}'`
async function loadStore() {
  try {
    const v = await invoke<{ groups: string[]; requests: Saved[] } | null>('store_load', { name: 'requests' })
    if (v?.requests) { store.groups = v.groups || []; store.requests = v.requests }
  } catch { /* 首次启动没有配置文件 */ }
  saveStore()
}
const saveStore = () => invoke('store_save', { name: 'requests', value: { groups: store.groups, requests: store.requests } }).catch(() => {})
const groupList = computed(() => [...new Set([...store.groups, ...store.requests.map(r => r.group)])].sort((a, b) => Number(isUngrouped(a)) - Number(isUngrouped(b))))
const reqsOf = (g: string) => store.requests.filter(r => (isUngrouped(r.group) && isUngrouped(g)) || r.group === g)
async function pick(r: Saved) {
  selectedReq.value = r.id
  // 只把内容填进输入区,不自动发送;要发得自己点「发送请求」
  tab.value.input = r.kind === 'GET' ? r.url : r.curl
}

// ---------- 弹窗(保存请求 / 新建分组 / 重命名 / 修改) ----------
const modal = reactive({ show: false, title: '', label: '', name: '', withGroup: false, group: '', ok: (_n: string, _g: string) => {} })
function ask(title: string, label: string, o: { name?: string; withGroup?: boolean; ok: (n: string, g: string) => void }) {
  Object.assign(modal, { show: true, title, label, name: o.name || '', withGroup: !!o.withGroup, group: groupList.value[0] || tr.value.ungrouped, ok: o.ok })
}
function modalOk() {
  const n = modal.name.trim()
  if (!n) return say(tr.value.nameEmpty, false)
  modal.show = false
  modal.ok(n, modal.group)
}
function saveCurrent() {
  const t = tab.value
  const input = t.input.trim(), isCurl = /^curl\s/i.test(input), url = /^https?:\/\//.test(input) ? input : ''
  if (!isCurl && !/^https?:\/\//.test(url)) return say(tr.value.askNeedInput, false)
  ask(isCurl ? tr.value.saveCurl : tr.value.saveGET, tr.value.reqName, {
    name: isCurl ? '' : url, withGroup: true,
    ok: (name, group) => {
      const r: Saved = { id: Date.now(), name, group, kind: isCurl ? 'CURL' : 'GET', url: isCurl ? '' : url, curl: isCurl ? input : '' }
      store.requests.push(r); selectedReq.value = r.id; saveStore(); say(tr.value.savedTo(group))
    },
  })
}
function addGroup(name: string) {
  if (groupList.value.includes(name)) return say(tr.value.groupExists(name), false)
  store.groups.push(name); saveStore()
}
function renameGroup(old: string, name: string) {
  if (name === old) return
  if (groupList.value.includes(name)) return say(tr.value.groupExists(name), false)
  store.groups = store.groups.map(g => (g === old ? name : g))
  store.requests.forEach(r => { if (r.group === old) r.group = name })
  saveStore()
}
function deleteGroup(g: string) {
  if (!confirm(tr.value.delGroup(g, tr.value.ungrouped))) return
  store.groups = store.groups.filter(x => x !== g)
  store.requests.forEach(r => { if (r.group === g) r.group = tr.value.ungrouped })
  saveStore()
}

// ---------- 设置:主题与主题色 ----------
const ACCENTS = ['#ff8b66', '#fe2857', '#b99bf8', '#57c794', '#3574f0']
const settings = reactive({ mode: 'system' as ThemeMode, acc: ACCENTS[0], lang: 'zh' as 'zh' | 'en' })
const showSettings = ref(false)
const sysDark = matchMedia('(prefers-color-scheme: dark)')
let themeSeq = 0
function applyDomTheme(isLight: boolean) {
  document.documentElement.classList.toggle('light', isLight)
}
async function syncWindowTheme(mode: ThemeMode) {
  const seq = ++themeSeq
  const native = toNativeTheme(mode)
  if (native !== null) applyDomTheme(resolveIsLight(mode, null, sysDark.matches))
  try {
    const win = getCurrentWindow()
    await win.setTheme(native)
    if (seq !== themeSeq) return
    if (mode === 'system') {
      const actual = await win.theme()
      if (seq === themeSeq) applyDomTheme(resolveIsLight(mode, actual, sysDark.matches))
    }
  } catch {
    // 非 Tauri 环境(例如直接在浏览器里开发)没有原生窗口,回退到媒体查询
    if (seq === themeSeq) applyDomTheme(resolveIsLight(mode, null, sysDark.matches))
  }
}
function applySettings() {
  document.documentElement.style.setProperty('--acc', settings.acc)
  localStorage.setItem('jsonic-settings', JSON.stringify(settings))
  void syncWindowTheme(settings.mode)
}
sysDark.addEventListener('change', () => {
  if (settings.mode === 'system') applyDomTheme(resolveIsLight('system', null, sysDark.matches))
})

// 给自动化验证用的调试入口:只读地暴露内部状态,不影响功能
;(window as any).__jsonicDebug = { tabs, cur, countNodes, rebuild }

let unlistenTabAction: UnlistenFn | null = null

// ---------- 启动 ----------
onMounted(async () => {
  // 捕获阶段监听,避免输入区或 WebView 默认快捷键抢先消费 Ctrl+N / Ctrl+W
  addEventListener('keydown', onWindowKey, true)
  try {
    unlistenTabAction = await listen<TabKeyAction>('tab-action', ({ payload }) => {
      if (payload === 'new' || payload === 'close') handleTabAction(payload)
    })
  } catch { /* 非 Tauri 环境没有原生菜单事件 */ }
  try { Object.assign(settings, JSON.parse(localStorage.getItem('jsonic-settings') || '{}')) } catch { /* 配置损坏则用默认值 */ }
  settings.mode = normalizeThemeMode(settings.mode)
  if (!ACCENTS.includes(settings.acc)) settings.acc = ACCENTS[0]
  if (settings.lang !== 'en') settings.lang = 'zh'
  applySettings()
  const saved = Number(localStorage.getItem('jsonic-split'))
  if (saved >= SPLIT_MIN && saved <= SPLIT_MAX) split.value = saved
  await loadStore()
  invoke<string>('app_version').then(v => { version.value = v; void checkUpdate() }).catch(() => {})
  // 通过命令行参数在启动时打开的文件,由 Rust 侧暂存,前端加载完再来取
  const startup = await invoke<DocR | null>('take_startup_document')
  if (startup) await adopt(startup)
  try {
    await getCurrentWebview().onDragDropEvent(e => { if (e.payload.type === 'drop' && e.payload.paths.length) void openPath(e.payload.paths[0]) })
  } catch { /* 非 Tauri 环境(例如直接在浏览器里开发)没有拖拽事件 */ }
  try {
    await getCurrentWindow().onThemeChanged(({ payload }) => {
      if (settings.mode === 'system') applyDomTheme(resolveIsLight('system', payload, sysDark.matches))
    })
  } catch { /* 非 Tauri 环境没有原生窗口主题变化事件 */ }
  watch(tree, (el, _old, stop) => {
    if (!el) return
    stop()
    new ResizeObserver(e => { height.value = e[0].contentRect.height }).observe(el)
  }, { flush: 'post' })
})
onUnmounted(() => {
  removeEventListener('keydown', onWindowKey, true)
  unlistenTabAction?.()
})
</script>

<template>
  <div class="app" @click="showSettings = false; tabMenu = null" @contextmenu="tabMenu = null">
    <!-- 左侧:请求分组 -->
    <aside class="side">
      <h4>{{ tr.reqGroups }}</h4>
      <div id="sideList">
        <template v-for="g in groupList" :key="g">
          <div class="sgroup" @click="closedGroups.has(g) ? closedGroups.delete(g) : closedGroups.add(g)">
            <span class="nm">{{ closedGroups.has(g) ? '› ' : '∨ ' }}{{ isUngrouped(g) ? tr.ungrouped : g }} <span class="dim">({{ reqsOf(g).length }})</span></span>
            <span class="x" :title="tr.renameGroup" @click.stop="ask(tr.renameGroup, tr.groupName, { name: g, ok: n => renameGroup(g, n) })">✎</span>
            <span v-if="!isUngrouped(g)" class="x" :title="tr.delGroupTip" @click.stop="deleteGroup(g)">×</span>
          </div>
          <template v-if="!closedGroups.has(g)">
            <div v-for="r in reqsOf(g)" :key="r.id" class="sitem" :class="{ on: r.id === selectedReq }" @click="pick(r)">
              <span class="mth">{{ r.kind }}</span><span class="nm2" :title="r.name">{{ r.name }}</span>
              <span class="x" :title="tr.edit" @click.stop="ask(tr.editReq, tr.reqName, { name: r.name, withGroup: true, ok: (n, gr) => { r.name = n; r.group = gr; saveStore() } })">✎</span>
              <span class="x" :title="tr.del" @click.stop="confirm(tr.delReq(r.name)) && (store.requests = store.requests.filter(x => x !== r)) && saveStore()">×</span>
            </div>
          </template>
        </template>
        <div v-if="!groupList.length" class="empty">{{ tr.noGroups }}</div>
      </div>
      <div class="sadd" @click="ask(tr.addGroup, tr.groupName, { ok: addGroup })">＋ {{ tr.addGroup }}</div>
      <div class="sfoot" :class="{ on: showSettings }" @click.stop="showSettings = !showSettings">⚙ {{ tr.settings }}<span v-if="newer" class="dot"></span></div>
    </aside>

    <main class="main">
      <!-- 标签页 -->
      <div class="tabs">
        <div v-for="(t, i) in tabs" :key="i" class="tab" :class="{ on: i === cur }" :title="t.title || tr.blank" @click="switchTo(i)" @contextmenu.prevent.stop="openTabMenu($event, i)">
          <span class="tn">{{ t.title || tr.blank }}</span><span class="x" :title="closeTabTitle" @click.stop="applyTabClose(i, 'one')">×</span>
        </div>
        <div class="tab add" :title="newTabTitle" @click="newTab">＋</div>
      </div>

      <!-- 格式化、复制、发请求、保存请求与搜索 -->
      <div class="bar">
        <button class="pri" @click="pasteOpen()">{{ tr.fmt }}</button>
        <button @click="unescapeInput">{{ tr.unescFmt }}</button>
        <button @click="minify" :disabled="!tab?.docId">{{ tr.compact }}</button>
        <button @click="collapseAll">{{ tr.collapse }}</button>
        <button @click="expandOneLevel" :disabled="!tab?.docId">{{ tr.expand }}</button>
        <button @click="copyJson" :disabled="!tab?.docId" :title="tr.copyTip">{{ tr.copyJson }}</button>
        <button @click="send">{{ tr.sendCurl }}</button>
        <button @click="saveCurrent">{{ tr.saveReq }}</button>
        <input v-model="query" class="grow" :placeholder="tr.searchPh" @keydown.enter.prevent="step($event.shiftKey ? -1 : 1)">
        <label class="dim"><input v-model="regexOn" type="checkbox"> {{ tr.regex }}</label>
        <label class="dim"><input v-model="ignoreOn" type="checkbox"> {{ tr.ignoreCase }}</label>
        <button @click="step(-1)">{{ tr.prev }}</button><button @click="step(1)">{{ tr.next }}</button>
      </div>

      <!-- 输入区与 JSON 树 -->
      <div ref="splitEl" class="split">
        <textarea ref="inputEl" :style="{ flex: 'none', width: split + '%' }" :value="tab?.input" @input="tab && (tab.input = ($event.target as HTMLTextAreaElement).value)" @paste="setTimeout(() => pasteOpen(), 0)" spellcheck="false" :placeholder="tr.inputPh"></textarea>
        <div class="splitter" :title="tr.splitTip" @pointerdown="startDrag"></div>
        <section class="pane">
          <pre v-if="tab?.compact !== null" class="raw">{{ tab.compact }}<span class="dim">

{{ tr.rawNote }}</span></pre>
          <div v-else-if="tab?.error" class="notice err">{{ tr.syntaxErr }} {{ tab.error }}</div>
          <div v-else ref="tree" class="tree" @scroll="onScroll">
            <div v-if="!tab?.docId" class="notice">{{ tr.emptyHint }}</div>
            <div :style="{ height: Math.max(0, Math.floor(top / ROW) - 5) * ROW + 'px' }"></div>
            <div v-for="n in slice" :key="n.row.start" :class="rowClass(n)" :style="{ paddingLeft: n.depth * 16 + 'px' }" :title="n.row.preview">
              <span class="caret" :class="{ box: isContainer(n) }" @click="toggle(n)">{{ isContainer(n) ? (n.open ? '−' : '+') : '' }}</span><span class="rt">
              <span v-if="n.row.key !== null" class="k">{{ n.row.key }}</span><span v-if="n.row.key !== null">: </span>
              <template v-if="n.row.kind === 'object'">{{ n.open ? '{' : '{…}' }}<button class="cp" @click.stop="copyNode(n)">{{ tr.copy }}</button></template>
              <template v-else-if="n.row.kind === 'array'">{{ n.open ? '[' : '[…]' }}<button class="cp" @click.stop="copyNode(n)">{{ tr.copy }}</button></template>
              <span v-else-if="n.row.kind === 'string'" class="s">{{ n.row.preview }}</span>
              <span v-else-if="n.row.kind === 'number'" class="n">{{ n.row.preview }}</span>
              <span v-else-if="n.row.kind === 'close'" class="b">{{ n.row.preview }}</span>
              <span v-else class="b">{{ n.row.preview }}</span>
              <span v-if="n.loading" class="dim"> …</span></span>
            </div>
            <div :style="{ height: Math.max(0, visible.length - Math.max(0, Math.floor(top / ROW) - 5) - slice.length) * ROW + 'px' }"></div>
          </div>
        </section>
      </div>

      <div class="status"><span :class="{ err: !statusOk, okc: statusOk && status }">{{ status }}</span><span v-if="tab?.docId">{{ tab.title }} · {{ fmtBytes(tab.bytes) }}</span></div>

      <!-- 设置面板 -->
      <div v-if="showSettings" class="settings show" @click.stop>
        <h5>{{ tr.theme }}</h5>
        <div class="seg">
          <button v-for="m in ['light', 'dark', 'system'] as const" :key="m" :class="{ on: settings.mode === m }" @click="settings.mode = m; applySettings()">{{ tr.modes[m] }}</button>
        </div>
        <h5>{{ tr.lang }}</h5>
        <div class="seg"><button v-for="l in ['zh', 'en'] as const" :key="l" :class="{ on: settings.lang === l }" @click="settings.lang = l; applySettings()">{{ NATIVE[l] }}</button>
        </div>
        <h5>{{ tr.accentTitle }}</h5>
        <div class="swatches"><button v-for="c in ACCENTS" :key="c" class="sw" :class="{ on: settings.acc === c }" :style="{ background: c }" @click="settings.acc = c; applySettings()"></button></div>
        <h5>{{ tr.about }}</h5>
        <div class="ver">Jsonic{{ version ? ' v' + version : '' }}</div>
        <div class="ghrow">
          <button class="gh" title="https://github.com/tangwan/Jsonic" @click="openHome"><svg width="30" height="30" viewBox="0 0 16 16" fill="currentColor" aria-label="GitHub"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></svg></button>
          <button v-if="newer" class="upd" title="https://github.com/tangwan/Jsonic/releases/latest" @click="openRelease">{{ tr.updateHint(newer) }}</button>
        </div>
      </div>
    </main>

    <div v-if="tabMenu" ref="tabMenuEl" class="tabmenu" :style="{ left: tabMenu.x + 'px', top: tabMenu.y + 'px' }" @click.stop @contextmenu.prevent>
      <button @click="applyTabClose(tabMenu.i, 'one')">{{ tr.closeThis }}</button>
      <button :disabled="tabMenu.i >= tabs.length - 1" @click="applyTabClose(tabMenu.i, 'right')">{{ tr.closeRight }}</button>
      <button :disabled="tabMenu.i === 0" @click="applyTabClose(tabMenu.i, 'left')">{{ tr.closeLeft }}</button>
      <button @click="applyTabClose(tabMenu.i, 'all')">{{ tr.closeAll }}</button>
    </div>

    <!-- 弹窗 -->
    <div class="modal" :class="{ show: modal.show }" @click.self="modal.show = false"><div class="box">
      <b>{{ modal.title }}</b>
      <label>{{ modal.label }}</label><input v-model="modal.name" @keydown.enter.prevent="modalOk">
      <template v-if="modal.withGroup"><label>{{ tr.inGroup }}</label><select v-model="modal.group"><option v-for="g in groupList" :key="g">{{ g }}</option></select></template>
      <div class="btns"><button @click="modal.show = false">{{ tr.cancel }}</button><button class="pri" @click="modalOk">{{ tr.ok }}</button></div>
    </div></div>
  </div>
</template>
