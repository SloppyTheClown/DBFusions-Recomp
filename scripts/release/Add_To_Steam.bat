@echo off
rem Adds or updates a non-Steam shortcut to Dragon Ball Fusions, so the controller works through Steam Input.
rem
rem   Add_To_Steam.bat          add the shortcut, or update the one already there
rem   Add_To_Steam.bat remove   take it out of Steam again
rem
rem The second shortcut that older releases made, "(Original Code)", is taken out either way.
rem
rem Steam rewrites shortcuts.vdf when it exits, so it is closed while the file
rem is changed and started again afterwards (asks first). The PowerShell below
rem does the work. It does not touch saves, the game files, or other shortcuts.
rem Same script as Castlevania HoD's, except that the shortcut starts the game
rem itself, not a .bat: Steam Input ignored a game started through one (Azahar
rem test, 2026-11-24). Run it again after moving the game's folder or Documents.
rem It lives in the release's tools\ folder: the game is in the folder above,
rem its .3ds in roms\. A documents\ folder beside the game (portable) holds the saves.
rem The library art is downloaded from SteamGridDB each time, none of it comes with
rem the game. To use your own pictures, see GameArt below.
setlocal
set "DBF_SELF=%~f0"
set "DBF_ARG=%~1"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$c = [IO.File]::ReadAllText($env:DBF_SELF); iex ($c.Substring($c.IndexOf('#' + 'PSSTART')))"
set "RC=%ERRORLEVEL%"
if not defined NOPAUSE pause
exit /b %RC%

#PSSTART
$ErrorActionPreference = 'Stop'
$remove = $env:DBF_ARG -ieq 'remove'
$here = Split-Path -Parent $env:DBF_SELF
# the release: the game at the top, this script in tools\. The program finds the .3ds in roms\ by itself
$gameDir = Split-Path -Parent $here
$ownArtDir = Join-Path $here 'steam_art'
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('dbf_art_' + [Guid]::NewGuid().ToString('N'))
$games = @(
    @{ Name = 'Dragon Ball Fusions'; Exe = (Join-Path $gameDir 'DragonBallFusions.exe') }
)
# shortcuts of older releases, whose program is gone: always taken out
$oldGames = @(
    @{ Name = 'Dragon Ball Fusions (Original Code)'; Exe = (Join-Path $here 'DragonBallFusions_Original.exe') }
)

function DropTemp { if (Test-Path -LiteralPath $tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force } }
function Fail($msg) { Write-Host $msg -ForegroundColor Red; DropTemp; exit 1 }

if (-not $remove) {
    foreach ($needed in @($games | ForEach-Object { $_.Exe })) {
        if (-not (Test-Path -LiteralPath $needed)) { Fail "The game folder is incomplete, missing: $needed" }
    }
}

# --- Steam and its accounts -------------------------------------------------

