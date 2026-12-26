# Opens the PC build muted on a save state (slot 1 of $data), plays a list of keys in it by window messages, captures only its own window.
# Steps: "x" taps a key, "l:1900" holds it that many ms, "wait:500", "shot:name", "film:name:count", "click:x:y" in window pixels ("click:x:y:200" holds it 200 ms, for the touch screen),
# "size:1880:1040" makes the window that large,
# "file:F:\a.avt" answers the file dialog that is open,
# "window:Dragon Ball Fusions - Save" goes on in that window of the game (its title's start; "window:" is the game's own again), "close" closes that one,
# "minimize" and "restore" do that to the window it is in, without the focus.
param($exe = "$(& $PSScriptRoot/work_folder.ps1)/port/target/release/dragon-ball-fusions.exe", $data, $tag, $steps,
      $rom = "$(& $PSScriptRoot/work_folder.ps1)/play/game/Dragon Ball Fusions (USA) (Decrypted).3ds", $more = "")
$w = & $PSScriptRoot/work_folder.ps1
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;using System.Runtime.InteropServices;
public class W{
[DllImport("user32.dll")]public static extern uint MapVirtualKey(uint c,uint t);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
public static void Click(IntPtr h,IntPtr at){PostMessage(h,0x200,(IntPtr)0,at);PostMessage(h,0x201,(IntPtr)1,at);PostMessage(h,0x202,(IntPtr)0,at);}
[DllImport("user32.dll")]public static extern bool ShowWindow(IntPtr h,int how);
[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int t,uint f);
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
if (-not $env:RUST_LOG) { $env:RUST_LOG = 'info' }; $env:FUSIONS_SKIP_LOG = '1'
# on the last screen and without the focus, so the computer can be used while this runs; FUSIONS_TEST_WINDOW=x,y set outside wins
. $PSScriptRoot/test_screen.ps1
$arguments = "--mute $testRenderer $more --data $data" + $(if ($rom) { " `"$rom`"" })  # -rom "" starts it as a double click does

# F2, F9 and the menus save the settings: a copy beside the test's data, never the user's own (%APPDATA%\zakuro)
if ("$data") {
    $ownSettings = Join-Path (New-Item -ItemType Directory -Force "$data/appdata/zakuro").FullName 'settings.toml'
    if (-not (Test-Path $ownSettings) -and (Test-Path "$env:APPDATA/zakuro/settings.toml")) { Copy-Item "$env:APPDATA/zakuro/settings.toml" $ownSettings }
    $env:APPDATA = (Resolve-Path "$data/appdata").ProviderPath }
$p = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardError "$w/${tag}.log" -RedirectStandardOutput "$w/${tag}_out.log"
$keys = @{ enter = 0x0D; tab = 0x09; space = 0x20; back = 0x08; esc = 0x1B; f1 = 0x70; f2 = 0x71; f3 = 0x72; f5 = 0x74; f8 = 0x77; f9 = 0x78; f10 = 0x79; f11 = 0x7A; left = 0x25; up = 0x26; right = 0x27; down = 0x28 }
Wait-Behind $p 7; $p.Refresh(); # by its title: behind the others, MainWindowHandle may be winit's own small window
$h = $own = [W]::Titled($p.Id, 'Dragon Ball Fusions'); "title: $($p.MainWindowTitle)"
foreach ($step in $steps.Split(',')) {
    [Behind]::Put($p.Id)  # one that opened since
    if ($p.HasExited) { "exited early: $($p.ExitCode)"; break }
    $part = $step.Split(':')
    if ($part[0] -eq 'wait') { Start-Sleep -Milliseconds $part[1] }
    elseif ($part[0] -eq 'click') {
        $at = [IntPtr]([int]$part[1] + 65536 * [int]$part[2])
        # together: the real pointer is elsewhere, so Windows reports "mouse left" soon after the move
        if ($part.Count -gt 3) {  # the game only sees a touch that lasts a few frames
            [void][W]::PostMessage($h, 0x200, [IntPtr]0, $at); [void][W]::PostMessage($h, 0x201, [IntPtr]1, $at)
            Start-Sleep -Milliseconds $part[3]; [void][W]::PostMessage($h, 0x202, [IntPtr]0, $at)
        } else { [W]::Click($h, $at) }  # without a gap: a "mouse left" before the button is up loses the click
        Start-Sleep -Milliseconds 250 }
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
    elseif ($part[0] -eq 'hover') {  # hover:x:y, for half a second; Windows says between the moves that the real pointer isn't there; winit drops a move to the same place, so x changes
        1..25 | ForEach-Object { [void][W]::PostMessage($h, 0x200, [IntPtr]0, [IntPtr]([int]$part[1] + $_ % 2 + 65536 * [int]$part[2])); Start-Sleep -Milliseconds 20 } }
    elseif ($part[0] -eq 'size') { [void][W]::SetWindowPos($h, [IntPtr]0, 0, 0, [int]$part[1], [int]$part[2], 0x16); Start-Sleep -Milliseconds 700 }  # size:w:h, neither moved nor activated nor raised
    elseif ($part[0] -eq 'minimize') { [void][W]::ShowWindow($h, 7); Start-Sleep -Milliseconds 500 }  # SW_SHOWMINNOACTIVE
    elseif ($part[0] -eq 'restore') { [void][W]::ShowWindow($h, 4); [void][W]::SetWindowPos($h, [IntPtr]1, 0, 0, 0, 0, 0x13); Start-Sleep -Milliseconds 700 }  # SW_SHOWNOACTIVATE, to the bottom
    elseif ($part[0] -eq 'close') { [void][W]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0); $h = $own; Start-Sleep -Milliseconds 500 }  # WM_CLOSE, then the game's window again
    elseif ($part[0] -eq 'scene') {  # press A until an animated scene plays, 90 s at most
        $x = [IntPtr](1 + [long][W]::MapVirtualKey(0x58, 0) * 65536); $end = (Get-Date).AddSeconds(90)
        while ((Get-Date) -lt $end -and -not (Select-String -Path "$w/${tag}.log" -Pattern 'scene \S+ story 1 phase 3 ended 0' -Quiet)) {
            [void][W]::PostMessage($h, 0x100, [IntPtr]0x58, $x); Start-Sleep -Milliseconds 90
            [void][W]::PostMessage($h, 0x101, [IntPtr]0x58, [IntPtr](3221225473 + [long][W]::MapVirtualKey(0x58, 0) * 65536)); Start-Sleep -Milliseconds 250 } }
    elseif ($part[0] -eq 'film') {  # film:name:n, n pictures one right after the other: something that shows for a frame only
        0..([int]$part[2] - 1) | ForEach-Object { Save-WindowPicture $h ("$w/${tag}_$($part[1])_{0:d3}.png" -f $_) } }
    elseif ($part[0] -eq 'shot') {
        Save-WindowPicture $h "$w/${tag}_$($part[1]).png" }
    else {
        $vk = if ($keys.ContainsKey($part[0])) { $keys[$part[0]] } else { [int][char]$part[0].ToUpper() }
        $scan = [long][W]::MapVirtualKey($vk, 0); if ($vk -in 0x25..0x28) { $scan += 0x100 }
        $hold = if ($part.Count -gt 1) { [int]$part[1] } else { 100 }
        [void][W]::PostMessage($h, 0x100, [IntPtr]$vk, [IntPtr](1 + $scan * 65536)); Start-Sleep -Milliseconds $hold
        [void][W]::PostMessage($h, 0x101, [IntPtr]$vk, [IntPtr](3221225473 + $scan * 65536)); Start-Sleep -Milliseconds 250 }
}
if (-not $p.HasExited) { # WM_CLOSE to the window found by its title: MainWindowHandle may be winit's own small one, which doesn't close
    [void]$p.CloseMainWindow(); [void][W]::PostMessage($own, 0x10, [IntPtr]0, [IntPtr]0); if (-not $p.WaitForExit(8000)) { Stop-Process -Id $p.Id; 'had to stop it' } else { "closed cleanly $($p.ExitCode)" } }
Select-String -Path "$w/${tag}.log" -Pattern 'asked|scene|ERROR|panicked' | Select-Object -First 25 | ForEach-Object { $_.Line }
