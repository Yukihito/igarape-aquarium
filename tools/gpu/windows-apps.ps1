# Sent on stdin after the two real GPU checks. Never create or repair permissions here.
param([string]$Job, [string]$Viewer, [string]$Asase, [string]$Specimen)
$ErrorActionPreference = 'Stop'
$apps = 'D:\Igarape-Apps'
$me = [Security.Principal.WindowsIdentity]::GetCurrent().User
$type = [Security.Principal.SecurityIdentifier]

function Assert-Item([string]$Path, [bool]$Directory, [bool]$Visible) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Unexpected file or link: $Path"
    }
    $acl = Get-Acl -LiteralPath $Path
    $root = $Path -eq $apps
    if ($acl.GetOwner($type) -ne $me -or $acl.AreAccessRulesProtected -ne $root) {
        throw "Unexpected owner or inheritance: $Path"
    }
    $rules = @($acl.GetAccessRules($true,$true,$type))
    $ids = @($me.Value,'S-1-5-18','S-1-5-32-544')
    if ($Visible) { $ids += $Viewer }
    if ($rules.Count -ne $ids.Count) { throw "Unexpected permissions: $Path" }
    foreach ($id in $ids) {
        $rights = if ($id -eq $Viewer) { 'ReadAndExecute, Synchronize' } else { 'FullControl' }
        $flags = if ($Directory) { 3 } else { 0 }
        $matchesForId = @($rules | Where-Object {
            $_.IdentityReference.Value -eq $id -and $_.AccessControlType -eq 'Allow' -and
            $_.FileSystemRights -eq $rights -and $_.IsInherited -ne $root -and
            [int]$_.InheritanceFlags -eq $flags -and $_.PropagationFlags -eq 'None'
        })
        if ($matchesForId.Count -ne 1) { throw "Unexpected access rule: $Path" }
    }
}

function Get-Digest([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

$pending = @()
try {
    if ($env:USERNAME -ne 'igarape' -or $Job -cnotmatch '^shaders-[a-zA-Z0-9]{8}$' -or
        $Asase -notmatch '^[a-f0-9]{64}$' -or $Specimen -notmatch '^[a-f0-9]{64}$' -or
        $Viewer -eq $me.Value -or $Viewer -notmatch '^S-1-5-21-(\d+-){3}\d+$' -or
        [Security.Principal.SecurityIdentifier]::new($Viewer).AccountDomainSid -ne $me.AccountDomainSid) {
        throw 'Invalid Windows deployment parameters'
    }
    $source = Join-Path 'D:\Igarape\experiments' $Job
    Assert-Item $source $true $false
    Assert-Item $apps $true $true
    # Preflight both apps, including locks, before replacing either executable.
    $hashes = @{ Asase=$Asase; Specimen=$Specimen }
    foreach ($name in 'Asase','Specimen') {
        $src = Join-Path $source "$name.exe"
        $dst = Join-Path $apps "$name.exe"
        Assert-Item $src $false $false
        if ((Get-Digest $src) -ne $hashes[$name]) { throw "Tested binary mismatch: $src" }
        $exists = Test-Path -LiteralPath $dst
        if ($exists) {
            Assert-Item $dst $false $true
            if ((Get-Digest $dst) -eq $hashes[$name]) { Write-Output "Unchanged $dst"; continue }
            [IO.File]::Open($dst,'Open','ReadWrite','None').Dispose()
        }
        $tmp = Join-Path $apps ([guid]::NewGuid().ToString('N') + '.tmp')
        # Copy bytes into a new file so that it inherits the viewing directory's ACL.
        $stream = [IO.File]::Open($tmp,'CreateNew','Write','None')
        try {
            $pending += [pscustomobject]@{Tmp=$tmp; Dest=$dst; Exists=$exists; Hash=$hashes[$name]}
            $inputFile = [IO.File]::OpenRead($src)
            try { $inputFile.CopyTo($stream) } finally { $inputFile.Dispose() }
        } finally { $stream.Dispose() }
        Assert-Item $tmp $false $true
        if ((Get-Digest $tmp) -ne $hashes[$name]) { throw "Staging mismatch: $src" }
    }
    foreach ($app in $pending) {
        if ($app.Exists) {
            [IO.File]::Replace($app.Tmp,$app.Dest,[NullString]::Value)
        } else {
            [IO.File]::Move($app.Tmp,$app.Dest)
        }
        Assert-Item $app.Dest $false $true
        if ((Get-Digest $app.Dest) -ne $app.Hash) { throw "Deployment mismatch: $($app.Dest)" }
        Write-Output "Updated $($app.Dest) $($app.Hash)"
    }
    Write-Output 'Apps verified'
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
} finally {
    foreach ($app in $pending) { [IO.File]::Delete($app.Tmp) }
}
