# Prints which process owns the top-level window under a screen point (physical px).
param([int]$X, [int]$Y)
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Hit {
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public static uint Pid(int x, int y) { SetProcessDpiAwarenessContext(new IntPtr(-4)); var h = GetAncestor(WindowFromPoint(new P { X = x, Y = y }), 2); uint pid; GetWindowThreadProcessId(h, out pid); return pid; }
}
'@
(Get-Process -Id ([Hit]::Pid($X, $Y))).ProcessName
