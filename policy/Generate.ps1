$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    blood test
    if ($LASTEXITCODE) { throw 'Blood tests failed' }
    $table = (blood run | Out-String).Trim()
    if ($LASTEXITCODE) { throw 'Blood generator failed' }
    if ($table -notmatch '^\[\(\d+, \d+\)(, \(\d+, \d+\)){9}\]$') { throw 'Unexpected shortcut data' }
    $pairs = [regex]::Matches($table, '\(\d+, \d+\)') | ForEach-Object { $_.Value }
    if (($pairs | Sort-Object -Unique).Count -ne 10) { throw 'Duplicate shortcuts' }
    Set-Content defaults.in $table -Encoding ascii
} finally { Pop-Location }
