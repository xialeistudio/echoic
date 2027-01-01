# Compile GPUI's shaders with the compiler that comes with Windows. Needed again only when the
# version of gpui_renderer_d3d11 changes.
# Usage: powershell -ExecutionPolicy Bypass -File shaders.ps1 <shaders.hlsl> <output folder>
param([string]$Source = "$PSScriptRoot\shaders.hlsl", [string]$Out = "$PSScriptRoot\shaders")
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Hlsl {
    [DllImport("d3dcompiler_47.dll")]
    public static extern int D3DCompileFromFile(
        [MarshalAs(UnmanagedType.LPWStr)] string file, IntPtr defines, IntPtr include,
        [MarshalAs(UnmanagedType.LPStr)] string entry, [MarshalAs(UnmanagedType.LPStr)] string target,
        uint flags, uint effectFlags, out IntPtr code, out IntPtr errors);
    [DllImport("d3dcompiler_47.dll")]
    public static extern int D3DWriteBlobToFile(
        IntPtr blob, [MarshalAs(UnmanagedType.LPWStr)] string file, int overwrite);
}
'@
New-Item -ItemType Directory -Force $Out | Out-Null
$modules = 'quad', 'opaque_quad', 'shadow', 'path_tile', 'underline',
    'monochrome_sprite', 'subpixel_sprite', 'polychrome_sprite'
foreach ($module in $modules) {
    foreach ($stage in @(@('vertex', 'vs'), @('fragment', 'ps'))) {
        $entry = "${module}_$($stage[0])"
        $file = Join-Path $Out "${module}_$($stage[1]).cso"
        $code = [IntPtr]::Zero
        $errors = [IntPtr]::Zero
        # 0x8000 is what fxc calls /O3.
        $result = [Hlsl]::D3DCompileFromFile($Source, [IntPtr]::Zero, [IntPtr]::Zero, $entry,
            "$($stage[1])_4_1", 0x8000, 0, [ref]$code, [ref]$errors)
        if ($result -lt 0) { throw ('{0} failed: 0x{1:X8}' -f $entry, $result) }
        $result = [Hlsl]::D3DWriteBlobToFile($code, $file, 1)
        if ($result -lt 0) { throw ('{0} not written: 0x{1:X8}' -f $file, $result) }
    }
}
"{0} shaders in {1}" -f (Get-ChildItem $Out -Filter *.cso).Count, $Out
