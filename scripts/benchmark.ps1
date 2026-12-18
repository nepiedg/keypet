param(
    [int]$Windows = 6,
    [int]$WindowSeconds = 5
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\release\keypet.exe"
if (-not (Test-Path $exe)) {
    Push-Location $root
    try { cargo build --release } finally { Pop-Location }
}
$proc = Start-Process -FilePath $exe -ArgumentList "--keyboard" -PassThru
try {
    Start-Sleep -Seconds 4
    $p = Get-Process -Id $proc.Id
    $samples = @()
    for ($i = 0; $i -lt $Windows; $i++) {
        $cpuStart = $p.CPU
        Start-Sleep -Seconds $WindowSeconds
        $p.Refresh()
        $delta = $p.CPU - $cpuStart
        $samples += ($delta / $WindowSeconds * 100)
    }
    $sorted = $samples | Sort-Object
    $minPct = [math]::Round($sorted[0], 2)
    $medianPct = [math]::Round($sorted[[int]($sorted.Count / 2)], 2)
    $ws = [math]::Round($p.WorkingSet64 / 1MB, 1)
    $size = [math]::Round((Get-Item $exe).Length / 1MB, 2)
    Write-Output "keypet release benchmark"
    Write-Output ("  sampling: {0} windows x {1} s" -f $Windows, $WindowSeconds)
    Write-Output ("  idle CPU (quiet window): {0}% of one core" -f $minPct)
    Write-Output ("  idle CPU (median across windows): {0}% of one core" -f $medianPct)
    Write-Output ("  working set: {0} MB" -f $ws)
    Write-Output ("  exe size: {0} MB" -f $size)
}
finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
