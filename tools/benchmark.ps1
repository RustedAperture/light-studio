param([ValidateSet('ray-query', 'compute')][string] $Backend = 'ray-query')
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'light-studio.exe'
# Older builds silently ignore unknown arguments and open the fullscreen benchmark.
if (![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains("--headless")) { throw "This executable does not support headless benchmarking." }
$log = Join-Path $PSScriptRoot ("benchmark-{0}-{1}" -f $Backend, (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
$process = Start-Process -FilePath $exe -WorkingDirectory $PSScriptRoot -ArgumentList '--benchmark', '--headless', "--$Backend" -NoNewWindow -PassThru -RedirectStandardOutput "$log.log" -RedirectStandardError "$log.err"
$process.WaitForExit()
if ($process.ExitCode -ne 0) { throw "Benchmark failed ($($process.ExitCode)). See $log.err" }
Write-Output "$log.log"
