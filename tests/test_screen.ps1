# Dot-source it: puts the windows of a test on the last monitor without the focus, behind all others (Wait-Behind; user 2026-12-25), and Save-WindowPicture takes their pictures.
# With one monitor on, that is the user's own: the windows go beside it then and draw their pictures themselves
# (FUSIONS_TEST_CAPTURE in zakuro_patches/0029, OpenGL only: start the program with $testRenderer), as Windows captures only
# what is on a monitor. Those pictures are the inside of the window, so their pixels are the ones "click" takes.
# FUSIONS_TEST_WINDOW=x,y set outside wins.
Add-Type -AssemblyName System.Drawing; Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;using System.Runtime.InteropServices;
public struct Edges{public int L,T,R,B;}
public class Behind{delegate bool Each(IntPtr h,IntPtr l);
[DllImport("user32.dll")]static extern bool EnumWindows(Each e,IntPtr l);
[DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
[DllImport("user32.dll")]static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int t,uint f);
static System.Collections.Generic.HashSet<IntPtr> done=new System.Collections.Generic.HashSet<IntPtr>();
// each window once: to the bottom, neither moved, sized nor activated
public static void Put(int process){EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 if(p==process&&IsWindowVisible(h)&&done.Add(h))SetWindowPos(h,(IntPtr)1,0,0,0,0,0x13);return true;},IntPtr.Zero);}}
public class Picture{[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out Edges r);
[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out Edges r);}
"@
$testRenderer = ''
if (-not $env:FUSIONS_TEST_WINDOW) {
    $screen = [Windows.Forms.Screen]::AllScreens[-1]
    if ($screen.Primary) {
        $env:FUSIONS_TEST_WINDOW = '-1900,20'; $testRenderer = '--renderer gl'
        $env:FUSIONS_TEST_CAPTURE = (New-Item -ItemType Directory -Force (Join-Path ([IO.Path]::GetTempPath()) "fusions_capture_$PID")).FullName
    } else { $env:FUSIONS_TEST_WINDOW = "$($screen.WorkingArea.X + 20),$($screen.WorkingArea.Y + 20)" } }

# waits so many seconds for a program just started and puts its windows behind the others as they appear
function Wait-Behind($process, $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { [Behind]::Put($process.Id); Start-Sleep -Milliseconds 40 } }

function Save-WindowPicture($window, $path) {
    $edges = New-Object Edges
    if ($env:FUSIONS_TEST_CAPTURE) {
        [void][Picture]::GetClientRect($window, [ref]$edges)
        $asked = Join-Path $env:FUSIONS_TEST_CAPTURE "$($edges.R)x$($edges.B)"
        [void](New-Item -ItemType File -Force "$asked.want"); $end = (Get-Date).AddSeconds(5)
        while ((Test-Path "$asked.want") -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 30 }
        if (Test-Path "$asked.want") { Remove-Item "$asked.want"; "FAILED no picture of the $($edges.R)x$($edges.B) window"; return }
        $picture = New-Object Drawing.Bitmap "$asked.bmp"; $picture.Save($path); $picture.Dispose(); Remove-Item "$asked.bmp"; return }
    [void][Picture]::GetWindowRect($window, [ref]$edges)
    if ($edges.R -le $edges.L) { "FAILED the window has no size"; return }
    $picture = New-Object Drawing.Bitmap ($edges.R - $edges.L), ($edges.B - $edges.T); $g = [Drawing.Graphics]::FromImage($picture); $d = $g.GetHdc()
    [void][Picture]::PrintWindow($window, $d, 2); $g.ReleaseHdc($d); $picture.Save($path)
}
