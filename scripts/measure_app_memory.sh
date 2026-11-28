#!/bin/bash
# 测量 Jsonic 应用在三种状态下的内存占用(仅 macOS):
#   1. 空载:启动后什么都不做;
#   2. 打开一个大文件,只看首屏(不整体校验);
#   3. 打开一个大文件并整体校验(文件的每一页都被访问过)。
#
# 每个状态都统计「主进程 + 本次新启动的 WebView 进程」,因为界面是系统 WebView 渲染的,
# 那几个进程的内存同样算在用户看到的占用里。
#
# 用法:scripts/measure_app_memory.sh <应用可执行文件> <大 JSON 文件>
# 运行期间应用窗口会弹出三次,每次几秒后自动关闭。
#
# @author tangwan
# @version v0.1
# created on 2026-11-28

set -u

APP=${1:?用法: measure_app_memory.sh <应用可执行文件> <大 JSON 文件>}
BIG=${2:?缺少大 JSON 文件路径}

# 当前系统里所有 WebView 进程的 pid(其他应用的也在内,靠前后相减排除)
web_kit_pids() { pgrep -f 'com.apple.WebKit' | sort; }

# 物理足迹(MB):系统按「脏页」口径统计的内存,可回收的文件页不计入
foot_mb() {
  /usr/bin/footprint -p "$1" 2>/dev/null | awk '/Footprint:/ {
    v = $5; u = $6;
    if (u == "GB") v *= 1024; else if (u == "KB") v /= 1024; else if (u == "B") v /= 1048576;
    printf "%.1f", v; exit
  }'
}

# 常驻内存(MB):包含映射进来的文件页,所以会随文件大小增长
rss_mb() { ps -o rss= -p "$1" | awk '{printf "%.1f", $1 / 1024}'; }

snapshot() {
  local label=$1 main=$2 before=$3 total=0 detail="" pid f r n
  for pid in "$main" $(comm -23 <(web_kit_pids) <(echo "$before")); do
    kill -0 "$pid" 2>/dev/null || continue
    f=$(foot_mb "$pid"); r=$(rss_mb "$pid"); n=$(ps -o comm= -p "$pid" | sed 's#.*/##; s#com.apple.WebKit.##')
    detail="$detail$n(${pid}) 足迹 ${f}MB / 常驻 ${r}MB; "
    total=$(echo "$total + $f" | bc)
  done
  printf '%s\n  合计足迹 %sMB\n  %s\n' "$label" "$total" "$detail"
}

run() {
  local label=$1 wait_s=$2; shift 2
  local before; before=$(web_kit_pids)
  "$APP" "$@" >/dev/null 2>&1 &
  local main=$!
  sleep "$wait_s"
  snapshot "$label" "$main" "$before"
  kill "$main" 2>/dev/null; wait "$main" 2>/dev/null
  sleep 3
}

echo "应用: $APP"
echo "文件: $BIG ($(du -m "$BIG" | cut -f1) MB)"
run "1. 空载(启动后 8 秒)" 8
run "2. 打开大文件,只看首屏(启动后 8 秒)" 8 "$BIG"
run "3. 打开大文件并整体校验(启动后 30 秒)" 30 "$BIG" --scan
