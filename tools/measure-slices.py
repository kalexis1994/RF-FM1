"""Measure CPU1 runner activity in a separate rf-fm1-lab build."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

ROOT = Path(__file__).resolve().parents[1]

# Collect per-PC counts on the render thread. Only the lab exits after
# the score. Never put this allocation or logging into the audio plugin.
COUNTERS = """
        #[derive(Default)]
        struct SliceCounts(std::collections::BTreeMap<(u8, u32, u32), (u64, u64)>);
        impl Drop for SliceCounts {
            fn drop(&mut self) {
                for ((kind, mode, pc), (visits, total)) in &self.0 {
                    eprintln!("counts {kind} {mode} {pc} {visits} {total}");
                }
            }
        }
        thread_local! {
            static COUNTS: std::cell::RefCell<SliceCounts> = Default::default();
        }
        macro_rules! count_slice {
            ($careful:expr, $kind:expr, $pc:expr, $num:expr) => {
                if self.stop_checks {
                    COUNTS.with(|counts| {
                        let mut counts = counts.borrow_mut();
                        let mode = ((STRETCH as u32) << 1) | $careful as u32;
                        let entry = counts.0.entry(($kind, mode, $pc)).or_default();
                        entry.0 += 1;
                        entry.1 += $num as u64;
                    });
                }
            }
        }
"""

NATIVE = """count_slice!(careful, 1, entry, k);
                        if k == 0 && cap < insns {
                            let ops = &self.bops[start as usize..(start + len) as usize];
                            let kind = if !compiled_whole { 2 }
                                else if !(0x0200_0000..0x0400_0000).contains(&entry) { 3 }
                                else if ops.iter().any(|o| o.glue || o.careful || o.pair_head
                                    || matches!(o.fast, Fast::Swap { .. })) { 4 }
                                else { 5 };
                            count_slice!(careful, kind, entry, cap);
                        }
                        """


def prepare(source):
    """Copy just the Cargo overrides into an isolated diagnostic tree."""
    source = source.resolve()
    if source.parent != (ROOT / 'target').resolve() or not source.name.startswith('fm1-pi-'):
        raise ValueError('Use the tree printed by tools/prepare-pi-jit.py')
    key = hashlib.sha256(source.name.encode() + Path(__file__).read_bytes()).hexdigest()[:16]
    dest = source.parent / ('slice-counts-' + key)
    if not dest.exists():
        with tempfile.TemporaryDirectory(dir=source.parent) as tmp:
            stage = Path(tmp) / 'counts'
            for name in ('fm1-isa', 'fm1-core', 'fm1-soc'):
                shutil.copytree(source / name, stage / name)
            shutil.copyfile(source / 'Cargo.toml', stage / 'Cargo.toml')
            path = stage / 'fm1-core/src/lib.rs'
            code = path.read_text(encoding='utf-8')
            for marker, addition in [
                ('        let mut n = 0u32;\n        // pair', COUNTERS),
                ('''if self.profile { self.jit_entries += 1; self.jit_insns += k as u64; }
                        if k > 0 {
                            n += k;
                            if open {
                                bound = n + self.stop_rest;''', NATIVE),
                ('if !(careful || op.careful) {', 'count_slice!(careful, if op.careful { 7 } else { 6 }, pc, 1);\n                '),
            ]:
                if code.count(marker) != 1:
                    raise ValueError('Runner changed. Check the instrumentation point for ' + marker[:50])
                code = code.replace(marker, addition + marker)
            path.write_bytes(code.encode('utf-8'))
            stage.rename(dest)
    print(dest.relative_to(ROOT).as_posix())


def summarize(path):
    visits, totals, interpreted = Counter(), Counter(), Counter()
    for line in path.read_text(encoding='utf-8-sig').splitlines():
        if line.startswith('counts '):
            kind, mode, pc, n, total = map(int, line.split()[1:])
            visits[kind] += n
            totals[kind] += total
            if kind in (6, 7):
                interpreted[hex(pc)] += n
    if not visits[1]:
        raise ValueError(f'No CPU1 counters in {path}')
    print(json.dumps(dict(
        file=path.name, native_instructions=totals[1],
        interpreted_ops=visits[6] + visits[7],
        short_fallbacks=dict(partial=visits[2], ram=visits[3],
                             paired_or_careful_flash=visits[4], plain_flash=visits[5]),
        most_interpreted=interpreted.most_common(5),
    )))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--prepare', type=Path, help='Prepared Pi tree to copy and instrument')
    action.add_argument('--summary', nargs='+', type=Path, help='Lab stderr logs')
    args = parser.parse_args()
    if args.prepare:
        prepare(args.prepare)
    else:
        for log in args.summary:
            summarize(log)
