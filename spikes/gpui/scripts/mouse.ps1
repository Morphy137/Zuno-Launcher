# Moves the cursor to (X, Y) physical px with relative SendInput steps (real WM_MOUSEMOVE).
param([int]$X, [int]$Y)
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Mouse {
  [StructLayout(LayoutKind.Sequential)] struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public MI mi; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int s);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out P p);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public static void MoveTo(int x, int y) {
    SetProcessDpiAwarenessContext(new IntPtr(-4)); P p; GetCursorPos(out p);
    for (int k = 0; k < 60 && (p.X != x || p.Y != y); k++) {
      var i = new INPUT { type = 0 }; i.mi.dx = Math.Max(-40, Math.Min(40, x - p.X)); i.mi.dy = Math.Max(-40, Math.Min(40, y - p.Y)); i.mi.flags = 1;
      SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); System.Threading.Thread.Sleep(4); GetCursorPos(out p);
    }
  }
}
'@
[Mouse]::MoveTo($X, $Y)
