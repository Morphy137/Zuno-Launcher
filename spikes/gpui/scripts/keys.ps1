# Sends Ctrl+Alt+<Key> through SendInput (the spike's global hotkeys).
param([char]$Key = 'G')
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Keys {
  [StructLayout(LayoutKind.Sequential)] struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public KI ki; public long pad; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int s);
  static void K(ushort vk, bool up) { var i = new INPUT { type = 1 }; i.ki.vk = vk; i.ki.flags = up ? 2u : 0u; SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); }
  public static void Combo(char c) { K(0x11,false); K(0x12,false); K((ushort)c,false); K((ushort)c,true); K(0x12,true); K(0x11,true); }
}
'@
[Keys]::Combo($Key)
