@echo off
set "VC=C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.50.35717"
set "SDK=C:\Users\nachi\Apps\winsdk\xwin\sdk"
set "PATH=%VC%\bin\Hostx64\x64;%SystemRoot%\System32"
set "LIB=%VC%\lib\x64;%SDK%\lib\um\x64;%SDK%\lib\ucrt\x64"
set "INCLUDE=%VC%\include;%SDK%\include\ucrt;%SDK%\include\um;%SDK%\include\shared"
cd /d "%~dp0"
cl /nologo /O2 /W3 fxc.c /Fe:C:\Users\nachi\Apps\winsdk\fxc\fxc.exe /link /subsystem:console
