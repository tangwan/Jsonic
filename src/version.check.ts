// isNewerVersion 的自测:node src/version.check.ts @author tangwan created on 2026-12-03
import { isNewerVersion } from './version.ts'

let failed = 0
function check(name: string, latest: string, current: string, expected: boolean) {
  const actual = isNewerVersion(latest, current)
  if (actual === expected) return console.log(`通过  ${name}`)
  failed++
  console.log(`失败  ${name}:期望 ${expected},实际 ${actual}`)
}

check('小版本更高', 'v0.4.0', '0.3.0', true)
check('带 v 的相同版本', 'v0.4.0', '0.4.0', false)
check('当前更新', '0.4.0', '0.4.1', false)
check('两位数的段', '0.10.0', '0.9.0', true)
check('短版本号', '0.4', '0.3.9', true)
check('预发布后缀不参与比较', 'v0.4.0-beta', '0.4.0', false)
check('标签不是版本号', 'latest', '0.4.0', false)
check('当前版本还没取到', 'v0.5.0', '', false)

if (failed) throw new Error(`${failed} 条未通过`)
console.log('\n全部通过')
