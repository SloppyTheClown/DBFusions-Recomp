# The RECOMP_WORK folder: the environment variable, local_settings.txt, or <parent>\Build\port (as in port_paths.py)
$repo = Split-Path $PSScriptRoot
$settings = Join-Path $repo 'local_settings.txt'
if ($env:RECOMP_WORK) { return $env:RECOMP_WORK }
if (Test-Path $settings) {
    $line = Get-Content $settings | Where-Object { $_ -like 'RECOMP_WORK=*' } | Select-Object -First 1
    if ($line) { return $line.Split('=', 2)[1].Trim() }
}
"$(Split-Path $repo)/Build/port".Replace('\', '/')
