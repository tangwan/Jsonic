// 右键关闭标签:算出要删的下标,以及删除后选中项落在哪 @author tangwan created on 2026-12-03

export type TabCloseHow = 'one' | 'left' | 'right' | 'all'

/**
 * remove 是关闭前的下标,从左到右。cur 是关闭后的选中下标。
 * 「关闭当前」与标签上的 × 一致:选中滑到被关的那个位置。
 * 关左侧、右侧时,没被关掉的当前标签留在原地,只修正下标。
 * 全部关掉时 cur 为 0,由调用方补一个空标签。
 */
export function planTabClose(count: number, cur: number, i: number, how: TabCloseHow): { remove: number[]; cur: number } {
  if (count <= 0) return { remove: [], cur: 0 }
  if (how === 'all') return { remove: Array.from({ length: count }, (_, k) => k), cur: 0 }
  if (how === 'one') {
    if (i < 0 || i >= count) return { remove: [], cur }
    const nextCount = count - 1
    return { remove: [i], cur: nextCount === 0 ? 0 : Math.min(i, nextCount - 1) }
  }
  if (how === 'right') {
    const remove: number[] = []
    for (let k = i + 1; k < count; k++) remove.push(k)
    return { remove, cur: cur > i ? i : cur }
  }
  const end = Math.max(0, Math.min(i, count))
  const remove: number[] = []
  for (let k = 0; k < end; k++) remove.push(k)
  return { remove, cur: cur >= end ? cur - end : 0 }
}
