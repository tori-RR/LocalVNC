# Sample only the isolated client's pixels, even when another window covers it.
param([ValidateSet('debug','release')][string]$Profile='release',
    [ValidateSet('direct2d','tiles','fallback')][string]$Renderer='direct2d', [switch]$Subrect)
$ErrorActionPreference='Stop'
$exe = & "$PSScriptRoot/client-path.ps1" -Profile $Profile
Add-Type -AssemblyName System.Drawing
if (!('TileProbe' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class TileProbe {
    [StructLayout(LayoutKind.Sequential)] public struct Rect {public int L,T,R,B;}
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
"@
}
$arguments = @('--self-test','--probe-tiles','--probe-sequence')
if ($Subrect) { $arguments += '--probe-damage' }
if ($Renderer -eq 'tiles') { $arguments += '--renderer=tiles' }
if ($Renderer -eq 'fallback') { $arguments += '--probe-d2d-failure' }
$start=[Diagnostics.ProcessStartInfo]::new($exe, ($arguments -join ' '))
$start.WindowStyle='Hidden'
$start.UseShellExecute=$false
$start.RedirectStandardOutput=$true
$app=[Diagnostics.Process]::Start($start)
$log=$app.StandardOutput.ReadToEndAsync()
Start-Sleep -Milliseconds 1800
$app.Refresh()
$hwnd=$app.MainWindowHandle
if (!$hwnd) {throw "Self-test not visible, code $($app.ExitCode)"}
$previous=[TileProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
$rect=[TileProbe+Rect]::new()
if (![TileProbe]::GetClientRect($hwnd,[ref]$rect)) {throw 'No self-test bounds'}
$bitmap=[Drawing.Bitmap]::new($rect.R,$rect.B)
$graphics=[Drawing.Graphics]::FromImage($bitmap)
$left=[int]($rect.R*0.4)
$right=[int]($rect.R*0.55)
$top=[int]($rect.B*0.4)
$bottom=[int]($rect.B*0.7)
$between=[int]($rect.B*0.55)
$blue=[Drawing.Color]::FromArgb(51,102,153).ToArgb()
$palette=[Collections.Generic.HashSet[int]]::new()
foreach ($red in 64..191) {
    [void]$palette.Add([Drawing.Color]::FromArgb($red,255-$red,153).ToArgb())
}
$bad=0
$split=0
$changes=0
$frames=0
$last=0
$clock=[Diagnostics.Stopwatch]::StartNew()
try {
    while ($clock.ElapsedMilliseconds -lt 4200) {
        $dc=$graphics.GetHdc()
        try {
            if (![TileProbe]::PrintWindow($hwnd,$dc,3)) { throw 'Capture failed' }
        } finally { $graphics.ReleaseHdc($dc) }
        $a=$bitmap.GetPixel($left,$top).ToArgb()
        $b=$bitmap.GetPixel($left,$bottom).ToArgb()
        if ($bitmap.GetPixel($right,$top).ToArgb() -ne $blue -or $bitmap.GetPixel($right,$bottom).ToArgb() -ne $blue) {
            throw 'Static reference outside the desktop or changed unexpectedly'
        }
        if ($Subrect -and $bitmap.GetPixel($left,$between).ToArgb() -ne $blue) {
            throw 'Unmodified band changed after a strided upload'
        }
        if (!$palette.Contains($a) -or !$palette.Contains($b)) { $bad++ }
        if ($a -ne $b) { $split++ }
        if ($palette.Contains($a) -and $last -ne $a) { $changes++; $last=$a }
        $frames++
        Start-Sleep -Milliseconds 4
    }
} finally {
    $graphics.Dispose()
    $bitmap.Dispose()
    [void][TileProbe]::SetThreadDpiAwarenessContext($previous)
}
Write-Output "Renderer=$Renderer Subrect=$Subrect Samples=$frames unexpected=$bad split=$split colorChanges=$changes"
if (!$app.WaitForExit(22000) -or $app.ExitCode -ne 0) {throw "Self-test exited $($app.ExitCode)"}
$stats=$log.Result.Trim()
Write-Output $stats
if ($Renderer -eq 'direct2d' -and ($stats -notmatch 'published=(\d+) uniqueD2dDraws=(\d+)' -or [int]$Matches[2] -lt 10)) {
    throw 'Too few distinct Direct2D snapshots drawn'
}
if ($frames -lt 40 -or $changes -lt 10 -or $bad -or $split) {throw 'Unstable or frozen tile refresh'}
