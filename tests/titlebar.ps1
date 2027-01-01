# Exercise the real Windows non-client area without moving the user's mouse.
param([ValidateSet('debug','release')][string]$Profile='release', [string]$Evidence, [switch]$ProbeInput, [string]$ExecutablePath)
$ErrorActionPreference = 'Stop'
$exe = if ($ExecutablePath) { (Resolve-Path -LiteralPath $ExecutablePath).Path }
       else { & "$PSScriptRoot/client-path.ps1" -Profile $Profile }
if (-not ('LocalVncCaption' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class LocalVncCaption {
    public static void ClickCenter(IntPtr hwnd) {
        Rect rect;
        if (!GetClientRect(hwnd,out rect)) throw new Exception("No client bounds");
        var point = new IntPtr((rect.B / 2 << 16) | (rect.R / 2));
        foreach (int msg in new int[] {0x201,0x202}) {
            IntPtr result;
            if (SendMessageTimeoutW(hwnd,(uint)msg,new IntPtr(msg==0x201?1:0),point,2,1000,out result)==IntPtr.Zero)
                throw new Exception("Test input timed out");
        }
    }
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L,T,R,B; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref Point pt);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr result);
    public static int Send(IntPtr hwnd, int msg, int code, double x, double y) {
        Rect r;
        if (!GetClientRect(hwnd, out r)) throw new Exception("Window unavailable");
        double scale = GetDpiForWindow(hwnd) / 96.0;
        Point pt = new Point();
        pt.X = (x < 0 ? r.R : 0) + (int)Math.Round(x * scale);
        pt.Y = (int)Math.Round(y * scale);
        if (!ClientToScreen(hwnd, ref pt)) throw new Exception("ClientToScreen failed");
        IntPtr result;
        var coord = new IntPtr((pt.Y << 16) | (pt.X & 65535));
        if (SendMessageTimeoutW(hwnd,(uint)msg,new IntPtr(code),coord,2,1000,out result)==IntPtr.Zero)
            throw new Exception("Caption test timed out");
        return result.ToInt32();
    }
}
"@
}
$arguments=@('--self-test','--probe-ssh')
if ($ProbeInput) { $arguments += '--probe-input' }
$app = Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
$timer = [Diagnostics.Stopwatch]::StartNew()
do {
    Start-Sleep -Milliseconds 100
    $app.Refresh()
    $hwnd = $app.MainWindowHandle
} while (!$hwnd -and !$app.HasExited -and $timer.Elapsed.TotalSeconds -lt 5)
if (!$hwnd) { throw "No self-test window for PID $($app.Id)" }

function Assert-CaptionHit([string]$label,[int]$x,[int]$y,[int]$expected) {
    $hit = [LocalVncCaption]::Send($hwnd,0x84,0,$x,$y)
    if ($hit -ne $expected) { throw "$label returned $hit, expected $expected" }
    Write-Output "$label OK ($hit)"
}

# Leave time for the first layout and synthetic reconnection.
Start-Sleep -Milliseconds 2600
$app.Refresh()
$hwnd = $app.MainWindowHandle
Write-Output "Self-test window $hwnd $($app.MainWindowTitle), elapsed $($timer.ElapsedMilliseconds) ms"
if (!$hwnd) { throw "Self-test window unavailable, exit code $($app.ExitCode)" }
$previousDpi = [LocalVncCaption]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    if ($Evidence) {
        Add-Type -AssemblyName System.Drawing
        $bounds = [LocalVncCaption+Rect]::new()
        if (![LocalVncCaption]::GetClientRect($hwnd,[ref]$bounds)) { throw 'No client area' }
        $bitmap = [Drawing.Bitmap]::new($bounds.R,$bounds.B)
        try {
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            $dc = $graphics.GetHdc()
            try {
                if (![LocalVncCaption]::PrintWindow($hwnd,$dc,3)) { throw 'Cannot capture self-test' }
            } finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
            $bitmap.Save($Evidence,[Drawing.Imaging.ImageFormat]::Png)
            $pixel = $bitmap.GetPixel([int]($bounds.R/2),[int]($bounds.B/2))
            Write-Output "Rendered RFB pixel $pixel"
            if ($pixel.R -ne 51 -or $pixel.G -ne 102 -or $pixel.B -ne 153) { throw 'Wrong RFB color' }
        } finally { $bitmap.Dispose() }
    }
    if ($app.Modules.ModuleName -match 'WebView2') { throw 'Unexpected browser runtime' }
    if ($ProbeInput) {
        # Only the second click should reach the loopback RFB peer.
        [LocalVncCaption]::ClickCenter($hwnd)
        Start-Sleep -Milliseconds 550
        [LocalVncCaption]::ClickCenter($hwnd)
        Start-Sleep -Milliseconds 150
    }
    Assert-CaptionHit 'Top resize' 260 1 12
    Assert-CaptionHit 'Drag' 260 28 2
    $bounds = [LocalVncCaption+Rect]::new()
    if (![LocalVncCaption]::GetClientRect($hwnd,[ref]$bounds)) { throw 'No client area' }
    $center = [int]($bounds.R * 48 / [LocalVncCaption]::GetDpiForWindow($hwnd))
    Assert-CaptionHit 'PVE' ($center - 54) 28 1
    Assert-CaptionHit 'VNC' ($center + 54) 28 1
    Assert-CaptionHit 'Settings' -216 28 1
    Assert-CaptionHit 'SSH' -170 28 1
    Assert-CaptionHit 'Minimize' -115 28 8
    Assert-CaptionHit 'Maximize' -69 28 9
    Assert-CaptionHit 'Close' -23 28 20
    foreach ($expected in @($true,$false)) {
        [void][LocalVncCaption]::Send($hwnd,0xA3,2,260,28)
        Start-Sleep -Milliseconds 400
        if ([LocalVncCaption]::IsZoomed($hwnd) -ne $expected) { throw "Expected maximized=$expected" }
        Assert-CaptionHit "Drag after maximize=$expected" 260 28 2
    }
} finally {
    [void][LocalVncCaption]::SetThreadDpiAwarenessContext($previousDpi)
}
if (!$app.WaitForExit(25000) -or $app.ExitCode -ne 0) { throw "Self-test failed ($($app.ExitCode))" }
Write-Output 'Caption, RFB reconnect and SSH probe passed.'
