# Synthetic input and hit-test probes used by the measurement scripts.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
namespace Spike {
public static class Input {
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);

    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern uint GetDpiForSystem();
    // Per-monitor v2 so every coordinate below is physical, like the spike's.
    public static void Init() { SetProcessDpiAwarenessContext(new IntPtr(-4)); }
    public static int ScreenWidth() { return GetSystemMetrics(0); }
    public static int ScreenHeight() { return GetSystemMetrics(1); }
    public static double Scale() { return GetDpiForSystem() / 96.0; }
    public static void Click() {
        var d = new INPUT { type = 0 }; d.u.mi.flags = 2; var u = new INPUT { type = 0 }; u.u.mi.flags = 4;
        SendInput(2, new[] { d, u }, Marshal.SizeOf(typeof(INPUT)));
    }
    static void Key(ushort vk, bool up) {
        var i = new INPUT { type = 1 }; i.u.ki.vk = vk; i.u.ki.flags = up ? 2u : 0u;
        SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT)));
    }
    public static void Hotkey() { // Ctrl+Alt+Z
        Key(0x11, false); Key(0x12, false); Key(0x5A, false); Key(0x5A, true); Key(0x12, true); Key(0x11, true);
    }
    // Moves by relative steps so WH_MOUSE_LL hooks and WM_MOUSEMOVE see real input.
    public static void MoveTo(int x, int y) {
        POINT p; GetCursorPos(out p);
        for (int k = 0; k < 40 && (p.X != x || p.Y != y); k++) {
            var i = new INPUT { type = 0 }; i.u.mi.dx = x - p.X; i.u.mi.dy = y - p.Y; i.u.mi.flags = 1;
            SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT)));
            System.Threading.Thread.Sleep(5); GetCursorPos(out p);
        }
    }
    public static void Jiggle(int x, int y, int ms) {
        var sw = System.Diagnostics.Stopwatch.StartNew(); int d = 1;
        while (sw.ElapsedMilliseconds < ms) {
            var i = new INPUT { type = 0 }; i.u.mi.dx = 3 * d; i.u.mi.flags = 1; d = -d;
            SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT)));
            System.Threading.Thread.Sleep(1);
        }
    }
    public static string Describe(IntPtr h) {
        var c = new StringBuilder(128); GetClassName(h, c, 128);
        var t = new StringBuilder(128); GetWindowText(h, t, 128);
        return c + " '" + t + "'";
    }
    public static string RootAt(int x, int y) {
        var h = WindowFromPoint(new POINT { X = x, Y = y });
        return Describe(GetAncestor(h, 2));
    }
}}
'@
