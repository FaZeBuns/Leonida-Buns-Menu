param([string]$Name = "victory")
Add-Type @"
using System;
using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)]
public struct GUITHREADINFO {
    public int cbSize;
    public uint flags;
    public IntPtr hwndActive;
    public IntPtr hwndFocus;
    public IntPtr hwndCapture;
    public IntPtr hwndMenuOwner;
    public IntPtr hwndMoveSize;
    public IntPtr hwndCaret;
    public int left, top, right, bottom;
}
public class FocusInput {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint tid, ref GUITHREADINFO info);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint attach, uint to, bool on);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr SetActiveWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
"@
$p = Get-Process $Name -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { Write-Output "no window"; exit 1 }
$hwnd = $p.MainWindowHandle
$pidOwner = 0
$tid = [FocusInput]::GetWindowThreadProcessId($hwnd, [ref]$pidOwner)
$info = New-Object GUITHREADINFO
$info.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($info)
[FocusInput]::GetGUIThreadInfo($tid, [ref]$info) | Out-Null
Write-Output ("before: thread {0} active=0x{1:x} focus=0x{2:x} flags={3}" -f $tid, $info.hwndActive.ToInt64(), $info.hwndFocus.ToInt64(), $info.flags)
$self = [FocusInput]::GetCurrentThreadId()
[FocusInput]::AttachThreadInput($self, $tid, $true) | Out-Null
[FocusInput]::BringWindowToTop($hwnd) | Out-Null
[FocusInput]::SetActiveWindow($hwnd) | Out-Null
[FocusInput]::SetFocus($hwnd) | Out-Null
[FocusInput]::SetForegroundWindow($hwnd) | Out-Null
[FocusInput]::AttachThreadInput($self, $tid, $false) | Out-Null
Start-Sleep -Milliseconds 300
$after = New-Object GUITHREADINFO
$after.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($after)
[FocusInput]::GetGUIThreadInfo($tid, [ref]$after) | Out-Null
Write-Output ("after:  active=0x{0:x} focus=0x{1:x} flags={2} foreground=0x{3:x}" -f $after.hwndActive.ToInt64(), $after.hwndFocus.ToInt64(), $after.flags, [FocusInput]::GetForegroundWindow().ToInt64())
