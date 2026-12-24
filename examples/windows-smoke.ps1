param([int]$TimeoutSeconds = 60)

$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $workspace = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot locate Cargo build directory' }

    $failed = @()
    $count = 0
    foreach ($package in $workspace.packages) {
        if ($package.manifest_path -notlike "$PSScriptRoot\*") { continue }
        foreach ($target in $package.targets) {
            if ($target.kind -notcontains 'bin' -or $target.'required-features') { continue }
            $demo = $target.name
            Write-Host "Running $demo"
            $exe = Join-Path $workspace.target_directory "debug\$demo.exe"
            $options = [System.Diagnostics.ProcessStartInfo]::new($exe)
            $options.UseShellExecute = $false
            $options.WorkingDirectory = $workspace.workspace_root
            if ($demo -notin 'counter', 'declarative') { $options.Arguments = '--smoke' }
            $process = [System.Diagnostics.Process]::Start($options)
            $count++
            if (!$process.WaitForExit($TimeoutSeconds * 1000)) {
                $process.Kill()
                $failed += "$demo (timeout)"
            } elseif ($process.ExitCode -ne 0) {
                $failed += "$demo (exit $($process.ExitCode))"
            }
            $process.Dispose()
        }
    }
    if (!$count) { throw 'No example programs found' }
    if ($failed) { throw "Failed demos: $($failed -join ', ')" }
    Write-Host "Passed all $count demos"
} finally {
    Pop-Location
}
