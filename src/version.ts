// 比较 GitHub release 标签和当前版本,只在最新的更大时提示更新 @author tangwan created on 2026-12-03

/** 去掉 v 前缀和预发布后缀,按数字段从左到右比。解析不了就不当成有更新。 */
export function isNewerVersion(latest: string, current: string): boolean {
  const nums = (s: string): number[] | null => {
    const core = s.trim().replace(/^v/i, '').split(/[-+]/)[0]
    if (!core) return null
    const parts = core.split('.')
    if (parts.some(p => !/^\d+$/.test(p))) return null
    return parts.map(n => Number(n))
  }
  const a = nums(latest)
  const b = nums(current)
  if (!a || !b) return false
  const n = Math.max(a.length, b.length)
  for (let i = 0; i < n; i++) {
    const d = (a[i] || 0) - (b[i] || 0)
    if (d) return d > 0
  }
  return false
}
