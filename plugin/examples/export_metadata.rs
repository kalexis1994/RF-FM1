//! Export the native ABI's metadata for offline package inspection on Windows.
#[path = "../src/metadata.rs"]
mod metadata;

use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    let output = PathBuf::from(env::args_os().nth(1).expect("missing metadata directory"));
    fs::create_dir_all(&output)?;
    fs::write(output.join("runtime.json"), metadata::DESCRIPTION)?;
    fs::write(output.join("parameters.json"), metadata::SCHEMA)?;
    fs::write(output.join("presets.json"), metadata::CATALOG)
}
