"""Package exactly one Windows binary and its user-facing instructions."""
from hashlib import sha256
from pathlib import Path
import sys
from zipfile import ZIP_DEFLATED, ZipFile


def package(exe, out):
    name = {"asase": "Asase", "specimen": "Specimen"}[exe.stem]
    archive = out / f"{name}-windows-x64.zip"
    guide = Path(__file__).resolve().parents[1] / "docs" / f"windows-{exe.stem}-release.md"
    with ZipFile(archive, "x", compression=ZIP_DEFLATED) as z:
        z.write(exe, name + ".exe")
        z.write(guide, "README.md")
    with ZipFile(archive) as z:
        if z.testzip() or z.read(name + ".exe") != exe.read_bytes():
            raise ValueError(f"Archive verification failed: {archive}")
    checksum = sha256(archive.read_bytes()).hexdigest()
    with Path(str(archive) + ".sha256").open("x") as f:
        f.write(f"{checksum}  {archive.name}\n")
    return archive


if __name__ == "__main__":
    print(package(Path(sys.argv[1]), Path(sys.argv[2])))
