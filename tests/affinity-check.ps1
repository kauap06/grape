# Enumerates Grape's top-level windows and reports the screen-capture affinity.
param([string]$Exe = 'C:\Users\kaua\Documents\grape-rust\target\release\grape.exe')
$Source = @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public class WinProbe {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool SetWindowDisplayAffinity(IntPtr h, uint a);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
  public static List<IntPtr> Handles(uint pid) {
    List<IntPtr> rows = new List<IntPtr>();
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) rows.Add(h);
      return true;
    }, IntPtr.Zero);
    return rows;
  }
  public static string Describe(IntPtr h) {
    StringBuilder c = new StringBuilder(256); GetClassName(h, c, 256);
    StringBuilder t = new StringBuilder(256); GetWindowTextW(h, t, 256);
    uint a; bool read = GetWindowDisplayAffinity(h, out a);
    return String.Format("{0} class={1} title='{2}' visible={3} affinity=0x{4:X} read={5}", h, c, t, IsWindowVisible(h), a, read);
  }
  public static string Try(IntPtr h, uint a) {
    bool ok = SetWindowDisplayAffinity(h, a);
    int err = Marshal.GetLastWin32Error();
    return String.Format("set 0x{0:X} on {1} -> {2} err={3}", a, h, ok, err);
  }
}
'@
Add-Type -TypeDefinition $Source

$proc = Get-Process grape -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) {
  $proc = Start-Process -FilePath $Exe -ArgumentList @('--data-dir', "$env:TEMP\grape-verify") -PassThru
  Start-Sleep -Seconds 6
}
"pid=$($proc.Id)"
$handles = [WinProbe]::Handles($proc.Id)
foreach ($h in $handles) { [WinProbe]::Describe($h) }
'--- tentando aplicar WDA_EXCLUDEFROMCAPTURE ---'
foreach ($h in $handles) {
  [WinProbe]::Try($h, 0x11) + ' / ' + [WinProbe]::Describe($h)
}
