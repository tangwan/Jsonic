// 主题模式解析:统一前端深浅色判断与 Tauri 原生窗口主题映射,src/theme.check.ts 会直接测它 @author tangwan created on 2026-11-30

export type ThemeMode = 'light' | 'dark' | 'system'
export type NativeTheme = 'light' | 'dark' | null

/** 归一化持久化读取到的主题模式,非法或损坏值回退为 system */
export const normalizeThemeMode = (raw: unknown): ThemeMode =>
  raw === 'light' || raw === 'dark' || raw === 'system' ? raw : 'system'

/** 传给 Tauri Window.setTheme 的目标值:system 传 null 表示恢复跟随操作系统 */
export const toNativeTheme = (mode: ThemeMode): NativeTheme =>
  mode === 'system' ? null : mode

/**
 * 解析页面最终是否使用浅色主题。
 *
 * macOS 上调用 Window.setTheme('dark' | 'light') 后,WebView 内的 prefers-color-scheme
 * 会随之被覆盖;切回 system 时应先重置原生主题为 null 再以原生窗口读取到的系统主题为准,
 * 非 Tauri 环境(纯浏览器调试)再回退到媒体查询结果。
 */
export const resolveIsLight = (mode: ThemeMode, nativeTheme: NativeTheme, sysDark: boolean): boolean => {
  if (mode === 'light') return true
  if (mode === 'dark') return false
  return nativeTheme ? nativeTheme === 'light' : !sysDark
}
