// theme 的自测:node src/theme.check.ts,任何一条不符合预期就报错退出 @author tangwan created on 2026-11-30
import { normalizeThemeMode, resolveIsLight, toNativeTheme } from './theme.ts'

let failed = 0
function check<T>(name: string, actual: T, expected: T) {
  if (actual === expected) return console.log(`通过  ${name}`)
  failed++
  console.log(`失败  ${name}:期望 ${String(expected)},实际 ${String(actual)}`)
}

// 1. 归一化配置值
check('合法模式 light', normalizeThemeMode('light'), 'light')
check('合法模式 dark', normalizeThemeMode('dark'), 'dark')
check('合法模式 system', normalizeThemeMode('system'), 'system')
check('未知字符串回退 system', normalizeThemeMode('auto'), 'system')
check('空值回退 system', normalizeThemeMode(undefined), 'system')

// 2. 映射到 Tauri 原生窗口主题
check('深色模式同步为 dark', toNativeTheme('dark'), 'dark')
check('浅色模式同步为 light', toNativeTheme('light'), 'light')
check('跟随系统同步为 null', toNativeTheme('system'), null)

// 3. 最终浅色判定(含 macOS 切回 system 回归场景)
check('强制深色忽略系统浅色', resolveIsLight('dark', 'light', false), false)
check('强制浅色忽略系统深色', resolveIsLight('light', 'dark', true), true)
check('system 优先使用原生系统浅色(即使媒体查询仍滞留 dark)', resolveIsLight('system', 'light', true), true)
check('system 优先使用原生系统深色(即使媒体查询仍滞留 light)', resolveIsLight('system', 'dark', false), false)
check('非 Tauri 环境下 system 回退媒体查询浅色', resolveIsLight('system', null, false), true)
check('非 Tauri 环境下 system 回退媒体查询深色', resolveIsLight('system', null, true), false)

if (failed) throw new Error(`${failed} 条未通过`)
console.log('\n全部通过')
