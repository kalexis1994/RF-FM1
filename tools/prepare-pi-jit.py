"""Prepare the pinned fm1-core for a Cargo path override, outside Cargo's cache."""
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "aarch64-unknown-linux-gnu"
REV = "59842cab93571ad73a763165e5e730c0c946f928"
GIT = "https://github.com/joakimeriksson/fm1-emu.git"
PATCH = ROOT / "tools/pi4-jit.patch"


def run(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT)


def prepare():
    # The override must have exactly the dependency graph in Cargo.lock.
    metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1",
                              "--filter-platform", TARGET))
    core, = [p for p in metadata["packages"] if p["name"] == "fm1-core"]
    if core["source"] != f"git+{GIT}?rev={REV}#{REV}":
        raise RuntimeError("fm1-core changed. Review the Pi JIT patch against the new revision.")
    checkout = Path(core["manifest_path"]).parent
    # Read the pinned tree, independent of the checkout's local line endings.
    source = run("git", "-C", str(checkout), "archive", "--format=zip", REV)
    patch = PATCH.read_bytes().replace(b"\r\n", b"\n")
    key = hashlib.sha256(REV.encode() + patch + Path(__file__).read_bytes()).hexdigest()[:16]
    dest = ROOT / "target" / ("fm1-core-" + key)
    if not dest.is_dir():
        dest.parent.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
            stage = Path(temp) / "fm1-core"
            with zipfile.ZipFile(io.BytesIO(source)) as archive:
                for item in archive.namelist():
                    if item == "build.rs" or (item.startswith("src/") and item.endswith(".rs")):
                        archive.extract(item, stage)
            # Standalone workspace for the upstream core's own ARM64 tests.
            manifest = f"""[workspace]
[package]
name = "fm1-core"
version = "{core['version']}"
edition = "{core['edition']}"
license = "{core['license']}"
publish = false

[dependencies]
fm1-isa = {{ git = "{GIT}", rev = "{REV}" }}
"""
            (stage / "Cargo.toml").write_text(manifest, encoding="utf-8")
            subprocess.run(["git", "apply", "--directory=" + stage.relative_to(ROOT).as_posix(),
                            "--whitespace=error", "-"], cwd=ROOT, input=patch, check=True)
            stage.rename(dest)
    return dest.relative_to(ROOT).as_posix()


if __name__ == "__main__":
    print(prepare())
