// formatAction 的自测:node src/formatAction.check.ts,任何一条不符合预期就报错退出 @author tangwan created on 2026-11-29
import { formatAction } from './formatAction.ts'

let failed = 0
function check(name: string, input: { compact: string | null; input: string; opened: string }, expected: 'tree' | 'reopen') {
  const actual = formatAction(input)
  if (actual === expected) return console.log(`通过  ${name}`)
  failed++
  console.log(`失败  ${name}:期望 ${expected},实际 ${actual}`)
}

const CURL = "curl -X GET 'https://api.example.com/data.json'"
const JSON = '{"a":1}'

// 发请求后 curl 留在输入区:压缩 → 格式化 要回到树视图
check('压缩视图,输入区是打开时的 curl', { compact: JSON, input: CURL, opened: CURL }, 'tree')
check('压缩视图,输入区是打开时的 JSON', { compact: JSON, input: JSON, opened: JSON }, 'tree')
check('压缩视图,输入区一直是空的', { compact: JSON, input: '', opened: '' }, 'tree')
check('压缩视图,粘贴了新的 JSON', { compact: JSON, input: '{"b":2}', opened: CURL }, 'reopen')
check('压缩视图,输入区被清空', { compact: JSON, input: '', opened: CURL }, 'reopen')
check('树视图,输入区没变', { compact: null, input: CURL, opened: CURL }, 'reopen')
check('树视图,输入区变了', { compact: null, input: JSON, opened: CURL }, 'reopen')

// 这一条是原来的毛病:输入区不空就去重新解析
if (formatAction({ compact: JSON, input: CURL, opened: CURL }) === 'reopen') { failed++; console.log('失败  回归:输入区的 curl 不该被当成 JSON 重新解析') }

if (failed) throw new Error(`${failed} 条未通过`)
console.log('\n全部通过')