$steam = $env:DBF_STEAM
if (-not $steam) {
    try { $steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam').SteamPath } catch { }
}
if (-not $steam -or -not (Test-Path -LiteralPath (Join-Path $steam 'userdata'))) {
    Fail 'Could not find Steam. Start Steam and log in once first.'
}
$steam = [IO.Path]::GetFullPath($steam)
$steamExe = Join-Path $steam 'steam.exe'

# Every account that has logged in on this PC, so each one gets the shortcut.
$users = @()
$loginUsers = Join-Path $steam 'config\loginusers.vdf'
if (Test-Path -LiteralPath $loginUsers) {
    $text = [IO.File]::ReadAllText($loginUsers)
    foreach ($m in [regex]::Matches($text, '"(7656\d{13})"\s*\{[^}]*?"AccountName"\s*"([^"]*)"')) {
        $id = [uint64]$m.Groups[1].Value - 76561197960265728
        $dir = Join-Path $steam "userdata\$id"
        if (Test-Path -LiteralPath $dir) { $users += @{ Name = $m.Groups[2].Value; Dir = $dir } }
    }
}
if (-not $users) {
    foreach ($d in Get-ChildItem -LiteralPath (Join-Path $steam 'userdata') -Directory) {
        if ($d.Name -match '^\d+$' -and $d.Name -ne '0') { $users += @{ Name = $d.Name; Dir = $d.FullName } }
    }
}
if (-not $users) { Fail 'No Steam accounts found. Start Steam and log in once first.' }

# --- binary VDF (shortcuts.vdf) ---------------------------------------------
# A map is an ArrayList of @{T = type; K = key; V = value}, in file order, so
# everything Steam wrote comes back out byte for byte.

$utf8 = New-Object System.Text.UTF8Encoding($false)

function ReadCStr {
    $start = $script:pos
    while ($script:buf[$script:pos] -ne 0) { $script:pos++ }
    $s = $utf8.GetString($script:buf, $start, $script:pos - $start)
    $script:pos++
    $s
}
function ReadRaw($n) {
    $r = New-Object byte[] $n
    [Array]::Copy($script:buf, $script:pos, $r, 0, $n)
    $script:pos += $n
    , $r
}
function ReadMap($top) {
    $list = New-Object System.Collections.ArrayList
    while ($true) {
        if ($script:pos -ge $script:buf.Length) {
            if ($top) { return , $list }
            throw 'the file ends early'
        }
        $t = $script:buf[$script:pos]; $script:pos++
        if ($t -eq 8) { return , $list }
        $k = ReadCStr
        switch ($t) {
            0       { $v = ReadMap $false }
            1       { $v = ReadCStr }
            2       { $v = [BitConverter]::ToInt32($script:buf, $script:pos); $script:pos += 4 }
            3       { $v = ReadRaw 4 }
            7       { $v = ReadRaw 8 }
            10      { $v = ReadRaw 8 }
            default { throw "unknown entry type $t" }
        }
        [void]$list.Add(@{ T = [int]$t; K = $k; V = $v })
    }
}
function WriteCStr($ms, $s) {
    $b = $utf8.GetBytes($s)
    $ms.Write($b, 0, $b.Length)
    $ms.WriteByte(0)
}
function WriteMap($ms, $list) {
    foreach ($e in $list) {
        $ms.WriteByte($e.T)
        WriteCStr $ms $e.K
        switch ($e.T) {
            0       { WriteMap $ms $e.V }
            1       { WriteCStr $ms $e.V }
            2       { $b = [BitConverter]::GetBytes([int]$e.V); $ms.Write($b, 0, 4) }
            default { $ms.Write($e.V, 0, $e.V.Length) }
        }
    }
    $ms.WriteByte(8)
}
function Field($map, $key) {
    foreach ($e in $map) { if ($e.K -ieq $key) { return $e } }
    $null
}
function SetField($map, $t, $key, $val) {
    $e = Field $map $key
    if ($e) { $e.V = $val } else { [void]$map.Add(@{ T = $t; K = $key; V = $val }) }
}

# Steam's id for a shortcut: crc32(exe + name) with the top bit set.
function ShortcutId($exe, $name) {
    $c = [long]4294967295
    foreach ($x in $utf8.GetBytes($exe + $name)) {
        $c = $c -bxor $x
        for ($i = 0; $i -lt 8; $i++) {
            if ($c -band 1) { $c = ($c -shr 1) -bxor 3988292384 } else { $c = $c -shr 1 }
        }
    }
    (($c -bxor 4294967295) -bor 2147483648) - 4294967296   # as the signed int32 Steam stores
}

function ExePath($exe) {
    $exe = $exe.Trim()
    if ($exe.StartsWith('"')) { $end = $exe.IndexOf('"', 1); if ($end -gt 0) { $exe = $exe.Substring(1, $end - 1) } }
    try { [IO.Path]::GetFullPath($exe) } catch { $exe }
}

# The id a shortcut entry uses, or would use if it has no appid yet.
function EntryUid($entry) {
    $idField = Field $entry 'appid'
    if ($idField) { return [uint32]([long]$idField.V -band 4294967295) }
    $exeField = Field $entry 'Exe'
    if (-not $exeField) { $exeField = Field $entry 'exe' }
    $nameField = Field $entry 'appname'
    if ($exeField -and $nameField) {
        return [uint32]([long](ShortcutId $exeField.V $nameField.V) -band 4294967295)
    }
    $null
}

# Ours by the program it starts. Never by name alone: another shortcut may be
# called Dragon Ball Fusions too.
function IsTarget($entry, $game) {
    $exeField = Field $entry 'Exe'
    if (-not $exeField) { $exeField = Field $entry 'exe' }
    if (-not $exeField) { return $false }
    $p = ExePath $exeField.V
    if ($p -ieq $game.Exe) { return $true }
    # this folder was moved: same program name and shortcut name
    $nameField = Field $entry 'appname'
    return ($nameField -and $nameField.V -ieq $game.Name -and (Split-Path -Leaf $p) -ieq (Split-Path -Leaf $game.Exe))
}

# --- library art ------------------------------------------------------------
# Not shipped with the game: downloaded from SteamGridDB on each run (no account or
# key needed) and copied into Steam's grid folder of each account. File names there:
# <id>p = 600x900 capsule, <id> = 920x430 header, <id>_hero = library banner,
# <id>_logo = logo over the banner. <id>_icon is our own name, the shortcut points at it;
# it is the program's own icon, icon.png beside this script.
# Page = the picture's page on www.steamgriddb.com, By = who made it.

$artSite = 'https://cdn2.steamgriddb.com/'
if ($env:DBF_ART_SITE) { $artSite = $env:DBF_ART_SITE }   # for tests
$artFiles = @(
    @{ File = 'capsule_600x900.png';          Url = 'grid/188001cc2188fd200c43e2ccc15619b9.png'; Page = 'grid/80802';  By = 'The_Maxious' },
    @{ File = 'header_920x430.png';           Url = 'grid/cc2de98ed0d4bd0e0a0d9aac3d9cbb5a.png'; Page = 'grid/80803';  By = 'The_Maxious' },
    @{ File = 'hero.png';                     Url = 'hero/9103c8c82514f39d8360c7430c4ee557.png'; Page = 'hero/10002';  By = 'The_Maxious' },
    @{ File = 'logo.png';                     Url = 'logo/7c1bbdaebec5e20e91db1fe61221228f.png'; Page = 'logo/12575';  By = 'The_Maxious' }
)
$artKinds = @(
    @{ Suffix = 'p';     File = 'capsule_600x900.png' },
    @{ Suffix = '';      File = 'header_920x430.png' },
    @{ Suffix = '_hero'; File = 'hero.png' },
    @{ Suffix = '_logo'; File = 'logo.png' },
    @{ Suffix = '_icon'; File = 'icon.png' }
)
$imageExts = @('.png', '.jpg', '.jpeg')

function ClearArt($grid, $uid) {
    foreach ($kind in $artKinds) { ClearKind $grid $uid $kind.Suffix }
}

function ClearKind($grid, $uid, $suffix) {
    foreach ($ext in $imageExts) {
        $f = Join-Path $grid "$uid$suffix$ext"
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f }
    }
}

