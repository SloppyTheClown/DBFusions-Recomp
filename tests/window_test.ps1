# Opens the PC build muted on a save state (slot 1 of $data), plays a list of keys in it by window messages, captures only its own window.
# Steps: "x" taps a key, "l:1900" holds it that many ms, "wait:500", "shot:name", "click:x:y" in window pixels.
param($exe = "F:/Builds/FusionsRecomp/port/target/release/dragon-ball-fusions.exe", $data, $tag, $steps,
      $rom = "F:/Builds/FusionsRecomp/play/game/Dragon Ball Fusions (USA) (Decrypted).3ds")
$w = 'F:/Builds/FusionsRecomp'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;using System.Runtime.InteropServices;
public struct R{public int L,T,Rr,B;}
public class W{[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern uint MapVirtualKey(uint c,uint t);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);}
"@
$env:RUST_LOG = 'info'; $env:FUSIONS_SKIP_LOG = '1'
$p = Start-Process $exe -ArgumentList "--mute --data $data `"$rom`"" -PassThru -RedirectStandardError "$w/${tag}.log" -RedirectStandardOutput "$w/${tag}_out.log"
$keys = @{ enter = 0x0D; esc = 0x1B; f8 = 0x77; left = 0x25; right = 0x27 }
Start-Sleep 7; $p.Refresh(); $h = $p.MainWindowHandle
foreach ($step in $steps.Split(',')) {
    if ($p.HasExited) { "exited early: $($p.ExitCode)"; break }
    $part = $step.Split(':')
    if ($part[0] -eq 'wait') { Start-Sleep -Milliseconds $part[1] }
    elseif ($part[0] -eq 'click') {
        $at = [IntPtr]([int]$part[1] + 65536 * [int]$part[2])
        # together: the real pointer is elsewhere, so Windows reports "mouse left" soon after the move
        [void][W]::PostMessage($h, 0x200, [IntPtr]0, $at); [void][W]::PostMessage($h, 0x201, [IntPtr]1, $at)
        [void][W]::PostMessage($h, 0x202, [IntPtr]0, $at); Start-Sleep -Milliseconds 250 }
    elseif ($part[0] -eq 'scene') {  # press A until an animated scene plays, 90 s at most
        $x = [IntPtr](1 + [long][W]::MapVirtualKey(0x58, 0) * 65536); $end = (Get-Date).AddSeconds(90)
        while ((Get-Date) -lt $end -and -not (Select-String -Path "$w/${tag}.log" -Pattern 'scene \S+ story 1 phase 3 ended 0' -Quiet)) {
            [void][W]::PostMessage($h, 0x100, [IntPtr]0x58, $x); Start-Sleep -Milliseconds 90
            [void][W]::PostMessage($h, 0x101, [IntPtr]0x58, [IntPtr](3221225473 + [long][W]::MapVirtualKey(0x58, 0) * 65536)); Start-Sleep -Milliseconds 250 } }
    elseif ($part[0] -eq 'shot') {
        $r = New-Object R; [void][W]::GetWindowRect($h, [ref]$r)
        if ($r.Rr -le $r.L) { continue }
        $b = New-Object Drawing.Bitmap ($r.Rr - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $d = $g.GetHdc()
        [void][W]::PrintWindow($h, $d, 2); $g.ReleaseHdc($d); $b.Save("$w/${tag}_$($part[1]).png") }
    else {
        $vk = if ($keys.ContainsKey($part[0])) { $keys[$part[0]] } else { [int][char]$part[0].ToUpper() }
        $scan = [long][W]::MapVirtualKey($vk, 0); if ($vk -in 0x25, 0x27) { $scan += 0x100 }
        $hold = if ($part.Count -gt 1) { [int]$part[1] } else { 100 }
        [void][W]::PostMessage($h, 0x100, [IntPtr]$vk, [IntPtr](1 + $scan * 65536)); Start-Sleep -Milliseconds $hold
        [void][W]::PostMessage($h, 0x101, [IntPtr]$vk, [IntPtr](3221225473 + $scan * 65536)); Start-Sleep -Milliseconds 250 }
}
if (-not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(8000)) { Stop-Process -Id $p.Id; 'had to stop it' } else { "closed cleanly $($p.ExitCode)" } }
Select-String -Path "$w/${tag}.log" -Pattern 'asked|scene|ERROR|panicked' | Select-Object -First 25 | ForEach-Object { $_.Line }
