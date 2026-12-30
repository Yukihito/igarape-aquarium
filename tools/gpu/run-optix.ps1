# Run in a fresh directory under the Windows render account.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $env:LOCALAPPDATA 'Igarape\tools\blender-5.2.6-windows-x64\blender.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw 'Portable Blender is missing.' }
$job = Get-Location
$arguments = @('--background','--factory-startup','--disable-autoexec','--debug-cycles',
               '--python-exit-code','21','--python','optix_probe.py','--','--cycles-device','OPTIX','--cycles-print-stats')
$gpu = (Get-Command nvidia-smi.exe -CommandType Application).Source
$sample = '--query-gpu=timestamp,utilization.gpu,memory.used,temperature.gpu,power.draw'
& $gpu $sample '--format=csv,nounits' | Set-Content -Encoding Ascii 'gpu.csv'
if ($LASTEXITCODE -ne 0) { throw 'nvidia-smi failed.' }

# Keep the process handle open through ExitCode, including on Windows PowerShell 5.1.
$p = [System.Diagnostics.Process]::new()
$p.StartInfo.FileName = $exe
$p.StartInfo.Arguments = $arguments -join ' '
$p.StartInfo.WorkingDirectory = $job.Path
$p.StartInfo.UseShellExecute = $false
$p.StartInfo.CreateNoWindow = $true
$p.StartInfo.RedirectStandardOutput = $true
$p.StartInfo.RedirectStandardError = $true
$started = $false
try {
    $started = $p.Start()
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $deadline = [DateTime]::UtcNow.AddMinutes(10)
    while (-not $p.WaitForExit(500)) {
        & $gpu $sample '--format=csv,nounits,noheader' | Add-Content -Encoding Ascii 'gpu.csv'
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Render exceeded ten minutes.' }
    }
    $code = $p.ExitCode
    $stdout.Result | Set-Content -Encoding UTF8 'render.log'
    $stderr.Result | Set-Content -Encoding UTF8 'cycles.log'
} finally {
    if ($started -and -not $p.HasExited) { $p.Kill() }
    $p.Dispose()
}
if ($code -ne 0 -or -not (Test-Path 'report.json')) {
    Get-Content 'render.log' -Tail 10 | Out-Host
    Get-Content 'cycles.log' -Tail 10 | Out-Host
    throw "Blender failed ($code)."
}
Get-Content 'report.json' | Out-Host
