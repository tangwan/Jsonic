<!-- Jsonic 主界面:分组侧栏、多标签、JSON 树(按页加载)、搜索、请求栏、设置 @author tangwan created on 2026-11-28 -->
<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { computed, nextTick, onMounted, reactive, ref, watch } from 'vue'

type Row = { index: number; key: string | null; kind: string; start: number; preview: string }
type Node = { row: Row; depth: number; children: Node[] | null; more: boolean; open: boolean; loading: boolean }
type DocR = { id: number; label: string; bytes: number; root_kind: string; container: number; rows: Row[]; error: string | null; unescape_layers: number; status: number | null; elapsed_ms: number }
type Spec = { method: string; url: string; headers: [string, string][]; body: string | null }
type Saved = { id: number; name: string; group: string; kind: 'GET' | 'CURL'; url: string; curl: string }
type Tab = {
  docId: number; title: string; bytes: number; root: Node | null; input: string; url: string; error: string | null
  compact: string | null; hits: number[]; hitPos: number; hitStarts: Set<number>; curStart: number; truncated: boolean
}

const PAGE = 200
const ROW = 22
const UNGROUPED = '未分组'
const isContainer = (n: Node) => n.row.kind === 'object' || n.row.kind === 'array'

// ---------- 状态栏提示 ----------
const status = ref('')
const statusOk = ref(true)
function say(msg: string, ok = true) { status.value = msg; statusOk.value = ok }
const fmtBytes = (b: number) => b >= 1 << 30 ? `${(b / (1 << 30)).toFixed(2)} GB` : b >= 1 << 20 ? `${(b / (1 << 20)).toFixed(2)} MB` : `${(b / 1024).toFixed(1)} KB`

// ---------- 标签页 ----------
const tabs = ref<Tab[]>([])
const cur = ref(0)
const tab = computed(() => tabs.value[cur.value])
function blankTab(): Tab {
  return reactive({ docId: 0, title: `标签 ${tabs.value.length + 1}`, bytes: 0, root: null, input: '', url: '', error: null, compact: null, hits: [], hitPos: -1, hitStarts: new Set<number>(), curStart: -1, truncated: false })
}
function makeNode(row: Row, depth: number): Node { // 与原型一致:前两层(根和它的直接子项)默认展开
  return reactive({ row, depth, children: null, more: true, open: depth < 2, loading: false }) }
function newTab() { tabs.value.push(blankTab()); cur.value = tabs.value.length - 1; rebuild() }
async function closeTab(i: number) {
  const t = tabs.value[i]
  if (t.docId) invoke('close_document', { id: t.docId }).catch(() => {})
  tabs.value.splice(i, 1)
  if (!tabs.value.length) return newTab()
  cur.value = Math.min(i, tabs.value.length - 1)
  rebuild()
}
// 启动时就放一个空标签,保证任何一次渲染都有当前标签
tabs.value.push(blankTab())

function switchTo(i: number) { cur.value = i; query.value = ''; rebuild(); nextTick(resetScroll) }
function resetHits(t: Tab) { t.hits = []; t.hitPos = -1; t.curStart = -1; t.hitStarts = new Set<number>(); t.truncated = false }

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
  resetHits(t)
  await expandShallow(t, root.children)
  rebuild(); nextTick(resetScroll)
  const extra = d.error ? '' : ` · 首屏 ${d.elapsed_ms} ms` + (d.unescape_layers ? ` · 去转义 ${d.unescape_layers} 层` : '')
  say(`${d.label} · ${fmtBytes(d.bytes)}${extra}`, !d.error)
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
    ;(window as any).__jsonicReport?.(`[loadMore失败] 容器=${n.row.start} 层=${n.depth} ${String(e)}`)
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
  if (total > EXPAND_BUDGET && !confirm(`已经有 ${total} 个节点,超过 ${EXPAND_BUDGET} 个的建议上限,全部展开会明显增加内存占用。\n仍要继续吗?`)) return
  say('正在展开…')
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
    ? `节点数超过 ${EXPAND_BUDGET} 个的上限,已停下,共 ${total} 个节点。再点一次可以继续。`
    : left ? `已展开到第 ${level + 1} 层,共 ${total} 个节点` : `已经全部展开,共 ${total} 个节点`)
}

