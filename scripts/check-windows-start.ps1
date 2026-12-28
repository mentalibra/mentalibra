# Starts and closes Mentalibra on Windows like somebody who uses it: only one
# app may stay, and without a window it goes on only if it starts at sign-in.
param([Parameter(Mandatory)][string]$App)

$ErrorActionPreference = "Stop"
$App = Resolve-Path $App
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

# A process also has windows that nobody sees, so look for this one by name.
Add-Type -Namespace Native -Name Window -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowW(string className, string title);
[DllImport("user32.dll")]
public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
'@

function Find-Window { [Native.Window]::FindWindowW([NullString]::Value, "Mentalibra") }

function Test-Window {
    $window = Find-Window
    $window -ne [IntPtr]::Zero -and [Native.Window]::IsWindowVisible($window)
}

function Close-Window {
    $closeMessage = 0x10
    [void][Native.Window]::PostMessageW((Find-Window), $closeMessage, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Wait-Until([scriptblock]$IsDone, [string]$Problem) {
    $end = (Get-Date).AddSeconds(60)
    while (-not (& $IsDone)) {
        if ((Get-Date) -gt $end) { throw $Problem }
        Start-Sleep -Milliseconds 250
    }
}

function Stop-App {
    Get-Process mentalibra -ErrorAction SilentlyContinue | Stop-Process -Force
    Wait-Until { -not (Get-Process mentalibra -ErrorAction SilentlyContinue) } "The app cannot be stopped."
}

try {
    $first = Start-Process $App -PassThru
    Wait-Until { Test-Window } "The first app shows no window."
    $second = Start-Process $App -PassThru
    Wait-Until { $second.HasExited } "The second app is still running."
    if ($first.HasExited) { throw "The first app has ended." }
    Close-Window
    Wait-Until { $first.HasExited } "Closing the window does not end the app."
    Write-Output "A second start ends, and so does the app with its window."

    $both = 1..2 | ForEach-Object { Start-Process $App -PassThru }
    Wait-Until { @($both | Where-Object { -not $_.HasExited }).Count -eq 1 } "Two apps are running."
    Wait-Until { Test-Window } "The remaining app shows no window."
    Write-Output "Of two starts at once, one app stays."
    Stop-App

    $hidden = Start-Process $App -ArgumentList "--hidden" -PassThru
    Wait-Until { (Find-Window) -ne [IntPtr]::Zero } "The hidden app does not start."
    Start-Sleep -Seconds 5
    if ($hidden.HasExited) { throw "The hidden app has ended." }
    if (Test-Window) { throw "The hidden app shows a window." }
    Start-Process $App
    Wait-Until { Test-Window } "The hidden app does not open its window."
    if ($hidden.HasExited) { throw "The hidden app was replaced." }
    Write-Output "Started at sign-in, the app opens its window only when asked."

    # A fresh user profile may not have the key yet.
    if (-not (Test-Path $runKey)) { New-Item $runKey -Force | Out-Null }
    New-ItemProperty $runKey -Name Mentalibra -Value "`"$App`" --hidden" -Force | Out-Null
    Close-Window
    Wait-Until { -not (Test-Window) } "The window does not close."
    Start-Sleep -Seconds 3
    if ($hidden.HasExited) { throw "The app ends although it starts at sign-in." }
    Write-Output "With autostart, the app goes on without its window."
} finally {
    Remove-ItemProperty $runKey -Name Mentalibra -ErrorAction SilentlyContinue
    Stop-App
}
