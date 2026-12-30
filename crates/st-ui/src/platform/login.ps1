# Invoked only by the Windows desktop app. Paths are data, never PowerShell source.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$name = 'Speech Translate - Logon - ' + $identity.User.Value
$mode = $env:ST_LOGIN_MODE
$manageTask = $env:ST_LOGIN_TASK -eq '1'
if ($mode -eq 'inspect' -or $manageTask) {
    $task = Get-ScheduledTask -TaskPath '\' | Where-Object TaskName -eq $name
    if ($mode -eq 'inspect') {
        if ($task -and $task.State -ne 'Disabled') { 'registered' } else { 'missing' }
        exit 0
    }
}
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\Microsoft\Windows\CurrentVersion\Run')
$valueName = 'SpeechTranslate'
$previous = $key.GetValue($valueName)
$exe = $env:ST_LOGIN_EXE
$background = $env:ST_LOGIN_BACKGROUND -eq '1'
try {
    if ($mode -eq 'normal') {
        $command = '"' + $exe + '"'
        if ($background) { $command += ' --minimized' }
        $key.SetValue($valueName, $command)
    } else {
        $key.DeleteValue($valueName, $false)
    }
    if ($mode -eq 'highest' -and $manageTask) {
        $actionParams = @{ Execute = $exe; WorkingDirectory = [IO.Path]::GetDirectoryName($exe) }
        if ($background) { $actionParams.Argument = '--minimized' }
        $action = New-ScheduledTaskAction @actionParams
        $trigger = New-ScheduledTaskTrigger -AtLogOn -User $identity.Name
        $principal = New-ScheduledTaskPrincipal -UserId $identity.Name -LogonType Interactive -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
        Register-ScheduledTask -TaskName $name -TaskPath '\' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
    } elseif ($manageTask -and $task) {
        Unregister-ScheduledTask -TaskName $name -TaskPath '\' -Confirm:$false
    }
} catch {
    if ($null -eq $previous) { $key.DeleteValue($valueName, $false) } else { $key.SetValue($valueName, $previous) }
    throw
} finally {
    $key.Dispose()
}
