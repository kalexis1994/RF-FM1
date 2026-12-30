"""Prepare the pinned FM-1 emulator crates for a Cargo path override, outside Cargo's cache."""
import argparse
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
SYNC = ROOT / "tools/pi4-sync.patch"
DSP = ROOT / "tools/pi4-dsp.patch"
PARALLEL = ROOT / "tools/pi4-parallel.patch"
DUAL = ROOT / "tools/pi4-dual.patch"
MATH = ROOT / "tools/pi4-math.patch"
CHAIN = ROOT / "tools/pi4-chain.patch"
SLICE = ROOT / "tools/pi4-slice.patch"
QUEUE = ROOT / "tools/pi4-queue.patch"
VOICES = ROOT / "tools/pi4-voices.patch"


def run(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT)


def prepare(windows=False, portable=False):
    # The override must have exactly the dependency graph in Cargo.lock.
    metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1",
                              "--filter-platform", "wasm32-unknown-unknown" if portable else
                              "x86_64-pc-windows-gnu" if windows else TARGET))
    packages = []
    for name in ("fm1-isa", "fm1-core", "fm1-soc"):
        pkg, = [p for p in metadata["packages"] if p["name"] == name]
        if pkg["source"] != f"git+{GIT}?rev={REV}#{REV}":
            raise RuntimeError(f"{name} changed. Review the emulator patches against the new revision.")
        packages.append(pkg)
    files = (SYNC, QUEUE, VOICES) if windows or portable else (
        PATCH, SYNC, DSP, PARALLEL, DUAL, MATH, CHAIN, SLICE, QUEUE, VOICES)
    if portable:
        files += (ROOT / "tools/portable-interpreter.patch",)
    patches = [p.read_bytes().replace(b"\r\n", b"\n") for p in files]
    key = hashlib.sha256(REV.encode() + b"".join(patches) + Path(__file__).read_bytes()).hexdigest()[:16]
    prefix = "fm1-wasm-" if portable else "fm1-win-" if windows else "fm1-pi-"
    dest = ROOT / "target" / (prefix + key)
    if not dest.is_dir():
        dest.parent.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
            stage = Path(temp) / "pi"
            stage.mkdir()
            (stage / "Cargo.toml").write_text(
                # Only standalone emulator tests use this workspace patch.
                # The plugin overrides all three crates through Cargo paths.
                '[workspace]\nresolver = "2"\nmembers = ["fm1-isa", "fm1-core", "fm1-soc"]\n'
                f'[patch."{GIT}"]\nfm1-core = {{ path = "fm1-core" }}\n'
                'fm1-isa = { path = "fm1-isa" }\n', encoding="utf-8")
            for pkg in packages:
                name = pkg["name"]
                folder = stage / name
                checkout = Path(pkg["manifest_path"]).parent
                source = run("git", "-C", str(checkout), "archive", "--format=zip", REV)
                with zipfile.ZipFile(io.BytesIO(source)) as archive:
                    for item in archive.namelist():
                        if item == "build.rs" or (item.startswith("src/") and item.endswith(".rs")):
                            archive.extract(item, folder)
                dep = {"fm1-core": "fm1-isa", "fm1-soc": "fm1-core"}.get(name)
                dependency = f'{dep} = {{ git = "{GIT}", rev = "{REV}" }}' if dep else ""
                manifest = f"""[package]
name = "{name}"
version = "{pkg['version']}"
edition = "{pkg['edition']}"
license = "{pkg['license']}"
publish = false

[dependencies]
{dependency}
"""
                (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
            for source, patch in zip(files, patches):
                folder = stage / "fm1-core" if source == PATCH else stage
                # Share the scheduler, peripheral and decoder changes only.
                # Keep the pinned x86-64 code generator on Windows.
                skip = ["--exclude=*/fm1-core/src/jit.rs"] if windows or portable else []
                subprocess.run(["git", "apply", "--directory=" + folder.relative_to(ROOT).as_posix(),
                                *skip, "--whitespace=error", "-"], cwd=ROOT, input=patch, check=True)
            stage.rename(dest)
    return dest.relative_to(ROOT).as_posix()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--windows", action="store_true")
    mode.add_argument("--portable", action="store_true")
    print(prepare(**vars(parser.parse_args())))