# Downloads into $tempDir. A picture that can't be had is skipped: Steam keeps the one it has.
function GetArt {
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    Add-Type -AssemblyName System.Drawing
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $ProgressPreference = 'SilentlyContinue'   # the progress bar makes downloads very slow in PowerShell 5
    $makers = @()
    Write-Host 'Getting the library art from SteamGridDB ...'
    foreach ($a in $artFiles) {
        if (Test-Path -LiteralPath (Join-Path $ownArtDir $a.File)) { continue }
        $target = Join-Path $tempDir $a.File
        $part = "$target.part"
        try {
            Invoke-WebRequest -Uri ($artSite + $a.Url) -OutFile $part -UseBasicParsing -TimeoutSec 30 -UserAgent 'Add_To_Steam'
            # Opening it proves that it is a picture. The logo is 5446 wide, far more than Steam shows.
            $image = [Drawing.Image]::FromFile($part)
            try {
                if ($a.File -eq 'logo.png' -and $image.Width -gt 1280) {
                    $small = New-Object Drawing.Bitmap $image, 1280, ([int]($image.Height * 1280 / $image.Width))
                    $small.Save($target, [Drawing.Imaging.ImageFormat]::Png)
                    $small.Dispose()
                }
            } finally { $image.Dispose() }
            if (-not (Test-Path -LiteralPath $target)) { Move-Item -LiteralPath $part -Destination $target }
            if ($makers -notcontains $a.By) { $makers += $a.By }
        } catch {
            Write-Host "  Could not get $($a.File): $($_.Exception.Message)" -ForegroundColor Yellow
            if ($_.Exception -is [Net.WebException] -and -not $_.Exception.Response) { break }   # no connection, don't wait for each
        }
    }
    if ($makers) { Write-Host "  Art by $($makers -join ', ') (steamgriddb.com/game/5258549)" }
    else { Write-Host '  No art downloaded. The shortcut works without it; run this again later to add it.' }
}

