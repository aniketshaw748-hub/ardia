# Two hidden Windows tasks. The first runs the page server (gate.py) as a hidden Windows task: at sign-in, and again within a minute if it ever stops.
# While it runs, the every-minute trigger does nothing (IgnoreNew).
$name = "Ardia T3 chat"
$do = New-ScheduledTaskAction -Execute "$PSScriptRoot\gate\.venv\Scripts\pythonw.exe" -Argument "gate.py" -WorkingDirectory "$PSScriptRoot\gate"
$me = "$env:USERDOMAIN\$env:USERNAME"
$logon = New-ScheduledTaskTrigger -AtLogOn -User $me
$often = New-ScheduledTaskTrigger -Once -At (Get-Date).Date -RepetitionInterval (New-TimeSpan -Minutes 1)
$how = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
$who = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName $name -Action $do -Trigger $logon, $often -Settings $how -Principal $who -Force | Out-Null
Start-ScheduledTask -TaskName $name

# The second runs T3 Code's server while the T3 app is closed (standby/standby.py). No trigger: the page server starts it when asked.
$name = "Ardia T3 standby"
$do = New-ScheduledTaskAction -Execute "$PSScriptRoot\gate\.venv\Scripts\pythonw.exe" -Argument "standby.py" -WorkingDirectory "$PSScriptRoot\standby"
Register-ScheduledTask -TaskName $name -Action $do -Settings $how -Principal $who -Force | Out-Null
