# Opens the PC build muted on a save state (slot 1 of $data), plays a list of keys in it by window messages, captures only its own window.
# Steps: "x" taps a key, "l:1900" holds it that many ms, "wait:500", "shot:name", "click:x:y" in window pixels,
# "file:F:\a.avt" answers the file dialog that is open,
# "window:Save editor" goes on in that window of the game (its title's start; "window:" is the game's own again).
param($exe = "$(& $PSScriptRoot/work_folder.ps1)/port/target/release/dragon-ball-fusions.exe", $data, $tag, $steps,
      $rom = "$(& $PSScriptRoot/work_folder.ps1)/play/game/Dragon Ball Fusions (USA) (Decrypted).3ds", $more = "")
$w = & $PSScriptRoot/work_folder.ps1
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;using System.Runtime.InteropServices;
public struct R{public int L,T,Rr,B;}
public class W{[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern uint MapVirtualKey(uint c,uint t);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
public delegate bool Each(IntPtr h,IntPtr l);
[DllImport("user32.dll")]static extern bool EnumWindows(Each e,IntPtr l);
[DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
[DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetWindowText(IntPtr h,System.Text.StringBuilder s,int n);
public static IntPtr Titled(int process,string start){IntPtr found=IntPtr.Zero;EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 var s=new System.Text.StringBuilder(300);GetWindowText(h,s,300);
 if(p==process&&IsWindowVisible(h)&&s.ToString().StartsWith(start))found=h;return true;},IntPtr.Zero);return found;}
[DllImport("user32.dll")]static extern bool EnumChildWindows(IntPtr p,Each e,IntPtr l);
[DllImport("user32.dll")]static extern int GetDlgCtrlID(IntPtr h);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetClassName(IntPtr h,System.Text.StringBuilder s,int n);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr SendMessageTimeout(IntPtr h,uint m,IntPtr w,string l,uint f,uint ms,out IntPtr r);
static string Class(IntPtr h){var s=new System.Text.StringBuilder(99);GetClassName(h,s,99);return s.ToString();}
// "#32770" is the class of every Windows dialog; the box for the file name is 1148 when opening, 1001 when saving
public static IntPtr Dialog(int process){IntPtr found=IntPtr.Zero;EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 if(p==process&&IsWindowVisible(h)&&Class(h)=="#32770")found=h;return true;},IntPtr.Zero);return found;}
public static IntPtr NameBox(IntPtr d){IntPtr found=IntPtr.Zero;EnumChildWindows(d,(h,l)=>{int id=GetDlgCtrlID(h);
 if(Class(h)=="Edit"&&IsWindowVisible(h)&&(id==1148||id==1001))found=h;return true;},IntPtr.Zero);return found;}}
"@
$env:RUST_LOG = 'info'; $env:FUSIONS_SKIP_LOG = '1'
$arguments = "--mute $more --data $data" + $(if ($rom) { " `"$rom`"" })  # -rom "" starts it as a double click does

# on the last screen and without the focus, so the computer can be used while this runs; FUSIONS_TEST_WINDOW=x,y set outside wins
if (-not $env:FUSIONS_TEST_WINDOW) {
    Add-Type -AssemblyName System.Windows.Forms; $area = [Windows.Forms.Screen]::AllScreens[-1].WorkingArea; $env:FUSIONS_TEST_WINDOW = "$($area.X + 20),$($area.Y + 20)" }
$p = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardError "$w/${tag}.log" -RedirectStandardOutput "$w/${tag}_out.log"
$keys = @{ enter = 0x0D; esc = 0x1B; f8 = 0x77; left = 0x25; up = 0x26; right = 0x27; down = 0x28 }
Start-Sleep 7; $p.Refresh(); $h = $own = $p.MainWindowHandle; "title: $($p.MainWindowTitle)"
foreach ($step in $steps.Split(',')) {
    if ($p.HasExited) { "exited early: $($p.ExitCode)"; break }
    $part = $step.Split(':')
    if ($part[0] -eq 'wait') { Start-Sleep -Milliseconds $part[1] }
    elseif ($part[0] -eq 'click') {
        $at = [IntPtr]([int]$part[1] + 65536 * [int]$part[2])
        # together: the real pointer is elsewhere, so Windows reports "mouse left" soon after the move
        [void][W]::PostMessage($h, 0x200, [IntPtr]0, $at); [void][W]::PostMessage($h, 0x201, [IntPtr]1, $at)
        [void][W]::PostMessage($h, 0x202, [IntPtr]0, $at); Start-Sleep -Milliseconds 250 }
    elseif ($part[0] -eq 'file') {
        $box = [IntPtr]::Zero; $end = (Get-Date).AddSeconds(8)
        while ($box -eq [IntPtr]::Zero -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 300; $dialog = [W]::Dialog($p.Id); $box = [W]::NameBox($dialog) }
        if ($box -eq [IntPtr]::Zero) { 'FAILED no file dialog'; break }
        $got = [IntPtr]::Zero; Start-Sleep -Milliseconds 600
        [void][W]::SendMessageTimeout($box, 0xC, [IntPtr]0, $step.Substring(5), 2, 3000, [ref]$got)  # WM_SETTEXT
        Start-Sleep -Milliseconds 200; [void][W]::PostMessage($dialog, 0x111, [IntPtr]1, [IntPtr]0); Start-Sleep -Milliseconds 1200 }  # WM_COMMAND, IDOK
    elseif ($part[0] -eq 'window') {
        $h = if ($part[1]) { [W]::Titled($p.Id, $part[1]) } else { $own }
        if ($h -eq [IntPtr]::Zero) { "FAILED no window '$($part[1])'"; break } }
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
        $scan = [long][W]::MapVirtualKey($vk, 0); if ($vk -in 0x25..0x28) { $scan += 0x100 }
        $hold = if ($part.Count -gt 1) { [int]$part[1] } else { 100 }
        [void][W]::PostMessage($h, 0x100, [IntPtr]$vk, [IntPtr](1 + $scan * 65536)); Start-Sleep -Milliseconds $hold
        [void][W]::PostMessage($h, 0x101, [IntPtr]$vk, [IntPtr](3221225473 + $scan * 65536)); Start-Sleep -Milliseconds 250 }
}
if (-not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(8000)) { Stop-Process -Id $p.Id; 'had to stop it' } else { "closed cleanly $($p.ExitCode)" } }
Select-String -Path "$w/${tag}.log" -Pattern 'asked|scene|ERROR|panicked' | Select-Object -First 25 | ForEach-Object { $_.Line }
