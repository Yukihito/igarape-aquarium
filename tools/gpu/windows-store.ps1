param([string]$Action, [long]$RequiredMiB)
$ErrorActionPreference = 'Stop'
$base = 'D:\Igarape'
$folders = 'experiments','incoming','preserved','inventory'
$me = [Security.Principal.WindowsIdentity]::GetCurrent().User
$allowed = @($me.Value,'S-1-5-18','S-1-5-32-544')

function Assert-PrivateDirectory([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Not a physical directory: $Path"
    }
    $acl = Get-Acl -LiteralPath $Path
    if ($Path -eq $base -and -not $acl.AreAccessRulesProtected) { throw "Unexpected inheritance: $Path" }
    $type = [Security.Principal.SecurityIdentifier]
    if ($acl.GetOwner($type).Value -ne $me.Value) { throw "Unexpected owner: $Path" }
    $rules = @($acl.GetAccessRules($true,$true,$type))
    if ($rules.Count -ne $allowed.Count) { throw "Unexpected permissions: $Path" }
    foreach ($id in $allowed) {
        $match = @($rules | Where-Object {
            $_.IdentityReference.Value -eq $id -and $_.AccessControlType -eq 'Allow' -and
            $_.FileSystemRights -eq 'FullControl' -and [int]$_.InheritanceFlags -eq 3 -and
            $_.PropagationFlags -eq 'None'
        })
        if ($match.Count -ne 1) { throw "Unexpected access rule: $Path" }
    }
}

# Inspect only the known job families in the dedicated account. Leave the tools
# under LocalAppData and all existing measurements in place.
function Save-Inventory {
    $rows = foreach ($dir in Get-ChildItem -LiteralPath $HOME -Directory) {
        if ($dir.Name -notmatch '^(asase[2-7]?|specimen|shaders)-[a-z0-9_-]+$') { continue }
        if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $files = @(Get-ChildItem -LiteralPath $dir.FullName -File -Recurse -Force)
        $family = ($dir.Name -split '-')[0].ToLowerInvariant()
        if ($family -match '^asase[2-6]?$') { $family = 'asase' }
        [pscustomobject]@{
            Family=$family; Job=$dir.Name; Files=$files.Count
            Bytes=[long]($files | Measure-Object Length -Sum).Sum
            Tar=[long]($files | Where-Object Name -eq 'measurements.tar' | Measure-Object Length -Sum).Sum
            PNG=[long]($files | Where-Object Extension -eq '.png' | Measure-Object Length -Sum).Sum
            Exe=[long]($files | Where-Object Extension -eq '.exe' | Measure-Object Length -Sum).Sum
        }
    }
    if (-not $rows) { throw 'No legacy jobs found' }
    $name = 'inventory\legacy-c-' + [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss-fff') + '.csv'
    $rows | Sort-Object Job | Export-Csv -LiteralPath (Join-Path $base $name) -NoTypeInformation -NoClobber -Encoding UTF8
    Write-Output $name
    $rows | Group-Object Family | ForEach-Object {
        $group = $_.Group
        $sums = foreach ($key in 'Files','Bytes','PNG','Tar','Exe') { ($group | Measure-Object $key -Sum).Sum }
        Write-Output ("{0} jobs={1} files,bytes,png,tar,exe={2}" -f $_.Name,$_.Count,($sums -join ','))
    }
}

try {
    if ($env:USERNAME -ne 'igarape') { throw 'Use the dedicated account' }
    $disk = [IO.DriveInfo]::new('D')
    if (-not $disk.IsReady -or $disk.DriveType -ne 'Fixed' -or $disk.DriveFormat -ne 'NTFS') {
        throw 'D: is not a ready NTFS data drive'
    }
    if ($Action -eq 'setup' -and -not (Test-Path -LiteralPath $base)) {
        $acl = [Security.AccessControl.DirectorySecurity]::new()
        $acl.SetAccessRuleProtection($true,$false)
        foreach ($id in $allowed) {
            $sid = [Security.Principal.SecurityIdentifier]::new($id)
            $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
                $sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
        }
        [IO.Directory]::CreateDirectory($base,$acl) | Out-Null
    }
    Assert-PrivateDirectory $base
    foreach ($folder in $folders) {
        $path = Join-Path $base $folder
        if ($Action -eq 'setup' -and -not (Test-Path -LiteralPath $path)) {
            New-Item -Path $path -ItemType Directory | Out-Null
        }
        Assert-PrivateDirectory $path
    }
    if ($Action -eq 'inventory') { Save-Inventory; return }
    $available = $disk.AvailableFreeSpace
    $reserve = 20GB
    if ($Action -eq 'check') {
        if ($RequiredMiB -lt 1 -or $RequiredMiB -gt [Math]::Floor(($available-$reserve)/1MB)) {
            throw "Insufficient space on D: free=$available reserve=$reserve requestMiB=$RequiredMiB"
        }
        Write-Output 'READY'
    } else {
        Write-Output "Storage $base ACL OK free=$available reserve=$reserve"
    }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
