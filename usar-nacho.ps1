# usar-nacho.ps1 · Cierra el Scrawl oficial y arranca Scrawl de Nacho, y lo deja arrancando al
# iniciar sesión (la oficial no arrancaba sola: se abría a mano; esta sí, con un acceso en Inicio).
$ErrorActionPreference = 'Stop'
$nacho = 'C:\Users\nachi\Apps\Scrawl-nacho\scrawl.exe'
if (-not (Test-Path $nacho)) { throw "No está $nacho (correr instalar.ps1 del repo)" }
Get-CimInstance Win32_Process -Filter "Name='scrawl.exe'" | ForEach-Object {
    Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 800
$startup = [Environment]::GetFolderPath('Startup')
$lnk = Join-Path $startup 'Scrawl de Nacho.lnk'
$sh = New-Object -ComObject WScript.Shell
$s = $sh.CreateShortcut($lnk)
$s.TargetPath = $nacho
$s.WorkingDirectory = Split-Path $nacho
$s.Description = 'Scrawl de Nacho (con el modelo de Handy)'
$s.Save()
Start-Process -FilePath $nacho -WorkingDirectory (Split-Path $nacho)
Start-Sleep -Seconds 2
$p = Get-CimInstance Win32_Process -Filter "Name='scrawl.exe'" | Select-Object -First 1
"corriendo: $($p.ExecutablePath) (pid $($p.ProcessId))"
