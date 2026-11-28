#!/bin/bash
# Jsonic 编译打包入口。在终端执行 ./build.sh(macOS / Linux) @author tangwan created on 2026-11-28
cd "$(dirname "$0")"
echo "Jsonic 编译打包"
npm run app:build
