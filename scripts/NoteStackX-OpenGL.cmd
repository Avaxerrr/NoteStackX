@echo off
setlocal
set "WGPU_BACKEND=gl"
set "ICED_BACKEND=wgpu,tiny-skia"
start "" "%~dp0NoteStackX-GPU.exe"
