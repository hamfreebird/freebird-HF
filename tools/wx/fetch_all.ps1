<#
.SYNOPSIS
    Fetch every model weight this project needs, and keep trying until they land.

.DESCRIPTION
    The link to the Hugging Face mirror on this host swings between ~830 KB/s and
    ~3 KB/s, so a single download invocation cannot be trusted to finish. This
    wrapper re-invokes tools/wx/fetch_models.py until every expected file exists
    at its exact published byte size; fetch_models.py itself resumes from the
    per-range chunk files left on disk, so no progress is lost between attempts.

    Designed to be launched detached (see -Detach) so it outlives the shell/session
    that started it:

        pwsh -NoProfile -File tools/wx/fetch_all.ps1 -Detach
        Get-Content local_assets/wx_download.log -Tail 20 -Wait

.PARAMETER Detach
    Relaunch this script as a hidden detached process and return immediately.

.PARAMETER Workers
    Concurrent byte ranges. Above ~a dozen the mirror answers 429, so keep it modest.
#>
[CmdletBinding()]
param(
    [switch]$Detach,
    [int]$Workers = 10,
    [string]$Endpoint = 'https://hf-mirror.com',
    [string]$ModelsDir = '',
    [int]$MaxRounds = 200
)

$ErrorActionPreference = 'Continue'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $ModelsDir) { $ModelsDir = Join-Path $repo 'local_assets\models' }
$py = Join-Path $repo 'local_assets\.venv-wx\Scripts\python.exe'
$log = Join-Path $repo 'local_assets\wx_download.log'

if ($Detach) {
    $pwsh = (Get-Process -Id $PID).Path
    $argList = @(
        '-NoProfile', '-File', $PSCommandPath,
        '-Workers', "$Workers", '-Endpoint', $Endpoint,
        '-ModelsDir', $ModelsDir, '-MaxRounds', "$MaxRounds"
    )
    $p = Start-Process -FilePath $pwsh -ArgumentList $argList -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput "$log.out" -RedirectStandardError "$log.err"
    "detached PID $($p.Id)"
    "log: $log.out / $log.err"
    return
}

function Log([string]$m) {
    $line = "{0}  {1}" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $m
    Write-Host $line
    Add-Content -Path $log -Value $line -Encoding utf8
}

# The only files this project needs, with the exact sizes the Hub publishes.
$targets = @(
    @{ Repo = 'tpys/fuxi-2.1';       Path = (Join-Path $ModelsDir 'fuxi-2.1\fuxi-2.1.pt2');                    Bytes = 3949938963; Include = 'fuxi-2.1.pt2';      Dest = (Join-Path $ModelsDir 'fuxi-2.1') },
    @{ Repo = 'microsoft/aurora';    Path = (Join-Path $ModelsDir 'aurora\aurora-0.25-finetuned.ckpt');        Bytes = 5038339714; Include = 'aurora-0.25-finetuned.ckpt'; Dest = (Join-Path $ModelsDir 'aurora') }
)

$env:SSL_CERT_FILE = $null
$env:REQUESTS_CA_BUNDLE = $null
$env:PYTHONIOENCODING = 'utf-8'

foreach ($t in $targets) {
    $existing = 0
    if (Test-Path $t.Path) { $existing = (Get-Item $t.Path).Length }
    $t.Complete = ($existing -eq $t.Bytes)
    Log ("target {0}: {1:N1} / {2:N1} MB{3}" -f $t.Include, ($existing / 1MB), ($t.Bytes / 1MB), $(if ($t.Complete) { ' (already complete)' } else { '' }))
}

for ($round = 1; $round -le $MaxRounds; $round++) {
    $pending = @($targets | Where-Object { -not $_.Complete })
    if ($pending.Count -eq 0) { Log 'ALL TARGETS COMPLETE'; break }

    foreach ($t in $pending) {
        Log ("round {0}: fetching {1}" -f $round, $t.Include)
        & $py (Join-Path $repo 'tools\wx\fetch_models.py') get $t.Repo `
            --include $t.Include --dest $t.Dest --workers $Workers --endpoint $Endpoint 2>&1 |
            ForEach-Object { Log ("  " + $_) }
        if (Test-Path $t.Path) {
            $t.Complete = ((Get-Item $t.Path).Length -eq $t.Bytes)
        }
        if ($t.Complete) {
            Log ("done {0} ({1:N1} MB)" -f $t.Include, ((Get-Item $t.Path).Length / 1MB))
        } else {
            Log ("incomplete {0}; will retry" -f $t.Include)
        }
        $env:SSL_CERT_FILE = $null
        $env:REQUESTS_CA_BUNDLE = $null
    }
    Start-Sleep -Seconds 20
}

$stillMissing = @($targets | Where-Object { -not $_.Complete })
if ($stillMissing.Count -gt 0) {
    Log ('GAVE UP after {0} rounds: {1}' -f $MaxRounds, (($stillMissing | ForEach-Object { $_.Include }) -join ', '))
    exit 1
}
Log 'fetch_all finished ok'
exit 0
