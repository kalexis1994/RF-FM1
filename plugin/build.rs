use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../plugin/parameters.json");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut schema: serde_json::Value =
        serde_json::from_str(include_str!("parameters.json")).unwrap();
    use serde_json::json;
    schema["pages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"panel","name":"FM-1","order":1}));
    let controls = schema["parameters"].as_array_mut().unwrap();
    for (id, name, min, max, default) in [
        ("master", "Master", 0, 1023, 900),
        ("velocity", "Key velocity", 1, 127, 100),
    ] {
        let index = controls.len();
        controls.push(json!({"index":index,"order":index,"page":"panel","id":id,"name":name,"suggested_control":"knob","kind":{"type":"integer","minimum":min,"maximum":max,"default":default,"step":1}}));
    }
    let mut trigger = |id: String, name: String| {
        let index = controls.len();
        controls.push(json!({"index":index,"order":index,"page":"panel","id":id,"name":name,"suggested_control":"button","kind":{"type":"trigger"}}));
    };
    for (i, name) in [
        "Octave -", "Octave +", "FX", "Scale", "Envelope", "LFO", "Edit", "Global", "Home", "Save",
        "Arp", "Seq", "Play", "Record",
    ]
    .iter()
    .enumerate()
    {
        trigger(format!("switch_{i}"), name.to_string());
    }
    for note in 53..=79 {
        trigger(format!("key_{note}"), format!("Key {note}"));
    }
    let encoders = [
        "Select",
        "Algorithm",
        "Knob 1",
        "Knob 2",
        "Knob 3",
        "Knob 4",
        "Presets",
    ];
    for (i, name) in encoders.iter().enumerate() {
        trigger(format!("encoder_{i}_dec"), format!("{name} -"));
        trigger(format!("encoder_{i}_inc"), format!("{name} +"));
    }
    trigger("reboot".into(), "Restart firmware".into());
    // Keep the original impulse indices stable. A controller link needs one
    // continuous destination per encoder, even though the FM-1 uses detents.
    assert_eq!(controls.len(), 70);
    for (i, name) in encoders.iter().enumerate() {
        let index = controls.len();
        controls.push(json!({
            "index":index, "order":index, "page":"panel",
            "id":format!("encoder_{i}"), "name":name, "suggested_control":"knob",
            "kind":{"type":"integer","minimum":0,"maximum":127,"default":64,"step":1}
        }));
    }
    for (id, name, max) in [
        ("boot_progress", "Firmware startup", 100u32),
        ("firmware_id", "Local firmware identifier", u32::MAX),
    ] {
        let index = controls.len();
        controls.push(json!({
            "index":index, "order":index, "page":"engine", "id":id, "name":name,
            "kind":{"type":"meter","minimum":0,"maximum":max},
            "flags":{"read_only":true},"suggested_control":"meter"
        }));
    }
    let p = &mut schema["parameters"];
    assert_eq!(p[0]["id"], "buffer_target");
    assert_eq!(p[10]["id"], "emulated_clock");
    if env::var("CARGO_PKG_NAME").unwrap() == "rf-fm1-portable" {
        p[10]["kind"]["default"] = 42.into();
    } else if env::var("CARGO_CFG_TARGET_OS").unwrap() == "linux"
        && env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64"
    {
        p[0]["kind"]["default"] = 20.into();
        p[10]["kind"]["default"] = 45.into();
    }
    let lead = p[0]["kind"]["default"].as_u64().unwrap();
    let mhz = p[10]["kind"]["default"].as_u64().unwrap();
    fs::write(
        dir.join("defaults.rs"),
        format!("const DEFAULT_LEAD:u8={lead}; const DEFAULT_MHZ:u32={mhz};"),
    )
    .unwrap();
    fs::write(
        dir.join("parameters.json"),
        serde_json::to_vec(&schema).unwrap(),
    )
    .unwrap();
}
