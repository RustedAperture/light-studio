param([string] $Scene)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'light-studio.exe'
if (!(Test-Path -LiteralPath $exe)) { throw 'Keep the profiler beside light-studio.exe.' }
if (!$Scene) {
    Add-Type -AssemblyName System.Windows.Forms
    $dialog = New-Object System.Windows.Forms.OpenFileDialog
    $dialog.Filter = 'Light Studio projects (*.lightstudy)|*.lightstudy'
    if ($dialog.ShowDialog() -ne 'OK') { exit 0 }
    $Scene = $dialog.FileName
}
$Scene = (Resolve-Path -LiteralPath $Scene).ProviderPath
$sourceHash = (Get-FileHash -LiteralPath $Scene).Hash
$out = Join-Path $PSScriptRoot ("stationary-{0}.csv" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
$cases = @('compute 32','ray-query 64','compute 64','ray-query 32')
$setup = $null
$fingerprints = @{}
Write-Host 'Leave the camera and window untouched during all 12 runs. Only timing and diagnostic data go into the CSV.'
foreach ($round in 0..2) {
    foreach ($i in 0..3) {
        $backend, $threads = $cases[($round+$i)%4].Split(' ')
        Write-Host ("Trial {0}/3   {1}   {2} threads" -f ($round+1), $backend, $threads)
        if ((Get-FileHash -LiteralPath $Scene).Hash -ne $sourceHash) { throw 'Project changed.' }
        $lines = & $exe "--$backend" --profile-still $threads --project $Scene
        $code = $LASTEXITCODE
        $line = @($lines | Where-Object { $_ -like 'STILL *' })
        if ($code -ne 0 -or $line.Count -ne 1) { throw "No valid result from $backend. Exit $code. Earlier runs remain in $out." }
        $row = $line[0].Substring(6) | ConvertFrom-Json
        if ($row.hardware -ne ($backend -eq 'ray-query') -or $row.threads -ne [int]$threads -or $row.samples -ne 128 -or $row.api -ne 'Vulkan') {
            throw 'Unexpected renderer, sample count or workgroup.'
        }
        $row.size = $row.size -join 'x'
        $now = "$($row.gpu) $($row.driver_info) $($row.size) $($row.depth) $($row.figures) $($row.lamps) $($row.shapes)"
        if ($setup -and $setup -ne $now) { throw 'GPU, viewport or scene changed between runs.' }
        $setup = $now
        if (!$fingerprints.ContainsKey($backend)) { $fingerprints[$backend] = $row.raw_fingerprint }
        $matchesFirst = $fingerprints[$backend] -eq $row.raw_fingerprint
        $row | Add-Member -NotePropertyName trial -NotePropertyValue ($round+1)
        $row | Add-Member -NotePropertyName matches_first_on_backend -NotePropertyValue $matchesFirst
        $row | Export-Csv -LiteralPath $out -NoTypeInformation -Append -Encoding UTF8
        Write-Host ('{0}   {1:N2} seconds   {2:N2} samples/s' -f $row.gpu,$row.seconds,$row.spp_per_second)
        if (!$matchesFirst) { Write-Warning "Raw output changed on $backend. Investigate before accepting timings." }
    }
}
if ((Get-FileHash -LiteralPath $Scene).Hash -ne $sourceHash) { throw 'Project changed during profiling.' }
Write-Host "Complete. Results saved in $out"
