@echo off
rem Jsonic 启动入口(双击即可运行,开发模式) @author tangwan created on 2026-11-28
chcp 65001 >nul
cd /d "%~dp0"
echo Jsonic 开发模式启动
call npm run app:dev
pause
