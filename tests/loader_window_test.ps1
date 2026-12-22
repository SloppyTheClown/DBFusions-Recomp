# Opens the mod loader on a throwaway data folder, plays a list of steps in it by window messages, captures only its own windows.
# Steps, separated by ";": "click:x:y" in the window's content, "file:<path>" answers the file dialog that is open (several: "a" "b"),
# "cancel" closes that dialog, "message" prints and closes a message box, "key:<virtual key in hex>", "wait:ms", "shot:name",
# "again" starts the loader a second time and prints how many loaders are left, "game" prints the running game's process id.
# Example: -steps "click:35:70;file:F:\mods\Tora-1.0.0.zip;wait:500;shot:installed"
param([Parameter(Mandatory)]$loader, [Parameter(Mandatory)]$data, [Parameter(Mandatory)]$tag, [Parameter(Mandatory)]$steps,
      $out = (& $PSScriptRoot/work_folder.ps1), $more = "")
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $loader)) { Write-Error "no loader at $loader"; exit 1 }
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;using System.Collections.Generic;using System.Runtime.InteropServices;using System.Text;
public struct Box{public int L,T,R,B;}
public class Win{
public delegate bool Each(IntPtr h,IntPtr l);
[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out Box r);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr SendMessageTimeout(IntPtr h,uint m,IntPtr w,string l,uint f,uint ms,out IntPtr r);
[DllImport("user32.dll")]static extern bool EnumWindows(Each e,IntPtr l);
[DllImport("user32.dll")]static extern bool EnumChildWindows(IntPtr p,Each e,IntPtr l);
[DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
[DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")]static extern int GetDlgCtrlID(IntPtr h);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetClassName(IntPtr h,StringBuilder s,int n);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
static string Class(IntPtr h){var s=new StringBuilder(99);GetClassName(h,s,99);return s.ToString();}
public static string Text(IntPtr h){var s=new StringBuilder(999);GetWindowText(h,s,999);return s.ToString();}
// "#32770" is the class of every Windows dialog
public static IntPtr Dialog(int process){IntPtr found=IntPtr.Zero;EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 if(p==process&&IsWindowVisible(h)&&Class(h)=="#32770")found=h;return true;},IntPtr.Zero);return found;}
// the box for the file name: control 1148 (cmb13) in an open dialog, 1001 in a save dialog
public static IntPtr NameBox(IntPtr d){IntPtr found=IntPtr.Zero;EnumChildWindows(d,(h,l)=>{int id=GetDlgCtrlID(h);
 if(Class(h)=="Edit"&&IsWindowVisible(h)&&(id==1148||id==1001))found=h;return true;},IntPtr.Zero);return found;}
// by its class: winit has a second visible window ("Winit Thread Event Target") that Process.MainWindowHandle may be
public static IntPtr Loader(int process){IntPtr found=IntPtr.Zero;EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 if(p==process&&IsWindowVisible(h)&&Class(h)=="Window Class")found=h;return true;},IntPtr.Zero);return found;}
public static string All(int process){var s=new StringBuilder();EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 if(p==process)s.Append("\n  "+Class(h)+" '"+Text(h)+"' visible "+IsWindowVisible(h));return true;},IntPtr.Zero);return s.ToString();}
public static string Texts(IntPtr d){var s=new StringBuilder(Text(d));EnumChildWindows(d,(h,l)=>{if(Class(h)=="Static"&&Text(h)!="")s.Append(" | "+Text(h));return true;},IntPtr.Zero);return s.ToString();}
}
"@
$name = [IO.Path]::GetFileNameWithoutExtension($loader)
$arguments = "--data `"$data`" $more"
# on the last screen and without the focus, so the computer can be used while this runs; FUSIONS_TEST_WINDOW=x,y set outside wins
if (-not $env:FUSIONS_TEST_WINDOW) {
    Add-Type -AssemblyName System.Windows.Forms; $area = [Windows.Forms.Screen]::AllScreens[-1].WorkingArea; $env:FUSIONS_TEST_WINDOW = "$($area.X + 20),$($area.Y + 20)" }
$process = Start-Process $loader -ArgumentList $arguments -PassThru
function Wait-For($what, $seconds, [scriptblock]$look) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { $found = & $look; if ($found) { return $found }; Start-Sleep -Milliseconds 100 }
    if ($what) { throw "no $what after $seconds s" }
}
$failed = 0
try {
    $window = Wait-For 'loader window' 15 { $process.Refresh(); if ($process.HasExited) { throw "the loader ended: $($process.ExitCode)" }; $w = [Win]::Loader($process.Id); if ($w -ne [IntPtr]::Zero) { $w } }
    Start-Sleep -Milliseconds 800
    foreach ($step in $steps.Split(';')) {
        if ($process.HasExited) { throw "the loader ended before '$step': $($process.ExitCode)" }
        $verb, $rest = $step.Split(':', 2)
        switch ($verb) {
            'wait' { Start-Sleep -Milliseconds $rest }
            'click' {
                $x, $y = $rest.Split(':'); $at = [IntPtr]([int]$x + 65536 * [int]$y)
                # together: the real pointer is elsewhere, so Windows reports "mouse left" soon after the move
                [void][Win]::PostMessage($window, 0x200, [IntPtr]0, $at); [void][Win]::PostMessage($window, 0x201, [IntPtr]1, $at)
                [void][Win]::PostMessage($window, 0x202, [IntPtr]0, $at); Start-Sleep -Milliseconds 400 }
            'file' {
                $dialog = Wait-For 'file dialog' 10 { $d = [Win]::Dialog($process.Id); if ($d -ne [IntPtr]::Zero -and [Win]::NameBox($d) -ne [IntPtr]::Zero) { $d } }
                Start-Sleep -Milliseconds 600; $box = [Win]::NameBox($dialog); $got = [IntPtr]::Zero
                "dialog '$([Win]::Text($dialog))'"
                [void][Win]::SendMessageTimeout($box, 0xC, [IntPtr]0, $rest, 2, 3000, [ref]$got)  # WM_SETTEXT
                Start-Sleep -Milliseconds 200; [void][Win]::PostMessage($dialog, 0x111, [IntPtr]1, [IntPtr]0)  # WM_COMMAND, IDOK
                [void](Wait-For "end of the dialog for $rest" 6 { [Win]::Dialog($process.Id) -ne $dialog }); Start-Sleep -Milliseconds 500 }
            'cancel' {
                $dialog = Wait-For 'dialog' 10 { $d = [Win]::Dialog($process.Id); if ($d -ne [IntPtr]::Zero) { $d } }
                Start-Sleep -Milliseconds 500; "cancelled '$([Win]::Text($dialog))'"
                [void][Win]::PostMessage($dialog, 0x111, [IntPtr]2, [IntPtr]0); Start-Sleep -Milliseconds 500 }  # IDCANCEL
            'message' {
                $dialog = Wait-For 'message' 10 { $d = [Win]::Dialog($process.Id); if ($d -ne [IntPtr]::Zero) { $d } }
                "message: $([Win]::Texts($dialog))"; [void][Win]::PostMessage($dialog, 0x10, [IntPtr]0, [IntPtr]0); Start-Sleep -Milliseconds 300 }
            'key' { $key = [IntPtr][Convert]::ToInt32($rest, 16); [void][Win]::PostMessage($window, 0x100, $key, [IntPtr]1); Start-Sleep -Milliseconds 60
                [void][Win]::PostMessage($window, 0x101, $key, [IntPtr]1); Start-Sleep -Milliseconds 200 }
            'again' {
                $second = Start-Process $loader -ArgumentList $arguments -PassThru
                if ($second.WaitForExit(6000)) { "the second loader ended by itself ($($second.ExitCode)), the first still runs: $(-not $process.HasExited)" }
                else { Stop-Process -Id $second.Id; throw 'two loaders run at once' } }
            'game' { "game: $((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($process.Id)" | ForEach-Object { "$($_.Name) $($_.ProcessId)" }) -join ', ')" }
            'shot' {
                $r = New-Object Box; [void][Win]::GetWindowRect($window, [ref]$r)
                if ($r.R -le $r.L) { throw 'the window has no size' }
                $picture = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($picture); $d = $g.GetHdc()
                [void][Win]::PrintWindow($window, $d, 2); $g.ReleaseHdc($d); $picture.Save("$out/${tag}_$rest.png") }
            default { throw "unknown step '$step'" }
        }
    }
} catch { "FAILED $_"; "windows: $([Win]::All($process.Id))"; $failed = 1 }
if (-not $process.HasExited) {
    $open = [Win]::Dialog($process.Id); if ($open -ne [IntPtr]::Zero) { [void][Win]::PostMessage($open, 0x111, [IntPtr]2, [IntPtr]0); Start-Sleep -Milliseconds 500 }
    if ($window) { [void][Win]::PostMessage($window, 0x10, [IntPtr]0, [IntPtr]0) }; if (-not $process.WaitForExit(5000)) { Stop-Process -Id $process.Id; 'had to stop it' } }
exit $failed
