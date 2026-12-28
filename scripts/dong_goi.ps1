# Dung ban phat hanh va dat vao dist\iFindfont. Chay: powershell -ExecutionPolicy Bypass -File scripts\dong_goi.ps1
$ErrorActionPreference = 'Stop'
$goc = Split-Path $PSScriptRoot -Parent
Push-Location $goc
try {
    cargo build --release -p ifindfont
    if ($LASTEXITCODE -ne 0) { throw 'Dung app khong thanh cong' }
    $dich = Join-Path $goc 'dist\iFindfont'
    New-Item -ItemType Directory -Force $dich | Out-Null
    Copy-Item 'target\release\ifindfont.exe' (Join-Path $dich 'iFindfont.exe') -Force
    # Bo font Google (neu da tao) phai nam canh file exe.
    if (Test-Path 'google_fonts') { Copy-Item 'google_fonts' $dich -Recurse -Force }
    Get-ChildItem $dich -Recurse -File | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
}
finally { Pop-Location }
