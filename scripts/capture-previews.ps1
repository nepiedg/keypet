$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\release\keypet.exe"
$backdrop = Join-Path $root "docs\backdrop.png"
$capture = Join-Path $root "scripts\capture-window.ps1"
$bg = Start-Process powershell.exe -ArgumentList "-NoProfile","-STA","-File",(Join-Path $root "scripts\show-backdrop.ps1"),"-ImagePath",$backdrop -PassThru
try {
    Start-Sleep -Milliseconds 1200
    $cases = @(
        @{ Name = "preview-keyboard.png"; Args = @("--demo","--keyboard"); DelayMs = 4000 },
        @{ Name = "preview-danmaku.png"; Args = @("--demo","--bar"); DelayMs = 3300 },
        @{ Name = "preview-settings.png"; Args = @("--settings"); DelayMs = 4000 }
    )
    foreach ($case in $cases) {
        $cfg = Join-Path $env:APPDATA "KeyPet\settings.json"
        if (Test-Path $cfg) { Remove-Item $cfg -ErrorAction SilentlyContinue }
        $app = Start-Process -FilePath $exe -ArgumentList $case.Args -PassThru
        try {
            Start-Sleep -Milliseconds $case.DelayMs
            & powershell.exe -NoProfile -STA -File $capture -OutputPath (Join-Path $root ("docs\" + $case.Name))
        }
        finally {
            if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
            Start-Sleep -Milliseconds 600
        }
    }
}
finally {
    if (-not $bg.HasExited) { Stop-Process -Id $bg.Id -Force }
}
