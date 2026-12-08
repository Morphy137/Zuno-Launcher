# Lists the spike's top-level windows: styles, owner, visibility and whether the widget at
# its centre is actually on top there (WindowFromPoint), plus an optional Win+D press.
param([string]$Name = 'spike-gpui', [switch]$WinD)
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Collections.Generic; using System.Text;
public static class Wins {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern long GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Ri, B; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [StructLayout(LayoutKind.Sequential)] struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public KI ki; public long pad; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int s);
  static void K(ushort vk, bool up) { var i = new INPUT { type = 1 }; i.ki.vk = vk; i.ki.flags = up ? 2u : 0u; SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); }
  public static void WinD() { K(0x5B,false); K(0x44,false); K(0x44,true); K(0x5B,true); }
  public static List<IntPtr> Of(uint pid) {
    SetProcessDpiAwarenessContext(new IntPtr(-4));
    var l = new List<IntPtr>();
    EnumWindows((h, _) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) l.Add(h); return true; }, IntPtr.Zero);
    return l;
  }
}
'@
if ($WinD) { [Wins]::WinD(); Start-Sleep -Milliseconds 1500 }
$p = Get-Process $Name | Select-Object -First 1
$rows = foreach ($h in [Wins]::Of($p.Id)) {
    $ex = [Wins]::GetWindowLongPtrW($h, -20); $r = New-Object Wins+R; [void][Wins]::GetWindowRect($h, [ref]$r)
    $c = New-Object Wins+P; $c.X = [int](($r.L + $r.Ri) / 2); $c.Y = [int](($r.T + $r.B) / 2)
    $hit = [Wins]::GetAncestor([Wins]::WindowFromPoint($c), 2)
    [pscustomobject]@{
        Hwnd = '{0:X}' -f [int64]$h; Rect = "$($r.L),$($r.T) $($r.Ri - $r.L)x$($r.B - $r.T)"
        Visible = [Wins]::IsWindowVisible($h); Iconic = [Wins]::IsIconic($h)
        Tool = [bool]($ex -band 0x80); AppWin = [bool]($ex -band 0x40000); NoActivate = [bool]($ex -band 0x8000000)
        Topmost = [bool]($ex -band 0x8); Layered = [bool]($ex -band 0x80000)
        Owner = '{0:X}' -f [int64][Wins]::GetWindow($h, 4); OnTopAtCentre = ($hit -eq $h)
    }
}
$rows | Format-Table -AutoSize
