@echo off
rem Corre pruebas: probar.cmd <filtro> [--ignored] ; salida en scratch\scn\test.out/err
call "%~dp0compilar.cmd" test %1 -- --nocapture --test-threads=1 %2 > C:\Users\nachi\AppData\Local\hermes\cache\scratch\scn\test.out 2> C:\Users\nachi\AppData\Local\hermes\cache\scratch\scn\test.err
echo %ERRORLEVEL% > C:\Users\nachi\AppData\Local\hermes\cache\scratch\scn\test.rc