function collapseAll() {
  const t = tab.value
  if (!t?.root) return
  const walk = (n: Node) => { if (isContainer(n)) { n.open = false; n.children?.forEach(walk) } }
  walk(t.root)
  t.root.open = true
  resetHits(t); rebuild(); say('')
}

// ---------- 打开:文件 / 粘贴 / 请求 ----------
async function openPath(path: string) {
  try { await adopt(await invoke<DocR>('open_path', { path })) } catch (e) { say(String(e), false) }
}
async function pasteOpen(force: boolean) {
  const t = tab.value
  // 压缩视图下点「格式化」或「去转义 + 格式化」= 回到树视图
  if (t.compact !== null && !t.input.trim()) {
    t.compact = null
    rebuild()
    await nextTick(resetScroll)
    return say('已回到树视图')
  }
  if (!t.input.trim()) return say(t.docId ? '当前内容已经是格式化的树视图' : '请先粘贴 JSON 文本,或打开一个文件', false)
  try {
    await adopt(await invoke<DocR>('open_text', { text: t.input, label: force ? '去转义结果' : '粘贴内容', forceUnescape: force }))
  } catch (e) { say(String(e), false) }
}
async function request(spec: Spec, label: string) {
  say('请求中…')
  try {
    await adopt(await invoke<DocR>('open_request', { spec, follow: settings.follow, label }))
    tab.value.url = spec.url
  } catch (e) { say(String(e), false) }
}
async function sendGet() {
  const u = tab.value.url.trim()
  if (!/^https?:\/\//.test(u)) return say('请输入 http(s):// 开头的 URL', false)
  await request({ method: 'GET', url: u, headers: [], body: null }, `GET ${u}`)
}
async function sendCurl(text: string) {
  if (!/^\s*curl\s/i.test(text)) return say('输入区里没有 curl 命令', false)
  let spec: Spec
  try { spec = await invoke<Spec>('parse_curl_cmd', { text }) } catch (e) { return say(String(e), false) }
  if (spec.method !== 'GET' && !confirm(`这是一个 ${spec.method} 请求,确定要发送吗?\n${spec.url}`)) return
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
async function format(compact: boolean) {
  const t = tab.value
  if (!t?.docId) return say('当前标签没有 JSON 内容', false)
  say(compact ? '压缩中…' : '格式化中…')
  try {
    const r = await invoke<{ path: string; size: number; copied: boolean; preview: string; elapsed_ms: string }>('doc_format', { id: t.docId, indent: '2', compact })
    const size = fmtBytes(r.size)
    if (compact) t.compact = r.preview
    say(r.copied ? `已${compact ? '压缩为单行并' : '格式化并'}复制到剪贴板 · ${size} · ${r.elapsed_ms} ms` : `结果 ${size} 超过 50MB,没有进剪贴板,已保存到 ${r.path}`, r.copied)
  } catch (e) { say(String(e), false) }
}

// ---------- 搜索 ----------
const query = ref('')
const regexOn = ref(false)
const ignoreOn = ref(false)
async function doSearch(dir: 1 | -1) {
  const t = tab.value
  if (!t?.docId) return
  const q = query.value.trim()
  if (!q) { resetHits(t); rebuild(); return say('') }
  say('搜索中…')
  try {
    const r = await invoke<{ offsets: number[]; truncated: boolean; elapsed_ms: number }>('doc_search', { id: t.docId, query: q, regex: regexOn.value, ignoreCase: ignoreOn.value })
    t.hits = r.offsets; t.truncated = r.truncated; t.hitPos = -1; t.hitStarts = new Set<number>(); t.curStart = -1
    if (!t.hits.length) { rebuild(); return say(`没有找到「${q}」· ${r.elapsed_ms} ms`) }
    await goto(t, dir > 0 ? 0 : t.hits.length - 1, q, r.elapsed_ms)
  } catch (e) { say(String(e), false) }
}
async function goto(t: Tab, i: number, q: string, ms?: number) {
  t.hitPos = i
  const hitText = `${t.hitPos + 1} / ${t.hits.length}${t.truncated ? '(结果过多已截断)' : ''}`
  try {
    const path = await invoke<{ container: number; index: number; start: number }[]>('doc_locate', { id: t.docId, container: t.root!.row.start, offset: t.hits[i] })
    if (!path.length) { rebuild(); return say(`第 ${t.hitPos + 1} 处没有对应的树节点(可能落在分隔符上)`) }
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
    say(`「${q}」${hitText}${ms !== undefined ? ` · ${ms} ms` : ''}`)
  } catch (e) { say(String(e), false) }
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
const groupList = computed(() => [...new Set([...store.groups, ...store.requests.map(r => r.group)])].sort((a, b) => Number(a === UNGROUPED) - Number(b === UNGROUPED)))
const reqsOf = (g: string) => store.requests.filter(r => r.group === g)
async function pick(r: Saved) {
  selectedReq.value = r.id
  tab.value.url = r.url
  tab.value.input = r.curl
  if (r.kind === 'GET') await sendGet()
  else await sendCurl(r.curl)
}

// ---------- 弹窗(保存请求 / 新建分组 / 重命名 / 修改) ----------
const modal = reactive({ show: false, title: '', label: '请求名称', name: '', withGroup: false, group: '', ok: (_n: string, _g: string) => {} })
function ask(title: string, label: string, o: { name?: string; withGroup?: boolean; ok: (n: string, g: string) => void }) {
  Object.assign(modal, { show: true, title, label, name: o.name || '', withGroup: !!o.withGroup, group: groupList.value[0] || UNGROUPED, ok: o.ok })
}
function modalOk() {
  const n = modal.name.trim()
  if (!n) return say('名称不能为空', false)
  modal.show = false
  modal.ok(n, modal.group)
}
function saveCurrent() {
  const t = tab.value
  const input = t.input.trim(), isCurl = /^curl\s/i.test(input), url = t.url.trim()
  if (!isCurl && !/^https?:\/\//.test(url)) return say('请先输入 URL,或在输入区粘贴 curl 命令', false)
  ask(isCurl ? '保存 curl 请求' : '保存 GET 请求', '请求名称', {
    name: isCurl ? '' : url, withGroup: true,
    ok: (name, group) => {
      const r: Saved = { id: Date.now(), name, group, kind: isCurl ? 'CURL' : 'GET', url: isCurl ? '' : url, curl: isCurl ? input : '' }
      store.requests.push(r); selectedReq.value = r.id; saveStore(); say(`已保存到「${group}」`)
    },
  })
}
function addGroup(name: string) {
  if (groupList.value.includes(name)) return say(`分组「${name}」已存在`, false)
  store.groups.push(name); saveStore()
}
function renameGroup(old: string, name: string) {
  if (name === old) return
  if (groupList.value.includes(name)) return say(`分组「${name}」已存在`, false)
  store.groups = store.groups.map(g => (g === old ? name : g))
  store.requests.forEach(r => { if (r.group === old) r.group = name })
  saveStore()
}
function deleteGroup(g: string) {
  if (!confirm(`删除分组「${g}」?组内请求将移到「${UNGROUPED}」`)) return
  store.groups = store.groups.filter(x => x !== g)
  store.requests.forEach(r => { if (r.group === g) r.group = UNGROUPED })
  saveStore()
}

// ---------- 设置:主题与主题色 ----------
const ACCENTS = ['#ff8b66', '#fe2857', '#b99bf8', '#57c794', '#3574f0']
const settings = reactive({ mode: 'system', acc: ACCENTS[0], follow: true })
const showSettings = ref(false)
const sysDark = matchMedia('(prefers-color-scheme: dark)')
function applySettings() {
  document.documentElement.classList.toggle('light', settings.mode === 'light' || (settings.mode === 'system' && !sysDark.matches))
  document.documentElement.style.setProperty('--acc', settings.acc)
  localStorage.setItem('jsonic-settings', JSON.stringify(settings))
}
sysDark.addEventListener('change', () => { if (settings.mode === 'system') applySettings() })

// 给自动化验证用的调试入口:只读地暴露内部状态,不影响功能
;(window as any).__jsonicDebug = { tabs, cur, countNodes, rebuild }

// ---------- 启动 ----------
onMounted(async () => {
  try { Object.assign(settings, JSON.parse(localStorage.getItem('jsonic-settings') || '{}')) } catch { /* 配置损坏则用默认值 */ }
  if (!ACCENTS.includes(settings.acc)) settings.acc = ACCENTS[0]
  applySettings()
  const saved = Number(localStorage.getItem('jsonic-split'))
  if (saved >= SPLIT_MIN && saved <= SPLIT_MAX) split.value = saved
  await loadStore()
  // 通过命令行参数在启动时打开的文件,由 Rust 侧暂存,前端加载完再来取
  const startup = await invoke<DocR | null>('take_startup_document')
  if (startup) await adopt(startup)
  try {
    await getCurrentWebview().onDragDropEvent(e => { if (e.payload.type === 'drop' && e.payload.paths.length) void openPath(e.payload.paths[0]) })
  } catch { /* 非 Tauri 环境(例如直接在浏览器里开发)没有拖拽事件 */ }
  watch(tree, (el, _old, stop) => {
    if (!el) return
    stop()
    new ResizeObserver(e => { height.value = e[0].contentRect.height }).observe(el)
  }, { flush: 'post' })
})
</script>

<template>
  <div class="app">
    <!-- 左侧:请求分组 -->
    <aside class="side">
      <h4>请求分组</h4>
      <div id="sideList">
        <template v-for="g in groupList" :key="g">
          <div class="sgroup" @click="closedGroups.has(g) ? closedGroups.delete(g) : closedGroups.add(g)">
            <span class="nm">{{ closedGroups.has(g) ? '› ' : '∨ ' }}{{ g }} <span class="dim">({{ reqsOf(g).length }})</span></span>
            <span class="x" title="重命名分组" @click.stop="ask('重命名分组', '分组名称', { name: g, ok: n => renameGroup(g, n) })">✎</span>
            <span v-if="g !== UNGROUPED" class="x" title="删除分组(组内请求移到「未分组」)" @click.stop="deleteGroup(g)">×</span>
          </div>
          <template v-if="!closedGroups.has(g)">
            <div v-for="r in reqsOf(g)" :key="r.id" class="sitem" :class="{ on: r.id === selectedReq }" @click="pick(r)">
              <span class="mth">{{ r.kind }}</span><span class="nm2" :title="r.name">{{ r.name }}</span>
              <span class="x" title="修改" @click.stop="ask('修改请求', '请求名称', { name: r.name, withGroup: true, ok: (n, gr) => { r.name = n; r.group = gr; saveStore() } })">✎</span>
              <span class="x" title="删除" @click.stop="confirm(`删除请求「${r.name}」?`) && (store.requests = store.requests.filter(x => x !== r)) && saveStore()">×</span>
            </div>
          </template>
        </template>
        <div v-if="!groupList.length" class="empty">还没有分组。保存请求时会自动创建。</div>
      </div>
      <div class="sadd" @click="ask('新增分组', '分组名称', { ok: addGroup })">＋ 新增分组</div>
      <div class="sfoot" :class="{ on: showSettings }" @click="showSettings = !showSettings">⚙ 设置</div>
    </aside>

    <main class="main" @click.self="showSettings = false">
      <!-- 标签页 -->
      <div class="tabs">
        <div v-for="(t, i) in tabs" :key="i" class="tab" :class="{ on: i === cur }" @click="switchTo(i)">
          {{ t.title }} <span class="x" @click.stop="closeTab(i)">×</span>
        </div>
        <div class="tab" @click="newTab">＋</div>
      </div>

      <!-- 格式化与搜索 -->
      <div class="bar">
        <button class="pri" @click="pasteOpen(false)">格式化</button>
        <button @click="pasteOpen(true)">去转义 + 格式化</button>
        <button @click="format(true)">压缩</button>
        <button @click="collapseAll">折叠</button>
        <button @click="expandOneLevel" :disabled="!tab?.docId">展开</button>
        <button @click="format(false)" :disabled="!tab?.docId" title="把当前标签的完整 JSON 格式化后复制到剪贴板">复制 JSON</button>
        <input v-model="query" class="grow" placeholder="搜索 key / 值,回车定位下一个" @keydown.enter.prevent="doSearch($event.shiftKey ? -1 : 1)">
        <label class="dim"><input v-model="regexOn" type="checkbox"> 正则</label>
        <label class="dim"><input v-model="ignoreOn" type="checkbox"> 忽略大小写</label>
        <button @click="doSearch(-1)">上一个</button><button @click="doSearch(1)">下一个</button>
      </div>

      <!-- 请求 -->
      <div class="bar">
        <input :value="tab?.url" @input="tab && (tab.url = ($event.target as HTMLInputElement).value)" class="grow" placeholder="https://api.example.com/data.json" @keydown.enter.prevent="sendGet">
        <button class="pri" @click="sendGet">发送 GET</button>
        <button @click="sendCurl(tab.input)">CURL发送</button>
        <input v-model="settings.follow" id="follow" type="checkbox" @change="applySettings"><label for="follow" class="dim">跟随重定向</label>
        <button @click="saveCurrent">保存请求</button>
      </div>

      <!-- 输入区与 JSON 树 -->
      <div ref="splitEl" class="split">
        <textarea :style="{ flex: 'none', width: split + '%' }" :value="tab?.input" @input="tab && (tab.input = ($event.target as HTMLTextAreaElement).value)" @paste="setTimeout(() => pasteOpen(false), 0)" spellcheck="false" placeholder="粘贴 JSON / 带转义的 JSON / curl 命令,然后点「格式化」;也可以把文件拖进窗口"></textarea>
        <div class="splitter" title="按住拖动调整两侧宽度(30% ~ 70%)" @pointerdown="startDrag"></div>
        <section class="pane">
          <pre v-if="tab?.compact !== null" class="raw">{{ tab.compact }}<span class="dim">

(只预览开头 64KB,完整结果已复制到剪贴板或保存到文件。再点「格式化」可回到树视图)</span></pre>
          <div v-else-if="tab?.error" class="notice err">JSON 有语法错误:{{ tab.error }}</div>
          <div v-else ref="tree" class="tree" @scroll="onScroll">
            <div v-if="!tab?.docId" class="notice">拖入文件、粘贴 JSON 或发送请求,结果会显示在这里。</div>
            <div :style="{ height: Math.max(0, Math.floor(top / ROW) - 5) * ROW + 'px' }"></div>
            <div v-for="n in slice" :key="n.row.start" :class="rowClass(n)" :style="{ paddingLeft: n.depth * 16 + 'px' }" :title="n.row.preview">
              <span class="caret" @click="toggle(n)">{{ isContainer(n) ? (n.open ? '∨ ' : '› ') : '' }}</span><span class="rt">
              <span v-if="n.row.key !== null" class="k">{{ n.row.key }}</span><span v-if="n.row.key !== null">: </span>
              <template v-if="n.row.kind === 'object'">{{ n.open ? '{' : '{…}' }}</template>
              <template v-else-if="n.row.kind === 'array'">{{ n.open ? '[' : '[…]' }}</template>
              <span v-else-if="n.row.kind === 'string'" class="s">{{ n.row.preview }}</span>
              <span v-else-if="n.row.kind === 'number'" class="n">{{ n.row.preview }}</span>
              <span v-else class="b">{{ n.row.preview }}</span>
              <span v-if="n.loading" class="dim"> …</span></span>
            </div>
            <div :style="{ height: Math.max(0, visible.length - Math.max(0, Math.floor(top / ROW) - 5) - slice.length) * ROW + 'px' }"></div>
          </div>
        </section>
      </div>

      <div class="status"><span :class="{ err: !statusOk, okc: statusOk && status }">{{ status }}</span><span v-if="tab?.docId">{{ tab.title }} · {{ fmtBytes(tab.bytes) }}</span></div>

      <!-- 设置面板 -->
      <div v-if="showSettings" class="settings show">
        <h5>主题</h5>
        <div class="seg">
          <button v-for="m in ['light', 'dark', 'system']" :key="m" :class="{ on: settings.mode === m }" @click="settings.mode = m; applySettings()">{{ { light: '浅色', dark: '深色', system: '跟随系统' }[m] }}</button>
        </div>
        <h5>主题色(JetBrains 风格)</h5>
        <div class="swatches"><button v-for="c in ACCENTS" :key="c" class="sw" :class="{ on: settings.acc === c }" :style="{ background: c }" @click="settings.acc = c; applySettings()"></button></div>
      </div>
    </main>

    <!-- 弹窗 -->
    <div class="modal" :class="{ show: modal.show }" @click.self="modal.show = false"><div class="box">
      <b>{{ modal.title }}</b>
      <label>{{ modal.label }}</label><input v-model="modal.name" @keydown.enter.prevent="modalOk">
      <template v-if="modal.withGroup"><label>所属分组</label><select v-model="modal.group"><option v-for="g in groupList" :key="g">{{ g }}</option></select></template>
      <div class="btns"><button @click="modal.show = false">取消</button><button class="pri" @click="modalOk">确定</button></div>
    </div></div>
  </div>
</template>
