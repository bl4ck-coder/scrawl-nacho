# volver-al-oficial.ps1 · Cierra Scrawl de Nacho, saca su arranque al iniciar sesión y abre el
# Scrawl oficial de C:\Users\nachi\Apps\Scrawl (que nunca se tocó). Las capturas son las mismas.
$ErrorActionPreference = 'Stop'
$oficial = 'C:\Users\nachi\Apps\Scrawl\scrawl.exe'
Get-CimInstance Win32_Process -Filter "Name='scrawl.exe'" | ForEach-Object {
    Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 800
$lnk = Join-Path ([Environment]::GetFolderPath('Startup')) 'Scrawl de Nacho.lnk'
if (Test-Path $lnk) { Remove-Item -Force $lnk }
Start-Process -FilePath $oficial -WorkingDirectory (Split-Path $oficial)
Start-Sleep -Seconds 2
$p = Get-CimInstance Win32_Process -Filter "Name='scrawl.exe'" | Select-Object -First 1
"corriendo: $($p.ExecutablePath) (pid $($p.ProcessId))"
