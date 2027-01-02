@echo off
rem 便捷入口：转发给 scripts\build.ps1（兼容只有 Windows PowerShell 5.1 的机器）。
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build.ps1" %*
