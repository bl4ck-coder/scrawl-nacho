# instalar.ps1 · Copia la build a C:\Users\nachi\Apps\Scrawl-nacho y deja corriendo Scrawl de Nacho.
# La oficial (C:\Users\nachi\Apps\Scrawl) no se toca: solo se cierra. Vuelta atrás: volver-al-oficial.ps1.
param([switch]$SinArrancar)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $MyInvocation.MyCommand.Path
$dest = 'C:\Users\nachi\Apps\Scrawl-nacho'
New-Item -ItemType Directory -Force -Path $dest | Out-Null

# Cerrar cualquier Scrawl (oficial o nuestro) antes de copiar.
Get-CimInstance Win32_Process -Filter "Name='scrawl.exe'" | ForEach-Object {
    Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 800

Copy-Item -Force (Join-Path $repo 'target\release\scrawl.exe') $dest
Copy-Item -Force (Join-Path $repo 'native\transcribe-0.4.2\bin\*.dll') $dest
# Runtime de VC como trae la oficial (por si falta en el sistema).
foreach ($f in 'MSVCP140.dll','VCRUNTIME140.dll','VCRUNTIME140_1.dll') {
    $o = Join-Path 'C:\Users\nachi\Apps\Scrawl' $f
    if (Test-Path $o) { Copy-Item -Force $o $dest }
}
# Whisper adentro: el script que corre con el venv del vigía (src/win/whisper.rs lo busca al lado del exe).
$wdir = Join-Path $dest 'whisper'
New-Item -ItemType Directory -Force -Path $wdir | Out-Null
Copy-Item -Force (Join-Path (Join-Path $repo 'whisper') 'transcribir.py') $wdir
Copy-Item -Force (Join-Path $repo 'volver-al-oficial.ps1') $dest
Copy-Item -Force (Join-Path $repo 'usar-nacho.ps1') $dest
@"
Scrawl de Nacho 0.3.14-nacho.2 (fork de kitlangton/scrawl v0.3.14: Whisper adentro, motor propio con todo el audio,
aviso de micrófono en la píldora; Handy apagado, se prende con SCRAWL_HANDY=1).
Repo: C:\Users\nachi\Projects\scrawl-nacho (rama nacho). Ver INFORME.md.
Volver a la oficial: powershell -ExecutionPolicy Bypass -File volver-al-oficial.ps1
Volver a esta:       powershell -ExecutionPolicy Bypass -File usar-nacho.ps1
"@ | Set-Content -Encoding UTF8 (Join-Path $dest 'LEEME.txt')

if (-not $SinArrancar) { & (Join-Path $dest 'usar-nacho.ps1') }
