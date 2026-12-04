// 标签快捷键判断:Mac 用 Command+N/W,其他系统(Windows / Linux)用 Ctrl+N/W @author tangwan created on 2026-12-04

export type TabKeyAction = 'new' | 'close'

export type KeyLike = {
  key: string
  metaKey: boolean
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  repeat: boolean
  isComposing?: boolean
}

/** 判断按键是否命中标签快捷键。未命中返回 null。 */
export function tabKeyAction(e: KeyLike, isMac: boolean): TabKeyAction | null {
  if (e.repeat || e.isComposing || e.altKey || e.shiftKey) return null
  // Mac 的 Command 是 meta;Windows / Linux 的 Ctrl 是 ctrl。两边不要串。
  const mod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey
  if (!mod) return null
  const k = e.key.toLowerCase()
  if (k === 'n') return 'new'
  if (k === 'w') return 'close'
  return null
}
