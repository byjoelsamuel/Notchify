# Emits one JSON line per poll: the current media session and the system readouts.
#
# A single long-lived process rather than one spawn per sample. Starting PowerShell
# costs the better part of a second, which would make the notch feel broken; this pays
# that once and then writes a line every interval.

$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

# WinRT's IAsyncOperation is not awaitable from PowerShell directly. This pulls the
# generic AsTask out of WindowsRuntimeSystemExtensions and waits on the Task instead.
Add-Type -AssemblyName System.Runtime.WindowsRuntime
# For the power status below, which is the same call the taskbar meter makes.
Add-Type -AssemblyName System.Windows.Forms
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() |
  Where-Object {
    $_.Name -eq 'AsTask' -and
    $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
  } | Select-Object -First 1

function Await($op, $type) {
  if ($null -eq $op -or $null -eq $asTask) { return $null }
  $task = $asTask.MakeGenericMethod($type).Invoke($null, @($op))
  if ($task.Wait(2000)) { return $task.Result }
  return $null
}

$managerType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media, ContentType = WindowsRuntime]
$manager = Await ($managerType::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])

function Get-Media {
  if ($null -eq $manager) { return $null }
  $session = $manager.GetCurrentSession()
  if ($null -eq $session) { return $null }

  $props = Await ($session.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
  if ($null -eq $props) { return $null }

  $timeline = $session.GetTimelineProperties()
  $playback = $session.GetPlaybackInfo()

  [pscustomobject]@{
    title    = $props.Title
    artist   = $props.Artist
    album    = $props.AlbumTitle
    appId    = $session.SourceAppUserModelId
    playing  = ($playback.PlaybackStatus -eq 4)
    position = [math]::Round($timeline.Position.TotalMilliseconds)
    duration = [math]::Round($timeline.EndTime.TotalMilliseconds)
    updated  = [math]::Round(([DateTimeOffset]$timeline.LastUpdatedTime).ToUnixTimeMilliseconds())
  }
}

function Get-Battery {
  # Win32_Battery is frequently empty on a laptop that plainly has a battery: the
  # class is populated by the vendor's ACPI driver and plenty of them do not bother.
  # GetSystemPowerStatus, which is what SystemInformation.PowerStatus calls and what
  # the taskbar meter reads, answers on every machine that has one.
  try {
    $p = [System.Windows.Forms.SystemInformation]::PowerStatus
    # Bit 128 of BatteryChargeStatus is NoSystemBattery; 255 means it would not say.
    $flags = [int]$p.BatteryChargeStatus
    if (($flags -band 128) -eq 0 -and $flags -ne 255) {
      $pct = [math]::Round($p.BatteryLifePercent * 100)
      if ($pct -ge 0 -and $pct -le 100) {
        return [pscustomobject]@{
          percent  = $pct
          charging = ($p.PowerLineStatus -eq 'Online')
        }
      }
    }
  } catch { }

  $b = Get-CimInstance -ClassName Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($null -eq $b) { return $null }
  [pscustomobject]@{
    percent  = $b.EstimatedChargeRemaining
    charging = ($b.BatteryStatus -eq 2)
  }
}

function Get-Net {
  $a = Get-NetConnectionProfile -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($null -eq $a) { return [pscustomobject]@{ kind = 'none'; name = ''; online = $false } }
  $kind = if ($a.InterfaceAlias -match 'Wi-?Fi|Wireless') { 'wifi' } else { 'ethernet' }
  [pscustomobject]@{
    kind   = $kind
    name   = $a.Name
    online = ($a.IPv4Connectivity -eq 'Internet' -or $a.IPv6Connectivity -eq 'Internet')
  }
}

function Get-Brightness {
  $b = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($null -eq $b) { return $null }
  return [int]$b.CurrentBrightness
}

while ($true) {
  $payload = [pscustomobject]@{
    media      = Get-Media
    battery    = Get-Battery
    network    = Get-Net
    brightness = Get-Brightness
  }
  $payload | ConvertTo-Json -Compress -Depth 4
  [Console]::Out.Flush()
  Start-Sleep -Milliseconds 900
}
