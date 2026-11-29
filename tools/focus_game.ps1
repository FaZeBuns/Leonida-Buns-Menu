param([string]$Name = "victory")
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class FocusGame {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
$p = Get-Process $Name -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { Write-Output "no window"; exit 1 }
[FocusGame]::ShowWindow($p.MainWindowHandle, 3) | Out-Null
[FocusGame]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Write-Output ("focused 0x{0:x} {1}" -f $p.MainWindowHandle.ToInt64(), $p.MainWindowTitle)
