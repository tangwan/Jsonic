#!/bin/bash
# Jsonic 启动入口(开发模式)。在终端执行 ./start.sh(macOS / Linux) @author tangwan created on 2026-11-28
cd "$(dirname "$0")"
echo "Jsonic 开发模式启动"
npm run app:dev
