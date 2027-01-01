# Drive just the synthetic NSH window and check the packets at its loopback peer.
param([ValidateSet('debug','release')][string]$Profile='release',
    [ValidateSet('direct2d','tiles','fallback','switch')][string]$Renderer='direct2d', [switch]$AlignCursor)
$ErrorActionPreference = 'Stop'
$exe = & "$PSScriptRoot/client-path.ps1" -Profile $Profile
if (-not ('VncDragProbe' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class VncDragProbe {
    [StructLayout(LayoutKind.Sequential)] struct Rect {public int L,T,R,B;}
    [StructLayout(LayoutKind.Sequential)] struct Gui {
        public int size, flags;
        public IntPtr active, focus, capture, menu, moveSize, caret;
        public Rect caretRect;
    }
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr hwnd, IntPtr pid);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(int tid, ref Gui info);
    static bool holding;
    public static void ExpectMinimize() { holding=false; }
    public static void Reset() { holding=false; LostCapture=false; }
    public static bool LostCapture { get; private set; }
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect r);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [StructLayout(LayoutKind.Sequential)] struct Point {public int X,Y;}
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point p);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
    // Only opt in on a disposable input desktop. Win32 can inject a real
    // pointer move between the synthetic down and up (including on restore).
    public static void Align(IntPtr hwnd, double x) {
        Rect r;
        if (!GetClientRect(hwnd,out r)) throw new Exception("No client bounds");
        var p = new Point {X=(int)(r.R * x), Y=r.B/2};
        if (!ClientToScreen(hwnd,ref p) || !SetCursorPos(p.X,p.Y))
            throw new Exception("Unable to align the isolated pointer");
    }
    public static void Send(IntPtr hwnd, uint msg, int buttons, double x) {
        // An unrelated click on the same desktop can revoke Win32 capture
        // even if this test's HWND still has keyboard focus.
        if (msg==0x201) holding=true;
        else if (holding) {
            var info = new Gui { size=Marshal.SizeOf<Gui>() };
            if (GetGUIThreadInfo(GetWindowThreadProcessId(hwnd,IntPtr.Zero),ref info) && info.capture!=hwnd)
                LostCapture=true;
            if (msg==0x202 || msg==0x1f) holding=false;
        }
        Rect r;
        if (!GetClientRect(hwnd,out r)) throw new Exception("No client bounds");
        IntPtr result;
        var p = new Point {X=(int)(r.R * x), Y=r.B/2};
        if (msg==0x20a && !ClientToScreen(hwnd,ref p)) throw new Exception("No wheel position");
        var pt = new IntPtr((p.Y << 16) | (p.X & 65535));
        if (msg==0x100 || msg==0x101) {
            int scan = buttons==0x7b ? 0x58 : 0x1d; // F12 or left Ctrl
            pt = new IntPtr((scan << 16) | 1 | (msg==0x101 ? unchecked((int)0xc0000000) : 0));
        }
        if (SendMessageTimeoutW(hwnd,msg,new IntPtr(buttons),pt,2,1000,out result)==IntPtr.Zero)
            throw new Exception("Pointer test timed out");
    }
}
"@
}
[VncDragProbe]::Reset()
$start = [Diagnostics.ProcessStartInfo]::new($exe, '--self-test --probe-drag')
if ($Renderer -eq 'tiles') { $start.Arguments += ' --renderer=tiles' }
if ($Renderer -eq 'fallback') { $start.Arguments += ' --probe-d2d-failure' }
if ($Renderer -eq 'switch') { $start.Arguments += ' --probe-drag-switch' }
$start.WindowStyle = 'Hidden'
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$app = [Diagnostics.Process]::Start($start)
$log = $app.StandardOutput.ReadToEndAsync()
Start-Sleep -Milliseconds 1600
$app.Refresh()
$hwnd = $app.MainWindowHandle
if (!$hwnd) { throw "No self-test window, exit code $($app.ExitCode)" }
function Send-DragEvent([int]$msg,[int]$buttons,[double]$x,[int]$wait=90) {
    if ($app.HasExited) { throw 'Self-test exited before the next event' }
    [VncDragProbe]::Send($hwnd,$msg,$buttons,$x)
    Start-Sleep -Milliseconds $wait
}
$previous = [VncDragProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    # First click only takes control.
    if ($AlignCursor) { [VncDragProbe]::Align($hwnd,0.55) }
    Send-DragEvent 0x201 1 0.55
    Send-DragEvent 0x202 0 0.55 300
    Send-DragEvent 0x201 1 0.42 720
    # Hold and release Control during the drag (the peer checks both KeyEvents).
    Send-DragEvent 0x100 0x11 0
    Send-DragEvent 0x100 0x7b 0
    Send-DragEvent 0x101 0x7b 0
    Send-DragEvent 0x200 1 0.47
    Send-DragEvent 0x101 0x11 0
    # A motion sample with no button bits is not a release.
    Send-DragEvent 0x200 0 0.55
    # Vertical wheel, right click and middle click with the left button held.
    Send-DragEvent 0x20a 0x780001 0.55
    Send-DragEvent 0x204 3 0.55
    Send-DragEvent 0x205 1 0.55
    Send-DragEvent 0x207 17 0.55
    Send-DragEvent 0x208 1 0.55
    Send-DragEvent 0x200 1 -0.05
    Send-DragEvent 0x200 1 0.52
    Send-DragEvent 0x202 0 0.52
    Send-DragEvent 0x200 0 0.48
    # Release beyond the client, then cancel a new press by losing capture.
    Send-DragEvent 0x201 1 0.49
    Send-DragEvent 0x200 1 0.56
    Send-DragEvent 0x202 0 1.05
    Send-DragEvent 0x201 1 0.43
    Send-DragEvent 0x200 1 0.48
    Send-DragEvent 0x1f 0 0.48   # WM_CANCELMODE releases capture.
    Send-DragEvent 0x200 0 0.54
    Send-DragEvent 0x202 0 0.54
    # Long, stationary press after cancellation, then a burst of movement.
    Send-DragEvent 0x201 1 0.46 650
    Send-DragEvent 0x202 0 0.46
    Send-DragEvent 0x201 1 0.41
    for ($i=1; $i -le 60; $i++) {
        [VncDragProbe]::Send($hwnd,0x200,1,0.41+$i*0.003)
    }
    Send-DragEvent 0x200 1 0.60
    Send-DragEvent 0x202 0 0.60
    # Minimize while dragging. Restoring cannot re-arm the remote by itself.
    Send-DragEvent 0x201 1 0.44
    Send-DragEvent 0x200 1 0.50
    [VncDragProbe]::ExpectMinimize()
    [void][VncDragProbe]::ShowWindowAsync($hwnd,6)
    Start-Sleep -Milliseconds 400
    if (![VncDragProbe]::IsIconic($hwnd)) { throw 'Self-test window did not minimize' }
    [void][VncDragProbe]::ShowWindowAsync($hwnd,9)
    Start-Sleep -Milliseconds 400
    if ([VncDragProbe]::IsIconic($hwnd)) { throw 'Self-test window did not restore' }
    Send-DragEvent 0x202 0 0.57
    if ($AlignCursor) { [VncDragProbe]::Align($hwnd,0.55) }
    Send-DragEvent 0x201 1 0.55
    Send-DragEvent 0x202 0 0.55 200
    Send-DragEvent 0x201 1 0.49
    Send-DragEvent 0x202 0 0.49
} catch {
    if ($app.WaitForExit(500)) {
        Write-Output $log.Result.Trim()
        throw "Self-test failed ($($app.ExitCode))"
    }
    throw
} finally {
    [void][VncDragProbe]::SetThreadDpiAwarenessContext($previous)
}
if (!$app.WaitForExit(12000)) { throw 'Self-test did not exit' }
$trace = @($log.Result -split '\r?\n' | Where-Object { $_ -match '^pointer ' })
Write-Output $trace
if ($app.ExitCode -ne 0) { throw "Self-test failed ($($app.ExitCode))" }
if ([VncDragProbe]::LostCapture) { throw 'Win32 capture lost before a scripted release or cancellation. Repeat on an isolated desktop.' }
if ($Renderer -eq 'switch' -and $log.Result -notmatch '(?m)^fallback-during-drag\r?$') {
    throw 'No renderer switch while the peer held the primary button'
}
if (!$trace.Count) { throw 'Missing RFB pointer trace' }
if ($log.Result -notmatch '(?m)^ctrl-drag\r?$') { throw 'Missing Ctrl press and release while dragging' }
if ($log.Result -notmatch '(?m)^drag-shortcut\r?$') { throw 'Missing Ctrl+F12 while dragging' }
# Group the wire events by actual left-button intervals. A single zero in
# the middle of a drag is a release, even if another down follows at once.
$holds = [Collections.Generic.List[object]]::new()
$hold = $null
foreach ($line in $trace) {
    $fields = $line.Split(' ')
    $event = [pscustomobject]@{ Ms=[int]$fields[1]; Mask=[int]$fields[2]; X=[int]$fields[3]; Y=[int]$fields[4] }
    if ($event.X -gt 1023 -or $event.Y -gt 1023) { throw "Out of bounds $line" }
    if ($event.Mask -band 1) {
        if ($null -eq $hold) { $hold = [Collections.Generic.List[object]]::new() }
        $hold.Add($event)
    } elseif ($null -ne $hold) {
        if ($event.Mask -ne 0) { throw "Dropped primary button $line" }
        $hold.Add($event)
        $holds.Add($hold.ToArray())
        $hold = $null
    } elseif ($event.Mask -ne 0) { throw "Unexpected button $line" }
}
if ($null -ne $hold -or $holds.Count -ne 7) { throw "Expected seven complete holds, got $($holds.Count)" }
$first = $holds[0]
if ($first[-1].Ms-$first[0].Ms -lt 1000 -or $first.X -notcontains 0 -or $first[-1].X -le $first[0].X) {
    throw 'Long drag failed to cross the left edge and return'
}
foreach ($mask in 9,5,3) {
    if ($first.Mask -notcontains $mask) { throw "Wheel or secondary button lost the held mask $mask" }
}
if ($holds[1][-1].X -ne 1023) { throw 'Release outside the window missed the right edge' }
foreach ($i in 2,5) {
    $h = $holds[$i]
    if ($h.Count -lt 3 -or $h[-1].X -ne $h[-2].X) { throw "Missing release at capture loss or minimize (hold $i)" }
}
if ($holds[3][-1].Ms-$holds[3][0].Ms -lt 550) { throw 'Stationary hold ended early' }
if ($holds[4][-1].X-$holds[4][0].X -lt 180) { throw 'Fast drag stopped early' }
if ($holds[6][0].X -ne $holds[1][0].X) { throw 'First click after restore reached the peer' }
Write-Output "Renderer=$Renderer packets=$($trace.Count) holds=$($holds.Count) ctrlDrag=OK ctrlF12=OK longDragMs=$($first[-1].Ms-$first[0].Ms) passed"