# Your own pictures win: put files with the names above in steam_art\ beside this script.
function GameArt {
    $found = @{}
    foreach ($kind in $artKinds) {
        $f = @($ownArtDir, $tempDir, $here) | ForEach-Object { Join-Path $_ $kind.File } |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if ($f) { $found[$kind.Suffix] = $f }
    }
    return $found
}

if (-not $remove) {
    # the game's own choice when started w/o --data (zakuro release.rs): documents\ beside it when there is one
    # (portable), else Documents\DbFusions. Given here anyway: the mod loader finds the shortcut by it
    $portable = Join-Path $gameDir 'documents'
    if (Test-Path -LiteralPath $portable -PathType Container) {
        $dataDir = $portable
    } else {
        $docs = [Environment]::GetFolderPath('MyDocuments')
        if (-not $docs) { Fail 'Could not find the Documents folder.' }
        $dataDir = Join-Path $docs 'DbFusions'
    }
    $launchOptions = '--data "' + $dataDir + '"'
    $startDir = $gameDir + '\'
    GetArt
}

# --- Steam must be closed: it rewrites shortcuts.vdf when it exits ----------

$restart = $false
$running = @(Get-Process steam -ErrorAction SilentlyContinue | Where-Object {
    -not $_.Path -or ([IO.Path]::GetFullPath($_.Path) -ieq $steamExe) })
if ($running) {
    Write-Host 'Steam has to be closed while its shortcuts are changed. It is started again afterwards.'
    # the game's own "Add to Steam" button has asked already (runtime/setup_screen.rs)
    $answer = if ($env:DBF_CLOSE_STEAM -eq '1') { 'Y' } else { Read-Host 'Close Steam now? [Y/N]' }
    if ($answer -notmatch '^\s*[Yy]') { Fail 'Nothing was changed.' }
    Start-Process -FilePath $steamExe -ArgumentList '-shutdown'
    $deadline = (Get-Date).AddSeconds(60)
    while (Get-Process -Id $running.Id -ErrorAction SilentlyContinue) {
        if ((Get-Date) -gt $deadline) { Fail 'Steam did not close within a minute. Close it yourself and run this again.' }
        Start-Sleep -Milliseconds 500
    }
    $restart = $true
}

# --- per account ------------------------------------------------------------

