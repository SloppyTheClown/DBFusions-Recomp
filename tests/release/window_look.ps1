# Starts a program muted on the test screen, behind all windows and without the focus, takes a picture of its window after so many seconds,
# ends it, and writes the text in the picture (Windows' own text recognition, any language that is installed).
param([string]$program, [int]$seconds = 12, [string]$picture, [string]$title = 'Dragon Ball Fusions')
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path $PSScriptRoot) 'test_screen.ps1')
# Process.MainWindowHandle now and then gives winit's invisible helper window, so the window is found by its title
Add-Type @"
using System;using System.Runtime.InteropServices;
public class Shown{delegate bool Each(IntPtr h,IntPtr l);
[DllImport("user32.dll")]static extern bool EnumWindows(Each e,IntPtr l);
[DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetWindowText(IntPtr h,System.Text.StringBuilder s,int n);
public static IntPtr Titled(int process,string start){IntPtr found=IntPtr.Zero;EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);
 var s=new System.Text.StringBuilder(300);GetWindowText(h,s,300);
 if(p==process&&IsWindowVisible(h)&&s.ToString().StartsWith(start))found=h;return true;},IntPtr.Zero);return found;}}
"@
$start = New-Object Diagnostics.ProcessStartInfo $program, "--mute $testRenderer"
$start.WorkingDirectory = Split-Path $program; $start.UseShellExecute = $false
$game = [Diagnostics.Process]::Start($start)
try {
    Wait-Behind $game $seconds
    if ($game.HasExited) { "ENDED BY ITSELF with $($game.ExitCode)"; exit 1 }
    $window = [Shown]::Titled($game.Id, $title)
    if ($window -eq [IntPtr]::Zero) { 'NO WINDOW'; exit 1 }
    $said = Save-WindowPicture $window $picture
    if ($said) { $said; exit 1 }
    if (-not $game.HasExited) { 'STILL RUNNING, the window says:' }
} finally { if (-not $game.HasExited) { $game.Kill(); $game.WaitForExit() } }

Add-Type -AssemblyName System.Runtime.WindowsRuntime
[void][Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
[void][Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
[void][Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime]
$asTask = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Wait-Result($operation, $type) { $task = $asTask.MakeGenericMethod($type).Invoke($null, @($operation)); [void]$task.Wait(30000); $task.Result }
$file = Wait-Result ([Windows.Storage.StorageFile]::GetFileFromPathAsync((Resolve-Path $picture).Path)) ([Windows.Storage.StorageFile])
$stream = Wait-Result ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Wait-Result ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Wait-Result ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if (-not $engine) { 'NO TEXT RECOGNITION in this Windows'; exit 1 }
(Wait-Result ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])).Lines | ForEach-Object { $_.Text }
