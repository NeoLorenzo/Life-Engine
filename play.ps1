# Updates the valley if anything changed, then starts it.
# The desktop shortcut runs this. If an update fails, the last working valley starts instead.
Set-Location $PSScriptRoot
$Host.UI.RawUI.WindowTitle = "Life Engine"
$game = "$PSScriptRoot\target\desktop-app\LifeEngine.exe"

Write-Host "Checking for a newer Life Engine..."
& "$env:ProgramFiles\Git\bin\sh.exe" scripts/update-desktop-app.sh --wait
$updated = $LASTEXITCODE -eq 0

if (-not (Test-Path $game)) {
    Read-Host "Life Engine could not be built. The reason is above. Press Enter to close"
    exit 1
}
if (-not $updated) {
    Write-Host "Could not update, so this may not be the newest valley. The reason is above." -ForegroundColor Yellow
    Start-Sleep 5
}
Start-Process $game