$failed = $false
foreach ($u in $users) {
    $config = Join-Path $u.Dir 'config'
    $file   = Join-Path $config 'shortcuts.vdf'
    $grid   = Join-Path $config 'grid'
    try {
        if (Test-Path -LiteralPath $file) {
            $script:buf = [IO.File]::ReadAllBytes($file); $script:pos = 0
            $root = ReadMap $true
        } else {
            $root = New-Object System.Collections.ArrayList
        }
        $shortcuts = Field $root 'shortcuts'
        if (-not $shortcuts) {
            $shortcuts = @{ T = 0; K = 'shortcuts'; V = (New-Object System.Collections.ArrayList) }
            [void]$root.Add($shortcuts)
        }
        $list = $shortcuts.V
        $done = @()

        foreach ($game in $oldGames) {
            foreach ($e in @($list)) {
                if ($e.T -ne 0 -or -not (IsTarget $e.V $game)) { continue }
                $uid = EntryUid $e.V
                if ($uid -and (Test-Path -LiteralPath $grid)) { ClearArt $grid $uid }
                $done += "removed $((Field $e.V 'appname').V)"
                $list.Remove($e)
            }
        }

        foreach ($game in $games) {
            $shortcutName = $game.Name
            $exeValue = '"' + $game.Exe + '"'
            $shortcutId = ShortcutId $exeValue $shortcutName
            $targets = @()
            foreach ($e in @($list)) {
                if ($e.T -ne 0) { continue }
                if (IsTarget $e.V $game) { $targets += $e }
            }

            if ($remove) {
                foreach ($e in $targets) {
                    $uid = EntryUid $e.V
                    if ($uid -and (Test-Path -LiteralPath $grid)) { ClearArt $grid $uid }
                    $name = (Field $e.V 'appname').V
                    $list.Remove($e)
                    $done += "removed $name"
                }
                if (-not $targets) { $done += "$shortcutName was not there" }
            } else {
                $entry = $null
                if ($targets.Count -gt 0) {
                    $entry = $targets[0].V
                    for ($i = 1; $i -lt $targets.Count; $i++) {
                        $dup = $targets[$i]
                        $uid = EntryUid $dup.V
                        if ($uid -and (Test-Path -LiteralPath $grid)) { ClearArt $grid $uid }
                        $list.Remove($dup)
                    }
                }
                $oldUid = $null
                if ($entry) {
                    $what = 'updated'
                    $oldUid = EntryUid $entry
                } else {
                    $what = 'added'
                    $entry = New-Object System.Collections.ArrayList
                    $fields = @(
                        @(2, 'appid', $shortcutId), @(1, 'appname', $shortcutName),
                        @(1, 'Exe', $exeValue), @(1, 'StartDir', $startDir),
                        @(1, 'icon', ''), @(1, 'ShortcutPath', ''),
                        @(1, 'LaunchOptions', $launchOptions),
                        @(2, 'IsHidden', 0), @(2, 'AllowDesktopConfig', 1),
                        @(2, 'AllowOverlay', 1), @(2, 'OpenVR', 0), @(2, 'Devkit', 0),
                        @(1, 'DevkitGameID', ''), @(2, 'DevkitOverrideAppID', 0),
                        @(2, 'LastPlayTime', 0), @(1, 'FlatpakAppID', ''),
                        @(1, 'sortas', ''), @(0, 'tags', (New-Object System.Collections.ArrayList))
                    )
                    foreach ($f in $fields) { [void]$entry.Add(@{ T = $f[0]; K = $f[1]; V = $f[2] }) }
                    [void]$list.Add(@{ T = 0; K = ''; V = $entry })
                }

                SetField $entry 1 'appname' $shortcutName
                SetField $entry 1 'Exe' $exeValue
                SetField $entry 1 'StartDir' $startDir
                SetField $entry 1 'LaunchOptions' $launchOptions
                SetField $entry 2 'appid' $shortcutId

                $tagField = Field $entry 'tags'
                if (-not $tagField) {
                    $tags = New-Object System.Collections.ArrayList
                    [void]$tags.Add(@{ T = 1; K = '0'; V = 'DragonBallFusions' })
                    [void]$entry.Add(@{ T = 0; K = 'tags'; V = $tags })
                } elseif ($tagField.V.Count -eq 0) {
                    [void]$tagField.V.Add(@{ T = 1; K = '0'; V = 'DragonBallFusions' })
                }

                $newUid = [uint32]([long]$shortcutId -band 4294967295)
                $art = GameArt
                if ($art.Count -and -not (Test-Path -LiteralPath $grid)) { New-Item -ItemType Directory -Path $grid | Out-Null }
                foreach ($kind in $artKinds) {
                    $suffix = $kind.Suffix
                    if ($oldUid -and $oldUid -ne $newUid) {
                        # the game folder moved, so the id changed: take the art along
                        foreach ($ext in $imageExts) {
                            $f = Join-Path $grid "$oldUid$suffix$ext"
                            if (Test-Path -LiteralPath $f) { Move-Item -LiteralPath $f -Destination (Join-Path $grid "$newUid$suffix$ext") -Force }
                        }
                    }
                    if ($art[$suffix]) {
                        ClearKind $grid $newUid $suffix
                        Copy-Item -LiteralPath $art[$suffix] -Destination (Join-Path $grid "$newUid$suffix.png")
                    }
                }
                $iconFile = Join-Path $grid "${newUid}_icon.png"
                if (Test-Path -LiteralPath $iconFile) { SetField $entry 1 'icon' $iconFile }
                $done += "$what $shortcutName"
            }
        }

        # entries are keyed 0, 1, 2 ...
        for ($i = 0; $i -lt $list.Count; $i++) { $list[$i].K = [string]$i }

        $ms = New-Object System.IO.MemoryStream
        WriteMap $ms $root
        if (-not (Test-Path -LiteralPath $config)) { New-Item -ItemType Directory -Path $config | Out-Null }
        if (Test-Path -LiteralPath $file) { Copy-Item -LiteralPath $file -Destination "$file.bak" -Force }
        [IO.File]::WriteAllBytes($file, $ms.ToArray())

        Write-Host "$($u.Name): $($done -join ', ')"
    } catch {
        Write-Host "$($u.Name): FAILED, left unchanged - $($_.Exception.Message)" -ForegroundColor Red
        $failed = $true
    }
}

DropTemp
if ($restart) { Start-Process -FilePath $steamExe }
if ($failed) { exit 1 }
if (-not $remove) {
    Write-Host 'Done. The shortcut is in Steam.'
    if (-not $restart) { Write-Host 'Start Steam to see it.' }
}
exit 0
