// tabKeyAction 的自测:node src/tabKey.check.ts @author tangwan created on 2026-12-04
import { tabKeyAction, type KeyLike, type TabKeyAction } from './tabKey.ts'

let failed = 0
const base: KeyLike = { key: 'n', metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, repeat: false, isComposing: false }
function check(name: string, patch: Partial<KeyLike>, isMac: boolean, expected: TabKeyAction | null) {
  const actual = tabKeyAction({ ...base, ...patch }, isMac)
  if (actual === expected) return console.log(`通过  ${name}`)
  failed++
  console.log(`失败  ${name}:期望 ${expected},实际 ${actual}`)
}

check('Mac Command+N', { key: 'n', metaKey: true }, true, 'new')
check('Mac Command+N 大写', { key: 'N', metaKey: true }, true, 'new')
check('Mac Command+W', { key: 'w', metaKey: true }, true, 'close')
check('Mac Command+W 大写', { key: 'W', metaKey: true }, true, 'close')
check('Mac Ctrl+N 不算', { key: 'n', ctrlKey: true }, true, null)
check('Mac Ctrl+W 不算', { key: 'w', ctrlKey: true }, true, null)
check('Mac 同时按 Command 和 Ctrl', { key: 'n', metaKey: true, ctrlKey: true }, true, null)
check('Mac Command+Shift+N', { key: 'n', metaKey: true, shiftKey: true }, true, null)
check('Mac 按住不放', { key: 'n', metaKey: true, repeat: true }, true, null)
check('Mac 输入法组合态忽略', { key: 'n', metaKey: true, isComposing: true }, true, null)
check('Windows/Linux Ctrl+N', { key: 'n', ctrlKey: true }, false, 'new')
check('Windows/Linux Ctrl+W', { key: 'w', ctrlKey: true }, false, 'close')
check('Windows/Linux Meta+N 不算', { key: 'n', metaKey: true }, false, null)
check('Windows/Linux Meta+W 不算', { key: 'w', metaKey: true }, false, null)
check('Windows/Linux Ctrl+Alt+N', { key: 'n', ctrlKey: true, altKey: true }, false, null)
check('Windows/Linux 输入法组合态忽略', { key: 'w', ctrlKey: true, isComposing: true }, false, null)
check('普通按键 n', { key: 'n' }, false, null)
check('普通按键 w', { key: 'w' }, false, null)
check('其他按键 Command+T', { key: 't', metaKey: true }, true, null)

if (failed) throw new Error(`${failed} 条未通过`)
console.log('\n全部通过')
