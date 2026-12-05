# Types into the dock's search fields as a person would, with SendInput:
# Alt+Space opens Spotlight, then "note"; a hot corner opens Launchpad,
# then "note". The dock writes each query it receives to its log when
# MUELLE_TRACE_SHEETS is set, and the test reads it there. Fails when a
# field did not get the text, the regression where sheets never received
# the characters typed.
param(
    [Parameter(Mandatory)] [string] $Exe
)

$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class Keys {
    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)]
    struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public UNION u; }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, INPUT[] inputs, int size);

    static void Send(INPUT input) {
        if (SendInput(1, new[] { input }, Marshal.SizeOf(typeof(INPUT))) != 1)
            throw new Exception("SendInput failed: " + Marshal.GetLastWin32Error());
        System.Threading.Thread.Sleep(30);
    }

    public static void Key(ushort vk, bool up) {
        var input = new INPUT { type = 1 };
        input.u.ki.vk = vk;
        input.u.ki.flags = up ? 2u : 0u;
        Send(input);
    }

    public static void Tap(ushort vk) { Key(vk, false); Key(vk, true); }

    public static void Type(string text) {
        foreach (var c in text.ToUpperInvariant()) Tap((ushort)c);
    }

    // Absolute pointer position, 0..65535 across the primary display.
    public static void MoveTo(int x, int y) {
        var input = new INPUT { type = 0 };
        input.u.mi.dx = x;
        input.u.mi.dy = y;
        input.u.mi.flags = 0x0001 | 0x8000;
        Send(input);
    }
}
'@

$config = '{"menuBar":false,"spotlight":true,"spotlightHotkey":"Alt+Space","hotCorners":{"enabled":true,"topLeft":"launchpad","topRight":"none","bottomLeft":"none","bottomRight":"none","delayMs":100}}'
$configDir = Join-Path $env:APPDATA 'Muelle'
New-Item -ItemType Directory -Force $configDir | Out-Null
Set-Content -Encoding utf8NoBOM (Join-Path $configDir 'config.json') $config
$log = Join-Path $env:LOCALAPPDATA 'Muelle\muelle.log'
Remove-Item -Force -ErrorAction SilentlyContinue $log

$env:MUELLE_TRACE_SHEETS = '1'
$process = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 20
if ($process.HasExited) { throw "the dock exited while starting (code $($process.ExitCode))" }

function Find-Query([string] $text) {
    Start-Sleep -Seconds 2
    if (-not (Test-Path $log)) { return $false }
    return [bool](Select-String -Path $log -SimpleMatch "consulta: `"$text`"" -Quiet)
}

$failures = @()

# Spotlight: Alt+Space, then type.
[Keys]::Key(0x12, $false)
[Keys]::Tap(0x20)
[Keys]::Key(0x12, $true)
Start-Sleep -Milliseconds 1500
[Keys]::Type('note')
if (Find-Query 'note') { Write-Host 'Spotlight got "note"' } else { $failures += 'Spotlight' }
[Keys]::Tap(0x1B)
[Keys]::Tap(0x1B)
Start-Sleep -Seconds 1

# Launchpad: rest the pointer in the top-left corner, then type.
Remove-Item -Force -ErrorAction SilentlyContinue $log
[Keys]::MoveTo(32768, 32768)
Start-Sleep -Milliseconds 500
[Keys]::MoveTo(0, 0)
Start-Sleep -Milliseconds 2000
[Keys]::Type('note')
if (Find-Query 'note') { Write-Host 'Launchpad got "note"' } else { $failures += 'Launchpad' }
[Keys]::Tap(0x1B)
[Keys]::Tap(0x1B)
Start-Sleep -Seconds 1

$process.Refresh()
$alive = -not $process.HasExited
if ($alive) { Stop-Process -Id $process.Id -Force }
Start-Sleep -Seconds 1
Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $configDir 'config.json')

if (Test-Path $log) {
    Write-Host '--- dock log ---'
    Get-Content $log | Select-Object -Last 40 | Write-Host
}
if (-not $alive) { $failures += 'the dock exited during the test' }
if ($failures) { throw "typing did not reach: $($failures -join ', ')" }
