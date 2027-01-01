# Reads the text in pictures with Windows' own text recognition. Takes a picture's path on each line of its input and answers with one line of JSON:
# a list of lines, each a list of words with their place [text, x, y, width, height]. window.py keeps it running, starting it takes a second.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[void][Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
[void][Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime]
$asTask = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Wait-Result($operation, $type) { $task = $asTask.MakeGenericMethod($type).Invoke($null, @($operation)); [void]$task.Wait(30000); $task.Result }
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if (-not $engine) { 'ERROR this Windows has no text recognition'; exit 1 }
# not [Console]::In: it takes the paths for those of an old code page
$paths = New-Object IO.StreamReader ([Console]::OpenStandardInput()), (New-Object Text.UTF8Encoding $false)
'ready'
while ($path = $paths.ReadLine()) {
    # out of memory: a file opened by Windows' own way stays locked for a while
    $stream = [IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream((New-Object IO.MemoryStream (,[IO.File]::ReadAllBytes($path))))
    $decoder = Wait-Result ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap = Wait-Result ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $lines = (Wait-Result ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])).Lines
    $stream.Dispose()
    # by hand: ConvertTo-Json of PowerShell 5 takes lists of one entry apart
    $out = foreach ($line in $lines) {
        $words = foreach ($word in $line.Words) {
            $b = $word.BoundingRect
            '[{0},{1},{2},{3},{4}]' -f (ConvertTo-Json ([string]$word.Text)), [int]$b.X, [int]$b.Y, [int]$b.Width, [int]$b.Height
        }
        '[' + ($words -join ',') + ']'
    }
    '[' + ($out -join ',') + ']'
}
