@echo off
title vodka-strix - Manager & Launcher
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\vodka-strix.ps1" %*
if errorlevel 1 pause
