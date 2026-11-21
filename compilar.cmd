@echo off
rem Compila Scrawl de Nacho.
rem   MSVC 14.50 (VS 2026 BuildTools) + Windows SDK bajado con xwin (C:\Users\nachi\Apps\winsdk\xwin,
rem   porque BuildTools no trae el SDK) + rc.exe del paquete NuGet del SDK + fxc.exe propio
rem   (tools\fxc-shim, usa d3dcompiler_47.dll de Windows) + DLL precompiladas de transcribe.cpp 0.4.2.
rem Uso: compilar.cmd            -> cargo build --release
rem      compilar.cmd test ...   -> cargo test --release ...
setlocal
set "VC=C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.50.35717"
set "SDK=C:\Users\nachi\Apps\winsdk\xwin\sdk"
set "PATH=%VC%\bin\Hostx64\x64;C:\Users\nachi\Apps\winsdk\rc;%SystemRoot%\System32;%SystemRoot%;%SystemRoot%\System32\WindowsPowerShell\v1.0;C:\Program Files\Git\cmd;%USERPROFILE%\.cargo\bin"
set "LIB=%VC%\lib\x64;%SDK%\lib\um\x64;%SDK%\lib\ucrt\x64"
set "INCLUDE=%VC%\include;%SDK%\include\ucrt;%SDK%\include\um;%SDK%\include\shared;%SDK%\include\winrt"
set "RC=C:\Users\nachi\Apps\winsdk\rc\rc.exe"
set "GPUI_FXC_PATH=C:\Users\nachi\Apps\winsdk\fxc\fxc.exe"
set "TRANSCRIBE_DIR=%~dp0native\transcribe-0.4.2"
rem Los ejecutables (y los de prueba) buscan las DLL de transcribe.cpp en el PATH.
set "PATH=%TRANSCRIBE_DIR%in;%PATH%"
cd /d "%~dp0"
if "%1"=="test" (cargo test --release -j 6 %2 %3 %4 %5 %6) else (cargo build --release -j 6)
exit /b %ERRORLEVEL%
