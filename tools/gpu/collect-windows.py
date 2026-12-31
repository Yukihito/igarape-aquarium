"""Resume one measurement archive, then verify it before exposing any results."""
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile

SSH = ["-F", str(Path.home() / ".ssh/igarape_config"), "-oBatchMode=yes", "-oConnectTimeout=10"]


def location(saved, job, current):
    # Old runs used the SFTP home directory. Never search both for the same name.
    if not re.fullmatch(r"Asase7-[A-Za-z0-9_-]+-(?:matched|full|film)", job):
        raise ValueError("Invalid job name")
    if current != "D:/Igarape/experiments/" + job:
        raise ValueError("Unexpected experiment root")
    if saved == job:
        return job, job
    if saved == current:
        return current, "/" + current
    raise ValueError("Job name or mode differs from the saved measurement")


def remote_info(directory):
    command = f"""try {{
    $f = Get-Item -LiteralPath '{directory}/measurements.tar' -ErrorAction Stop
    $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256 -ErrorAction Stop).Hash
    Write-Output "$($f.Length) $hash"
}} catch {{ exit 1 }}

"""
    output = subprocess.check_output(
        ["/usr/bin/ssh", "-T", *SSH, "igarape-gpu", "powershell.exe -NoProfile -NonInteractive -Command -"],
        input=command, text=True).strip()
    if not re.fullmatch(r"[1-9][0-9]* [a-fA-F0-9]{64}", output):
        raise ValueError("Missing archive size or SHA-256")
    size, digest = output.split()
    return int(size), digest.lower()


def receive(remote, partial, resume):
    # No local path is interpolated into the SFTP batch.
    verb = "reget" if resume else "get"
    subprocess.run(["/usr/bin/sftp", *SSH, "-b", "-", "igarape-gpu"], cwd=partial.parent,
                   input=f"cd {remote}\n{verb} measurements.tar incoming.tar\n", text=True, check=True)


def verified(path, size, digest):
    if not path.is_file() or path.stat().st_size != size:
        return False
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest() == digest


def check_contents(archive, target):
    # Only the capture directories and the three full-run logs belong here.
    with tarfile.open(archive, "r:") as records:
        members = records.getmembers()
        if not members:
            raise ValueError("Empty measurements")
        for item in members:
            name = item.name
            capture = r"win(?:[123]-[A-Za-z0-9_-]+|-film)"
            directory = re.fullmatch(capture, name)
            result = re.fullmatch(capture + r"/[A-Za-z0-9_-]+[.][A-Za-z0-9]+", name)
            log = name in ("hidden.txt", "long.csv", "stages.csv")
            if not ((item.isdir() and directory) or (item.isfile() and (result or log))):
                raise ValueError(f"Unexpected archive entry: {name}")
            path = target / name
            if path.parent.is_symlink() or path.is_symlink():
                raise ValueError(f"Unexpected extraction symlink: {name}")


def collect(folder, job, current):
    remote, sftp = location((folder / "job").read_text().rstrip("\r\n"), job, current)
    partial = folder / "incoming.tar"
    archive = folder / "measurements.tar"
    if partial.is_symlink() or archive.is_symlink():
        raise ValueError("Unexpected archive symlink")
    size, digest = remote_info(remote)
    # The Windows job writes an uncompressed tar. Budget for extraction as well.
    prior = partial.stat().st_size if partial.exists() else 0
    reuse = archive.exists()
    remaining = 0 if reuse else max(0, size - prior)
    required = size + remaining + 1024**3
    if shutil.disk_usage(folder).free < required:
        raise ValueError(f"Insufficient space on Mac: need {required} bytes")
    if reuse:
        if not verified(archive, size, digest):
            raise ValueError("Existing archive differs. Preserved both copies.")
    else:
        if prior < size:
            receive(sftp, partial, prior > 0)
        if not verified(partial, size, digest):
            # A resumed prefix may belong to a different or damaged transfer.
            raise ValueError("Checksum mismatch. Move incoming.tar aside before retrying collect.")
    check_contents(archive if reuse else partial, folder.parent)
    if not reuse:
        partial.rename(archive)
    print(f"Verified {size} bytes  SHA256 {digest}")
    subprocess.run(["/usr/bin/tar", "-xf", archive, "-C", folder.parent], check=True)


if __name__ == "__main__":
    try:
        collect(Path(sys.argv[1]), *sys.argv[2:])
    except KeyboardInterrupt:
        sys.exit("Interrupted. Run collect with the same name and mode to resume.")
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"collect: {error}")
