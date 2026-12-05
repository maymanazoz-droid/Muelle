# Drives the dock's surfaces as a person would, with SendInput, on the
# Windows runner:
# - typing: Alt+Space opens Spotlight, then "note"; `--open launchpad`
#   opens Launchpad, then "note". The dock writes each query it receives
#   to its log when MUELLE_TRACE_SHEETS is set; both must arrive.
# - paging: the arrow keys turn Launchpad's pages; a page already drawn
#   must start moving within 20 ms.
# - Launchpad's menu: a right-click on an app opens its menu without
#   closing Launchpad; Esc closes the menu, then Launchpad.
# - the hidden icons popover: 50 openings give back what they took.
# - Launchpad to the Dock: an app dragged out of Launchpad and dropped on
#   the dock is pinned.
# - shell dialogs: a question owned by the desktop, as Windows' Empty
#   Recycle Bin question is, and the Empty Trash sheet must not hide the
#   dock.
# - leaks: Launchpad and Spotlight are opened and closed 30 times each;
#   afterwards private bytes must be within 3 MB of what they were after
#   the first opening, handles within 30 and threads within 2.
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

    [DllImport("user32.dll")]
    static extern int GetSystemMetrics(int index);

    static void Button(uint flags) {
        var input = new INPUT { type = 0 };
        input.u.mi.flags = flags;
        Send(input);
    }

    static void Point(int x, int y) {
        MoveTo(x * 65535 / (GetSystemMetrics(0) - 1), y * 65535 / (GetSystemMetrics(1) - 1));
    }

    // Presses at one point, moves to another in small steps, and lets go.
    public static void DragTo(int fromX, int fromY, int toX, int toY) {
        Point(fromX, fromY);
        System.Threading.Thread.Sleep(100);
        Button(0x0002);
        System.Threading.Thread.Sleep(100);
        for (int step = 1; step <= 40; step++) {
            Point(fromX + (toX - fromX) * step / 40, fromY + (toY - fromY) * step / 40);
            System.Threading.Thread.Sleep(25);
        }
        // Let the dock make room under the icon before it is dropped.
        System.Threading.Thread.Sleep(700);
        Button(0x0004);
    }

    public static int Width() { return GetSystemMetrics(0); }
    public static int Height() { return GetSystemMetrics(1); }

    // A right-click at a point in pixels of the primary display.
    public static void RightClickAt(int x, int y) {
        Point(x, y);
        Button(0x0008);
        Button(0x0010);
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

$config = '{"menuBar":false,"spotlight":true,"spotlightHotkey":"Alt+Space"}'
$configDir = Join-Path $env:APPDATA 'Muelle'
New-Item -ItemType Directory -Force $configDir | Out-Null
# Run on a real computer, the test must not cost the user their settings.
$userConfig = Join-Path $configDir 'config.json'
$backup = "$userConfig.before-test"
if (Test-Path $userConfig) { Copy-Item -Force $userConfig $backup }
Set-Content -Encoding utf8NoBOM $userConfig $config
$log = Join-Path $env:LOCALAPPDATA 'Muelle\muelle.log'
Remove-Item -Force -ErrorAction SilentlyContinue $log

$env:MUELLE_TRACE_SHEETS = '1'
$process = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 20
if ($process.HasExited) { throw "the dock exited while starting (code $($process.ExitCode))" }

function Find-Line([string] $text) {
    Start-Sleep -Seconds 2
    if (-not (Test-Path $log)) { return $false }
    return [bool](Select-String -Path $log -SimpleMatch $text -Quiet)
}
function Open-Launchpad {
    & $Exe --open launchpad
    Start-Sleep -Milliseconds 1500
}
function Open-Spotlight {
    [Keys]::Key(0x12, $false)
    [Keys]::Tap(0x20)
    [Keys]::Key(0x12, $true)
    Start-Sleep -Milliseconds 1200
}
function Close-Sheet {
    [Keys]::Tap(0x1B)
    [Keys]::Tap(0x1B)
    Start-Sleep -Milliseconds 800
}
function Measure-Dock {
    Start-Sleep -Seconds 5
    $process.Refresh()
    [pscustomobject]@{
        PrivateMB = [math]::Round($process.PrivateMemorySize64 / 1MB, 1)
        Handles   = $process.HandleCount
        Threads   = $process.Threads.Count
    }
}

$failures = @()
$before = Measure-Dock

# Typing.
Open-Spotlight
[Keys]::Type('note')
if (Find-Line 'consulta: "note"') { Write-Host 'Spotlight got "note"' } else { $failures += 'Spotlight typing' }
Close-Sheet

Remove-Item -Force -ErrorAction SilentlyContinue $log
Open-Launchpad
[Keys]::Type('note')
if (Find-Line 'consulta: "note"') { Write-Host 'Launchpad got "note"' } else { $failures += 'Launchpad typing' }
Close-Sheet

# Paging: right, right, back left (a page drawn already), right.
Remove-Item -Force -ErrorAction SilentlyContinue $log
Open-Launchpad
foreach ($key in 0x27, 0x27, 0x25, 0x27) {
    [Keys]::Tap($key)
    Start-Sleep -Milliseconds 500
}
Close-Sheet
Start-Sleep -Seconds 1
$turns = @()
if (Test-Path $log) {
    $turns = Select-String -Path $log -Pattern 'página (\d+) en (\d+) ms \((.+)\)' | ForEach-Object {
        [pscustomobject]@{
            Page = [int]$_.Matches[0].Groups[1].Value
            Ms = [int]$_.Matches[0].Groups[2].Value
            Kind = $_.Matches[0].Groups[3].Value
        }
    }
}
$turns | Format-Table | Out-String | Write-Host
$slow = @($turns | Where-Object { $_.Kind -eq 'ya dibujada' -and $_.Ms -gt 20 })
if ($slow.Count) { $failures += "page turns over 20 ms: $($slow.Ms -join ', ')" }

# Leaks.
$first = Measure-Dock
for ($i = 0; $i -lt 30; $i++) {
    Open-Launchpad
    Close-Sheet
}
for ($i = 0; $i -lt 30; $i++) {
    Open-Spotlight
    Close-Sheet
}
Start-Sleep -Seconds 10
$after = Measure-Dock
$rows = @(
    '| Moment | Private bytes | Handles | Threads |',
    '| --- | --- | --- | --- |',
    "| Before any surface | $($before.PrivateMB) MB | $($before.Handles) | $($before.Threads) |",
    "| After the first openings | $($first.PrivateMB) MB | $($first.Handles) | $($first.Threads) |",
    "| After 30 Launchpad + 30 Spotlight | $($after.PrivateMB) MB | $($after.Handles) | $($after.Threads) |"
)
$rows | Write-Host
if ($env:GITHUB_STEP_SUMMARY) {
    @('### Surfaces opened and closed', '') + $rows + @('') | Out-File -Append -Encoding utf8 $env:GITHUB_STEP_SUMMARY
}
if ($after.PrivateMB -gt $first.PrivateMB + 3) { $failures += "private bytes grew $($first.PrivateMB) -> $($after.PrivateMB) MB" }
if ($after.Handles -gt $first.Handles + 30) { $failures += "handles grew $($first.Handles) -> $($after.Handles)" }
if ($after.Threads -gt $first.Threads + 2) { $failures += "threads grew $($first.Threads) -> $($after.Threads)" }

# The menu bar's hidden icons popover: opened and closed 50 times, it
# must give back what it took.
Remove-Item -Force -ErrorAction SilentlyContinue $log
function Open-TrayOverflow {
    & $Exe --open tray-overflow
    Start-Sleep -Milliseconds 700
}
Open-TrayOverflow
Close-Sheet
if (-not (Find-Line 'bandeja: desbordamiento con')) { $failures += 'the hidden icons popover did not open' }
$trayFirst = Measure-Dock
for ($i = 0; $i -lt 50; $i++) {
    Open-TrayOverflow
    Close-Sheet
}
Start-Sleep -Seconds 5
$trayAfter = Measure-Dock
$trayRows = @(
    '| Moment | Private bytes | Handles | Threads |',
    '| --- | --- | --- | --- |',
    "| After the first popover | $($trayFirst.PrivateMB) MB | $($trayFirst.Handles) | $($trayFirst.Threads) |",
    "| After 50 more | $($trayAfter.PrivateMB) MB | $($trayAfter.Handles) | $($trayAfter.Threads) |"
)
$trayRows | Write-Host
if ($env:GITHUB_STEP_SUMMARY) {
    @('### Hidden icons popover opened and closed', '') + $trayRows + @('') | Out-File -Append -Encoding utf8 $env:GITHUB_STEP_SUMMARY
}
if ($trayAfter.PrivateMB -gt $trayFirst.PrivateMB + 2) { $failures += "the popover grew private bytes $($trayFirst.PrivateMB) -> $($trayAfter.PrivateMB) MB" }
if ($trayAfter.Handles -gt $trayFirst.Handles + 20) { $failures += "the popover grew handles $($trayFirst.Handles) -> $($trayAfter.Handles)" }

# Launchpad's menu: a right-click on an app opens its menu and leaves
# Launchpad open; Esc closes the menu, a second Esc Launchpad.
Remove-Item -Force -ErrorAction SilentlyContinue $log
Open-Launchpad
$icon = if (Test-Path $log) {
    Select-String -Path $log -Pattern 'primer icono en (-?\d+),(-?\d+)' | Select-Object -Last 1
}
if (-not $icon) {
    $failures += 'Launchpad did not say where its first icon is'
} else {
    $x = [int]$icon.Matches[0].Groups[1].Value
    $y = [int]$icon.Matches[0].Groups[2].Value
    [Keys]::RightClickAt($x, $y)
    Start-Sleep -Milliseconds 800
    if (-not (Find-Line 'launchpad: menú de')) { $failures += 'right-click did not open the app menu' }
    if (Find-Line 'hoja: cerrada') { $failures += 'right-click closed Launchpad' }
    [Keys]::Tap(0x1B)
    Start-Sleep -Milliseconds 800
    if (-not (Find-Line 'launchpad: menú cerrado')) { $failures += 'Esc did not close the app menu' }
    if (Find-Line 'hoja: cerrada') { $failures += 'Esc closed Launchpad along with its menu' }
    [Keys]::Tap(0x1B)
    Start-Sleep -Milliseconds 800
    if (-not (Find-Line 'hoja: cerrada')) { $failures += 'the second Esc did not close Launchpad' }
}
Close-Sheet

# Launchpad to the Dock: an app pressed and pulled out leaves Launchpad,
# which fades away, and dropped on the dock it is pinned there.
function Get-Pinned {
    if (-not (Test-Path $userConfig)) { return @() }
    $saved = Get-Content -Raw $userConfig | ConvertFrom-Json
    return @($saved.pinned)
}
$pinnedBefore = Get-Pinned
Remove-Item -Force -ErrorAction SilentlyContinue $log
Open-Launchpad
$icon = if (Test-Path $log) {
    Select-String -Path $log -Pattern 'primer icono en (-?\d+),(-?\d+)' | Select-Object -Last 1
}
if (-not $icon) {
    $failures += 'Launchpad did not say where its first icon is'
} else {
    $screenWidth = [Keys]::Width()
    $screenHeight = [Keys]::Height()
    [Keys]::DragTo([int]$icon.Matches[0].Groups[1].Value, [int]$icon.Matches[0].Groups[2].Value,
        [int]($screenWidth / 2), $screenHeight - 36)
    Start-Sleep -Seconds 2
    if (-not (Find-Line 'sale hacia el dock')) { $failures += 'pulling an app did not take it out of Launchpad' }
    if (-not (Find-Line 'dock: arrastre desde launchpad')) { $failures += 'the dock did not take the drag from Launchpad' }
    if (-not (Find-Line 'hoja: cerrada')) { $failures += 'Launchpad stayed after an app was dragged out' }
    $pinnedAfter = Get-Pinned
    if ($pinnedAfter.Count -le $pinnedBefore.Count) {
        $failures += "the app dropped on the dock was not pinned ($($pinnedBefore.Count) -> $($pinnedAfter.Count))"
    }
}
Close-Sheet

# Shell dialogs. Windows shows Empty Recycle Bin's question, and a file
# operation's, without an owner, so it hangs off the desktop window, which
# fills the screen; the dock took that for a full-screen app and hid. A
# question owned by the desktop must leave the dock where it is, and so
# must the Empty Trash sheet that replaces Windows' question.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class Desktop {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string className, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int MessageBox(IntPtr owner, string text, string caption, uint type);
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
}
'@
Remove-Item -Force -ErrorAction SilentlyContinue $log
$question = [powershell]::Create()
[void]$question.AddScript({
    $desktop = [Desktop]::FindWindow('Progman', $null)
    [Desktop]::MessageBox($desktop, 'Permanently erase the items?', 'Muelle shell dialog test', 1)
})
$asked = $question.BeginInvoke()
Start-Sleep -Seconds 2
$dialog = [Desktop]::FindWindow('#32770', 'Muelle shell dialog test')
# Alt lets this process bring its own dialog to the front.
[Keys]::Tap(0x12)
[void][Desktop]::SetForegroundWindow($dialog)
Start-Sleep -Seconds 4
$front = [Desktop]::GetForegroundWindow() -eq $dialog
Write-Host "desktop-owned question in front: $front"
if ($dialog -ne [IntPtr]::Zero) {
    [void][Desktop]::SetForegroundWindow($dialog)
    [Keys]::Tap(0x1B)
}
[void]$question.EndInvoke($asked)
$question.Dispose()
if (-not $front) { Write-Host '::warning::the desktop-owned question never came to the front' }
if (Find-Line 'se oculta por pantalla completa') { $failures += 'the dock hid for a desktop-owned dialog' }

Remove-Item -Force -ErrorAction SilentlyContinue $log
& $Exe --open empty-trash
Start-Sleep -Seconds 3
if (Find-Line 'se oculta por pantalla completa') { $failures += 'the dock hid for the Empty Trash sheet' }
# Esc is Cancel: nothing is erased.
Close-Sheet

$process.Refresh()
$alive = -not $process.HasExited
if ($alive) { Stop-Process -Id $process.Id -Force }
Start-Sleep -Seconds 1
Remove-Item -Force -ErrorAction SilentlyContinue $userConfig
if (Test-Path $backup) { Move-Item -Force $backup $userConfig }

if (Test-Path $log) {
    Write-Host '--- dock log ---'
    Get-Content $log | Select-Object -Last 40 | Write-Host
}
if (-not $alive) { $failures += 'the dock exited during the test' }
if ($failures) { throw "surface test failed: $($failures -join '; ')" }
