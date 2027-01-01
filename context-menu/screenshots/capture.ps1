# Open the app, run this script, then click each page when asked.
Add-Type -AssemblyName System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public struct R{public int L,T,Rt,B;}public class W{[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();}'
[W]::SetProcessDPIAware() | Out-Null
foreach ($name in "1-all","2-extensions","3-new-menu","4-settings") {
  Write-Host "$name : click the app window (5s)"; Start-Sleep 5
  $r = New-Object R; [W]::GetWindowRect([W]::GetForegroundWindow(), [ref]$r) | Out-Null
  $b = New-Object Drawing.Bitmap ($r.Rt-$r.L), ($r.B-$r.T)
  [Drawing.Graphics]::FromImage($b).CopyFromScreen($r.L, $r.T, 0, 0, $b.Size)
  $b.Save("$PSScriptRoot\$name.png")
}
