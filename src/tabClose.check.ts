// planTabClose 的自测:node src/tabClose.check.ts @author tangwan created on 2026-12-03
import { planTabClose } from './tabClose.ts'

let failed = 0
function check(name: string, actual: { remove: number[]; cur: number }, remove: number[], cur: number) {
  const ok = actual.cur === cur && actual.remove.join() === remove.join()
  if (ok) return console.log(`通过  ${name}`)
  failed++
  console.log(`失败  ${name}:期望删 [${remove}] 选中 ${cur},实际删 [${actual.remove}] 选中 ${actual.cur}`)
}

// 关闭当前,和标签上的 × 一样
check('关掉正打开的', planTabClose(4, 1, 1, 'one'), [1], 1)
check('关掉最后一个,选中新的最后一个', planTabClose(4, 0, 3, 'one'), [3], 2)
check('关掉左边的,选中滑到那个位置', planTabClose(4, 2, 0, 'one'), [0], 0)
check('只剩一个', planTabClose(1, 0, 0, 'one'), [0], 0)

// 关闭右侧
check('右侧没有', planTabClose(3, 1, 2, 'right'), [], 1)
check('右侧含当前', planTabClose(4, 3, 1, 'right'), [2, 3], 1)
check('右侧不含当前', planTabClose(4, 0, 1, 'right'), [2, 3], 0)
check('从当前往右关', planTabClose(4, 1, 1, 'right'), [2, 3], 1)

// 关闭左侧
check('左侧没有', planTabClose(3, 2, 0, 'left'), [], 2)
check('左侧含当前', planTabClose(4, 0, 2, 'left'), [0, 1], 0)
check('左侧不含当前,下标左移', planTabClose(4, 3, 1, 'left'), [0], 2)
check('从当前往左关', planTabClose(4, 2, 2, 'left'), [0, 1], 0)

// 关闭所有
check('全部', planTabClose(3, 1, 0, 'all'), [0, 1, 2], 0)
check('一个都没有', planTabClose(0, 0, 0, 'all'), [], 0)

if (failed) throw new Error(`${failed} 条未通过`)
console.log('\n全部通过')
