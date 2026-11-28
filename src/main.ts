import { createApp } from 'vue'
import App from './App.vue'
import './style.css'

// 前端出错时把信息交给 Rust 写进日志文件:窗口空白时靠它定位原因。
// 日志位置:~/Library/Caches/com.tangwan.jsonic/errors.log
const internals = (window as any).__TAURI_INTERNALS__
const report = (message: unknown) => {
  const text = message instanceof Error ? message.stack || message.message : String(message)
  console.error(text)
  internals?.invoke?.('log_error', { message: text })?.catch?.(() => {})
}
// 业务代码里「只显示在状态栏」的错误也可以调用它
;(window as any).__jsonicReport = report
window.addEventListener('error', e => report(e.error || e.message))
window.addEventListener('unhandledrejection', e => report(e.reason))

const app = createApp(App)
app.config.errorHandler = (err, _instance, info) => report(`${err}\n[出错环节] ${info}`)
app.mount('#app')
report('前端已加载并挂载')

// 挂载后报两次页面实际内容,用来判断「窗口空白」是前端没渲染,还是渲染了但看不见
function selfCheck(tag: string) {
  const count = (selector: string) => document.querySelectorAll(selector).length
  report(`[${tag}] 侧栏=${!!document.querySelector('.side')} 标签=${count('.tab')} 可见行=${count('.tree .row')} 窗口=${document.body.clientWidth}x${document.body.clientHeight}`)
}
setTimeout(() => selfCheck('自检'), 1500)
setTimeout(() => selfCheck('自检2'), 5000)
