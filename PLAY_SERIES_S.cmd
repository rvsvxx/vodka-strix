@echo off
title vodka-strix - Xbox Series S Profile
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-strix.ps1" -Console series-s %*
if errorlevel 1 pause
