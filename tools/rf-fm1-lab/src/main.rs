use anyhow::{Context, Result, ensure};
use rf_fm1_engine::{Engine, Frame, MAX_PACKAGE_BYTES, RATE};
use sha2::{Digest, Sha256};
use std::{env, fs::File, io::Read, path::PathBuf, time::Instant};

const USAGE: &str = "rf-fm1-lab PACKAGE.fwsc OUTPUT.wav [block=128] [channel=1, 0=silent input] [jit|interpreter] [mhz=240] [notes|chords]";

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!((2..=7).contains(&args.len()), USAGE);
    let arg = |i: usize| args.get(i).and_then(|s| s.to_str());
    let block: usize = arg(2).unwrap_or("128").parse()?;
    let channel: u8 = arg(3).unwrap_or("1").parse()?;
    let mode = arg(4).unwrap_or("jit");
    ensure!(
        (16..=4096).contains(&block) && channel <= 16 && matches!(mode, "jit" | "interpreter"),
        USAGE
    );
    let score = arg(6).unwrap_or("notes");
    ensure!(
        score == "notes" || (score == "chords" && channel > 0),
        USAGE
    );
    let output = PathBuf::from(&args[1]);
    ensure!(!output.try_exists()?, "output exists, choose a new path");
    let mut package = Vec::new();
    File::open(&args[0])?
        .take(MAX_PACKAGE_BYTES as u64 + 1)
        .read_to_end(&mut package)?;
    let start = Instant::now();
    let mhz = arg(5).unwrap_or("240").parse()?;
    let mut engine = Engine::boot_at(&package, mode == "jit", mhz)?;
    engine.render(&mut vec![[0; 2]; 2 * RATE])?;
    let warmup = start.elapsed();
    let before = engine.instruction_counts();

    // One deterministic MIDI score, independent of render block boundaries.
    if score == "chords" {
        // Identical attacks and releases even if a render falls behind.
        for i in 0..16 {
            let at = 100 + i * 240;
            let root = 48 + (i % 12) as u8;
            for offset in [0, 4, 7, 12] {
                engine.schedule_note(at, channel, root + offset, 100)?;
                engine.schedule_note(at + 229, channel, root + offset, 0)?;
            }
        }
    } else if channel > 0 {
        for (i, note) in [60, 64, 67, 72, 67, 64, 60].into_iter().enumerate() {
            let at = 100 + i as u32 * 500;
            engine.schedule_note(at, channel, note, 100)?;
            engine.schedule_note(at + 340, channel, note, 0)?;
        }
    }
    let mut pcm = vec![[0; 2]; 4 * RATE];
    let mut costs = Vec::with_capacity(pcm.len() / block);
    let start = Instant::now();
    for chunk in pcm.chunks_mut(block) {
        let t = Instant::now();
        engine.render(chunk)?;
        if chunk.len() == block {
            costs.push(t.elapsed().as_secs_f64() * 1e3);
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    let [cpu0, cpu1] = engine.instruction_counts();
    println!(
        "render_cpu0_insns={} render_cpu1_insns={}",
        cpu0.saturating_sub(before[0]),
        cpu1.saturating_sub(before[1])
    );
    let budget = 1000.0 * block as f64 / RATE as f64;
    costs.sort_unstable_by(f64::total_cmp);
    let late = costs.iter().filter(|&&ms| ms > budget).count();
    let p99 = costs[(costs.len() * 99).div_ceil(100) - 1];
    println!(
        "firmware={} sha256={:x}",
        engine.identity(),
        Sha256::digest(&package)
    );
    println!(
        "mode={mode} channel={channel} boot_plus_2s_ms={:.1} render_speed={:.2}x",
        warmup.as_secs_f64() * 1e3,
        4.0 / elapsed
    );
    println!(
        "block={block} budget_ms={budget:.3} p99_ms={p99:.3} max_ms={:.3} over_budget={late}/{}",
        costs.last().unwrap(),
        costs.len()
    );
    println!("clock_mhz={mhz} dma_misses={}", engine.starved_halves());
    let screen = engine.display_rgb565();
    println!(
        "lcd_pixels={} nonuniform={}",
        screen.len(),
        screen.windows(2).any(|p| p[0] != p[1])
    );
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let file = File::create_new(&output).context("cannot create output WAV")?;
    let mut writer = hound::WavWriter::new(std::io::BufWriter::new(file), spec)?;
    let mut hash = Sha256::new();
    for &sample in pcm.iter().flatten() {
        hash.update(sample.to_le_bytes());
        writer.write_sample(sample)?;
    }
    writer.finalize()?;
    println!("peak={} pcm_sha256={:x}", peak(&pcm), hash.finalize());
    Ok(())
}

fn peak(pcm: &[Frame]) -> u16 {
    pcm.iter()
        .flatten()
        .map(|s| s.unsigned_abs())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn peak_handles_negative_full_scale() {
        assert_eq!(peak(&[[i16::MIN, 200], [30, 0]]), 32768);
    }
}
