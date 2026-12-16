"""Link a Cortex-A72 Linux binary with the project-local Zig toolchain."""
import subprocess
import sys
from pathlib import Path

zig = Path(__file__).resolve().parents[1] / "target/zig-tools/ziglang/zig.exe"
# Rust adds a Cortex-A53 erratum workaround that Zig does not accept.
ignored = {"-Wl,--fix-cortex-a53-843419", "-Wl,-O1"}
args = [a for a in sys.argv[1:] if a not in ignored]
for arg in args:
    if arg.startswith("@"):
        response = Path(arg[1:])
        data = response.read_bytes()
        for flag in ignored:
            data = data.replace(flag.encode(), b"")
        response.write_bytes(data)
sys.exit(subprocess.call([zig, "cc", "-target", "aarch64-linux-gnu.2.31", *args]))
