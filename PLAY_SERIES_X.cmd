@echo off
title vodka-strix - Xbox Series X Profile
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-strix.ps1" -Console series-x %*
if errorlevel 1 pause
