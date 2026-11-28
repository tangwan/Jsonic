@echo off
rem Jsonic 编译打包入口(双击即可运行) @author tangwan created on 2026-11-28
chcp 65001 >nul
cd /d "%~dp0"
echo Jsonic 编译打包
call npm run app:build
pause
