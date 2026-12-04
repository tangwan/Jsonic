// Jsonic 本机启动与编译打包脚本(macOS / Windows / Linux 通用,依赖 Node)。
//
// 用法:
//   node scripts/app.mjs check             只检查工具链,不构建
//   node scripts/app.mjs dev               开发模式启动(热更新,会编译 Rust,首次较慢)
//   node scripts/app.mjs build             检查 + 测试 + 编译打包
//   node scripts/app.mjs build --skip-tests 跳过测试直接编译打包
//
// 根目录的 start.sh / build.sh 在终端执行(macOS / Linux);start.bat / build.bat 双击运行(Windows)。
//
// @author tangwan
// created on 2026-11-28

import { spawnSync } from 'node:child_process'
import { existsSync, readdirSync, statSync, utimesSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..')
const IS_WIN = process.platform === 'win32'
// Windows 上 npm 实际是 npm.cmd,必须经 shell 调用
const NPM = IS_WIN ? 'npm.cmd' : 'npm'

const [command = 'dev', ...flags] = process.argv.slice(2)
if (!['check', 'dev', 'build'].includes(command)) {
  console.log('用法: node scripts/app.mjs [check | dev | build [--skip-tests]]')
  process.exit(2)
}

function run(cmd, args, options = {}) {
  const result = spawnSync(cmd, args, { cwd: ROOT, stdio: 'inherit', shell: IS_WIN, ...options })
  if (result.error) {
    console.log(`无法执行 ${cmd}: ${result.error.message}`)
    process.exit(1)
  }
  if (result.status !== 0) {
    console.log(`\n步骤失败(${cmd} ${args.join(' ')}),退出码 ${result.status}`)
    process.exit(result.status ?? 1)
  }
}

function step(title) {
  console.log(`\n==> ${title}`)
}

// ---------- 检查工具链 ----------
step('检查工具链')
for (const [cmd, args, hint] of [
  ['node', ['--version'], 'https://nodejs.org/'],
  ['npm', ['--version'], '随 Node 一起安装'],
  ['cargo', ['--version'], 'https://rustup.rs/'],
]) {
  const result = spawnSync(cmd, args, { cwd: ROOT, encoding: 'utf8', shell: IS_WIN })
  if (result.error || result.status !== 0) {
    console.log(`缺少 ${cmd}。安装方法见:${hint}`)
    process.exit(1)
  }
  console.log(`${cmd} ${result.stdout.trim().split('\n')[0]}`)
}

if (command === 'check') process.exit(0)

// ---------- 安装前端依赖 ----------
step('安装前端依赖')
if (!existsSync(join(ROOT, 'node_modules'))) {
  // 有 lock 文件时用 ci,保证每次装出来的版本一致
  run(NPM, [existsSync(join(ROOT, 'package-lock.json')) ? 'ci' : 'install', '--no-audit', '--no-fund'])
} else {
  console.log('node_modules 已存在,跳过(如需重装请先删除该目录)')
}

// ---------- 测试 ----------
if (command === 'build' && !flags.includes('--skip-tests')) {
  step('代码格式检查')
  run('cargo', ['fmt', '--all', '--', '--check'])
  step('静态检查')
  run('cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'])
  step('单元测试与差分测试')
  run('cargo', ['test', '-p', 'jsonic-core', '--release'])
}

// ---------- 启动或打包 ----------
// 前端产物(dist)变化时 cargo 不会自动重新编译应用,必须碰一下入口源码,否则会把旧界面打进包里
if (command === 'build') {
  const now = new Date()
  for (const f of ['src-tauri/src/main.rs']) {
    try { utimesSync(join(ROOT, f), now, now) } catch { /* 忽略 */ }
  }
}
step(command === 'dev' ? '启动开发模式(Ctrl+C 退出)' : '编译打包(首次编译需要几分钟)')
run(NPM, ['run', 'tauri', '--', command === 'dev' ? 'dev' : 'build'])

// ---------- 列出产物 ----------
if (command === 'build') {
  const bundle = join(ROOT, 'target', 'release', 'bundle')
  const files = []
  const walk = dir => {
    for (const name of readdirSync(dir)) {
      const full = join(dir, name)
      // 只报安装包;.app 是目录,不单独列出
      if (name.endsWith('.app')) continue
      if (statSync(full).isDirectory()) walk(full)
      else if (/\.(dmg|msi|exe|deb|rpm|AppImage)$/.test(name)) files.push(full)
    }
  }
  step('产物')
  if (existsSync(bundle)) {
    walk(bundle)
    for (const file of files) {
      console.log(`${(statSync(file).size / 1048576).toFixed(2)} MB  ${relative(ROOT, file)}`)
    }
  }
  if (files.length === 0) console.log(`没有在 ${relative(ROOT, bundle)} 下找到安装包`)
}
