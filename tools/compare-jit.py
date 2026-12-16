"""Compare two rf-fm1-lab executables with identical inputs on the Pi."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile


def run(binary, image, output, mhz, score):
    args = [binary.resolve(), image, output, "128", "1", "jit", str(mhz)]
    if score == "chords":
        args.append(score)
    result = subprocess.run(args, check=True, text=True, stdout=subprocess.PIPE)
    fields = dict(re.findall(r"(\w+)=(\S+)", result.stdout))
    return {
        "sha256": hashlib.sha256(output.read_bytes()).hexdigest(),
        "cpu0": int(fields["render_cpu0_insns"]),
        "cpu1": int(fields["render_cpu1_insns"]),
        "dma": int(fields["dma_misses"]),
        "max_ms": float(fields["max_ms"]),
        "p99_ms": float(fields["p99_ms"]),
        "speed": float(fields["render_speed"].removesuffix("x")),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("firmware", nargs="+", type=Path)
    parser.add_argument("--mhz", type=int, default=45)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--score", choices=("notes", "chords"), default="notes")
    args = parser.parse_args()
    if args.repeat < 1 or not 40 <= args.mhz <= 240:
        parser.error("Invalid repeat count or clock")
    for i in range(args.repeat):
        for image in args.firmware:
            with tempfile.TemporaryDirectory() as tmp:
                runs = {}
                order = ["reference", "candidate"]
                if i % 2:
                    order.reverse()
                for key in order:
                    runs[key] = run(getattr(args, key), image, Path(tmp) / f"{key}.wav", args.mhz, args.score)
                ref, new = runs["reference"], runs["candidate"]
                same = all(ref[k] == new[k] for k in ("sha256", "cpu0", "cpu1", "dma"))
                print(json.dumps(dict(file=image.name, score=args.score, mhz=args.mhz, trial=i + 1, match=same,
                                      speedup=round(new["speed"] / ref["speed"], 3), **runs)),
                      flush=True)
                if not same:
                    raise SystemExit(f"Different output or machine counters for {image.name}")


if __name__ == "__main__":
    main()
