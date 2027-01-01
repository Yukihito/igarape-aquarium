"""Selective transfers through the existing igarape-gpu account."""
import hashlib
import re
import secrets
import shutil
import subprocess
import tempfile
from pathlib import Path

SSH = ["-F", str(Path.home() / ".ssh/igarape_config"), "-oBatchMode=yes",
       "-oStrictHostKeyChecking=yes", "-oConnectTimeout=10"]
BASE = "D:/Igarape/"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check(path, item):
    if (path.is_symlink() or not path.is_file() or path.stat().st_size != item["size"]
            or digest(path) != item["sha256"]):
        raise ValueError(f"原本と一致しません。ファイルは変更しません {path}")


def space(folder, required):
    if shutil.disk_usage(folder).free < required + 1024**3:
        raise ValueError(f"空き不足 {folder} (+1 GiB の余裕が必要)")


def ps(code):
    script = "$ErrorActionPreference='Stop'\ntry {\n" + code + """
} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }

"""
    return subprocess.check_output(
        ["/usr/bin/ssh", "-T", *SSH, "igarape-gpu", "powershell.exe -NoProfile -NonInteractive -Command -"],
        input=script, text=True).splitlines()


def sftp(folder, commands):
    subprocess.run(["/usr/bin/sftp", *SSH, "-b", "-", "igarape-gpu"], cwd=folder,
                   input="\n".join(commands) + "\n", text=True, check=True)


def remote(name):
    if not re.fullmatch(r"(?:experiments/[A-Za-z0-9_-]+/(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_-]+[.](?:png|jpg|csv|txt|scene|mp4|bgra|uv|png[.](?:probes|(?:object|range|local|normal)[.]png))|preserved/[0-9a-f]{64}[.][a-z0-9]+)", name):
        raise ValueError(f"不正な Windows パス {name}")
    return BASE + name


def inventory(names):
    subprocess.run(["tools/gpu/windows-store.sh", "status"], check=True)
    paths = ",".join("'" + remote(n) + "'" for n in names)
    rows = ps("""
    foreach ($p in @(""" + paths + """)) {
        $f = Get-Item -LiteralPath $p -Force
        $node = $f
        while ($node) {
            if ($node.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse point" }
            if ($node.PSIsContainer) { $node = $node.Parent } else { $node = $node.Directory }
        }
        $h = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
        Write-Output "$($f.Length) $h"
    }
""")
    if len(rows) != len(names) or any(not re.fullmatch("[1-9][0-9]* [0-9A-F]{64}", r) for r in rows):
        raise ValueError("Windows のファイル一覧を取得できませんでした")
    return [dict(size=int(row.split()[0]), sha256=row.split()[1].lower(), windows=n)
            for n, row in zip(names, rows)]


def download(folder, pairs):
    # Local batch names are derived only from verified hex digests.
    commands = []
    pending = {}
    for name, item in pairs:
        src = remote(name)
        if not re.fullmatch("[0-9a-f]{64}", item["sha256"]):
            raise ValueError("Invalid digest")
        part = folder / (item["sha256"] + ".part")
        if part.is_symlink():
            raise ValueError(part)
        if part in pending:
            continue
        pending[part] = item
        size = part.stat().st_size if part.exists() else 0
        if size < item["size"]:
            commands.append(f"{'reget' if size else 'get'} /{src} {part.name}")
    space(folder, sum(item["size"] for item in pending.values()))
    if commands:
        sftp(folder, commands)
    for part, item in pending.items():
        check(part, item)


def preserve(source, item):
    # Stage on the private volume, hash on Windows, and never replace a prior copy.
    check(source, item)
    name = "preserved/" + item["sha256"] + source.suffix.lower()
    dst = remote(name)
    subprocess.run(["tools/gpu/windows-store.sh", "check", str(1 + item["size"] // 1048576)], check=True)
    tmp = BASE + "incoming/" + secrets.token_hex(16) + ".part"
    with tempfile.TemporaryDirectory(dir="Gallery") as d:
        # A fixed local basename keeps Unicode, spaces and SFTP metacharacters out of the batch.
        (Path(d) / "source").symlink_to(source.resolve())
        sftp(d, [f"put source /{tmp}"])
    if ps(f"""
    $staging = '{tmp}'
    $target = '{dst}'
    if ((Get-FileHash -LiteralPath $staging -Algorithm SHA256).Hash -ne '{item["sha256"]}') {{ throw 'SHA-256 mismatch' }}
    if (-not (Test-Path -LiteralPath $target)) {{ [IO.File]::Move($staging,$target) }}
    if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne '{item["sha256"]}') {{ throw 'Existing file differs' }}
    if (Test-Path -LiteralPath $staging) {{ Remove-Item -LiteralPath $staging }}
    Write-Output 'OK'
""") != ["OK"]:
        raise ValueError("Windows の複製を確認できませんでした")
    return name
