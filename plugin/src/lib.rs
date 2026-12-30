//! Native RackForge ABI. All handles and buffers live on the side that allocated
//! them. The host serializes calls for one instance, including its destruction.
mod panel;
mod stream;
use rackforge_plugin_api::abi::*;
use sha2::{Digest, Sha256};
use std::{ffi::c_void, fs::File, io::Read, slice, sync::Arc};
use stream::{Stream, Warmup};

mod metadata;
use metadata::{CATALOG, DESCRIPTION, SCHEMA};
include!(concat!(env!("OUT_DIR"), "/defaults.rs"));
const CORALFLOWER_SHA: &str = "73aa165f10e0340b53fe6d8b5b656b6e68ade46610bf0ef86aaabf9e91e594e1";
const JIANT_SHA: &str = "3279e2b3782a4b7176ebd0dc676bfb774b5fcedb3b2f90b0b756318e31bf472e";
const FIRMWARE_SHA: &str = "c4d82ec1a7f9fc2bfac3becaae0c871144d9143a7b79659bfce7fd8e7e95688f";

macro_rules! metadata {
    ($func:ident,$data:expr) => {
        unsafe extern "C" fn $func(dst: *mut u8, n: usize) -> usize {
            // SAFETY: ABI metadata callbacks receive a writable buffer or a size query.
            unsafe { copy_to_host_buffer($data, dst, n) }
        }
    };
}
metadata!(descriptor, DESCRIPTION);
metadata!(schema, SCHEMA);
metadata!(catalog, CATALOG);

struct Instance {
    fw: Arc<[u8]>,
    firmware_id: u32,
    two_blocks: bool,
    warmup: Warmup,
    stream: Option<Stream>,
    master: u16,
    velocity: u8,
    encoder_positions: [u8; 7],
    sink: Option<panel::Sink>,
    lead: u8,
    mhz: u32,
    max: u32,
}

fn resource_path(host: &HostApiV1, id: &[u8]) -> Option<String> {
    let get = host.get_resource_path?;
    // SAFETY: host context and resource callback remain valid throughout create.
    let mut buf = vec![0; 32768];
    let size = unsafe {
        get(
            host.context,
            id.as_ptr(),
            id.len(),
            buf.as_mut_ptr(),
            buf.len(),
        )
    };
    if size == 0 || size > buf.len() {
        return None;
    }
    buf.truncate(size);
    String::from_utf8(buf).ok()
}

fn read_package(path: &str) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || !(1..=rf_fm1_engine::MAX_PACKAGE_BYTES as u64).contains(&meta.len()) {
        return None;
    }
    let mut data = Vec::new();
    file.take(rf_fm1_engine::MAX_PACKAGE_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() == meta.len() as usize).then_some(data)
}

fn custom_package(path: &str) -> Option<Vec<u8>> {
    let data = read_package(path)?;
    rf_fm1_engine::accepts_firmware(&data).then_some(data)
}

/// # Safety
/// The control thread supplies two readable, borrowed UTF-8 byte slices.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rackforge_plugin_validate_resource_v1(
    id: *const u8,
    n: usize,
    path: *const u8,
    len: usize,
) -> i32 {
    if id.is_null() || n != 8 || path.is_null() || len == 0 || len > 32768 {
        return STATUS_INVALID_ARGUMENT;
    }
    // SAFETY: both inputs remain valid for the synchronous call.
    let id = unsafe { slice::from_raw_parts(id, n) };
    let path = std::str::from_utf8(unsafe { slice::from_raw_parts(path, len) });
    if id == b"firmware" && path.is_ok_and(|p| custom_package(p).is_some()) {
        STATUS_OK
    } else {
        STATUS_INVALID_ARGUMENT
    }
}

// Only exercise known builds. The 32-bit ID is for display, never for matching.
fn pi4_profile(sha: &str) -> (Warmup, u8, u32) {
    match sha {
        // CoralFlower 8.0.2 (experimental, dense chords can still underrun)
        CORALFLOWER_SHA => (Warmup::Note, 28, 54),
        // Felucca
        FIRMWARE_SHA => (Warmup::ChordAndNote, 12, 42),
        // FMini-1
        "625f315af1dcc78ee4251c1626a31b967667c4f396f1bcca454c570930979cf4" => {
            (Warmup::ChordAndNote, 16, 53)
        }
        // X0X
        "bf42d520804739ce298ebbfdb13176731851b85f95c4c451ce646bc31f91d07b" => {
            (Warmup::Drums, 14, 55)
        }
        // SLOOP
        "b0446effb840740a3aa5c386ce004e79334e4f833d48d82a9eb5edbfde92ae67" => {
            (Warmup::ChordAndNote, 22, 40)
        }
        // JIANT FM
        JIANT_SHA => (Warmup::ChordAndNote, 32, 40),
        // Skiff
        "a1823a4dc42b130fb7b29272fc093610a21dca7dead790c1bfa387c8852a1d8e" => {
            (Warmup::ChordAndNote, 22, 52)
        }
        // FRASIL
        "957e9ee83e6293a7b2f85809350ab625db9e69e7602c0eb921c5436a18f05703" => {
            (Warmup::ChordAndNote, 26, 78)
        }
        // AMB-1
        "e914a867ca9a817830cfb364d375ec5870a0edb68b542570840e8a327fe022c9" => {
            (Warmup::None, 18, 90)
        }
        // Mutable Dreams
        "732081bd3a85aa4b631b1706f66cb60832e943bfd8c305108fc7dee1d077dab2" => {
            (Warmup::ChordAndNote, 28, 69)
        }
        _ => (Warmup::None, DEFAULT_LEAD, DEFAULT_MHZ),
    }
}

fn profile(sha: &str, pi: bool) -> (Warmup, u8, u32) {
    if pi && cfg!(feature = "pi4-jit") {
        return pi4_profile(sha);
    }
    match sha {
        // Keep the audio sample rate and pitch under firmware control.
        // Windows presets for these builds reduce the virtual CPU workload.
        // CoralFlower also needs room for two 480-frame callbacks at 48 kHz.
        JIANT_SHA if cfg!(windows) && !pi => (Warmup::None, 16, 90),
        CORALFLOWER_SHA if cfg!(windows) && !pi => (Warmup::None, 20, 90),
        FIRMWARE_SHA if pi => (Warmup::ChordAndNote, 18, 42),
        FIRMWARE_SHA => (Warmup::Chord, DEFAULT_LEAD, DEFAULT_MHZ),
        // FMini-1 2.6.0
        "625f315af1dcc78ee4251c1626a31b967667c4f396f1bcca454c570930979cf4" if pi => {
            (Warmup::ChordAndNote, 40, 53)
        }
        // X0X 1.3.1
        "bf42d520804739ce298ebbfdb13176731851b85f95c4c451ce646bc31f91d07b" if pi => {
            (Warmup::Drums, 20, 55)
        }
        _ => (Warmup::None, DEFAULT_LEAD, DEFAULT_MHZ),
    }
}

fn firmware(host: &HostApiV1) -> Option<(Arc<[u8]>, u32, String)> {
    // A damaged private copy must never prevent the user from opening PLAY.
    let local = resource_path(host, b"firmware");
    if let Some(bytes) = local.as_deref().and_then(custom_package) {
        let digest = Sha256::digest(&bytes);
        let id = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]).max(2);
        return Some((bytes.into(), id, format!("{digest:x}")));
    }
    let data = read_package(&resource_path(host, b"felucca")?)?;
    (format!("{:x}", Sha256::digest(&data)) == FIRMWARE_SHA)
        .then(|| (data.into(), u32::from(local.is_some()), FIRMWARE_SHA.into()))
}

unsafe extern "C" fn create(host: *const HostApiV1) -> *mut c_void {
    let Some((fw, firmware_id, sha)) = unsafe { host.as_ref() }.and_then(firmware) else {
        return std::ptr::null_mut();
    };
    let (warmup, lead, mhz) = profile(
        &sha,
        cfg!(all(target_os = "linux", target_arch = "aarch64")),
    );
    Box::into_raw(Box::new(Instance {
        warmup,
        fw,
        firmware_id,
        two_blocks: cfg!(windows) && matches!(sha.as_str(), JIANT_SHA | CORALFLOWER_SHA),
        stream: None,
        master: 900,
        velocity: 100,
        encoder_positions: [64; 7],
        sink: None,
        lead,
        mhz,
        max: 0,
    }))
    .cast()
}
unsafe extern "C" fn destroy(p: *mut c_void) {
    if !p.is_null() {
        // SAFETY: ownership is returned exactly once after processing ends.
        drop(unsafe { Box::from_raw(p.cast::<Instance>()) });
    }
}
macro_rules! instance {
    ($ptr:expr) => {{
        // SAFETY: caller holds the exclusive ABI handle returned by create.
        let Some(instance) = (unsafe { $ptr.cast::<Instance>().as_mut() }) else {
            return STATUS_INVALID_ARGUMENT;
        };
        instance
    }};
}
unsafe extern "C" fn activate(
    p: *mut c_void,
    rate: f64,
    max: u32,
    inputs: u32,
    outputs: u32,
) -> i32 {
    let v = instance!(p);
    if inputs != 0
        || outputs != 2
        || max == 0
        || rate.fract() != 0.
        || !(22050.0..=192000.0).contains(&rate)
    {
        return STATUS_INVALID_ARGUMENT;
    }
    let Ok(stream) = Stream::start(
        v.fw.clone(),
        v.warmup,
        rate as u32,
        v.lead,
        v.mhz,
        v.master,
        v.sink,
    ) else {
        return STATUS_INTERNAL_ERROR;
    };
    v.stream = Some(stream);
    v.max = max;
    STATUS_OK
}
unsafe extern "C" fn deactivate(p: *mut c_void) -> i32 {
    instance!(p).stream = None;
    STATUS_OK
}
unsafe extern "C" fn reset(p: *mut c_void) -> i32 {
    if let Some(stream) = &mut instance!(p).stream {
        stream.reset();
    }
    STATUS_OK
}
unsafe extern "C" fn set(p: *mut c_void, index: u32, value: f64) -> i32 {
    apply(instance!(p), index, value, 0)
}
fn apply(v: &mut Instance, index: u32, value: f64, frame: u32) -> i32 {
    if (70..=76).contains(&index) {
        if !(0.0..=127.).contains(&value) || value.fract() != 0. {
            return STATUS_INVALID_ARGUMENT;
        }
        let encoder = index - 70;
        let previous = &mut v.encoder_positions[encoder as usize];
        let next = value as u8;
        // One bounded queue entry per controller event, even on a full CC sweep.
        // Reuse the panel's decrement/increment pair with a detent count.
        if next != *previous {
            let direction = 55 + 2 * encoder + u32::from(next > *previous);
            let count = u16::from(next.abs_diff(*previous));
            if let Some(s) = &mut v.stream
                && !s.control(direction, count, v.velocity, frame)
            {
                return STATUS_INTERNAL_ERROR;
            }
            *previous = next;
        }
        return STATUS_OK;
    }
    if (12..=69).contains(&index) {
        let valid = match index {
            12 => (0.0..=1023.).contains(&value),
            13 => (1.0..=127.).contains(&value),
            _ => value == 0. || value == 1.,
        };
        if !valid || value.fract() != 0. {
            return STATUS_INVALID_ARGUMENT;
        }
        if index == 13 {
            v.velocity = value as u8;
            return STATUS_OK;
        }
        if index == 12 {
            v.master = value as u16;
        }
        if index >= 55 && value == 0. {
            return STATUS_OK;
        }
        if let Some(s) = &mut v.stream {
            if index == 69 {
                s.reset();
            } else if !s.control(index, value as u16, v.velocity, frame) {
                return STATUS_INTERNAL_ERROR;
            }
        }
        return STATUS_OK;
    }
    if index == 10 {
        if !(40.0..=240.0).contains(&value) || value.fract() != 0. {
            return STATUS_INVALID_ARGUMENT;
        }
        if v.mhz != value as u32 {
            v.mhz = value as u32;
            if let Some(s) = &mut v.stream {
                s.change_clock(v.mhz);
            }
        }
        return STATUS_OK;
    }
    if index != 0 {
        return STATUS_UNKNOWN_PARAMETER;
    }
    if !(6.0..=48.0).contains(&value) || value.fract() != 0. {
        return STATUS_INVALID_ARGUMENT;
    }
    v.lead = value as u8;
    STATUS_OK
}
unsafe extern "C" fn get(p: *mut c_void, index: u32, out: *mut f64) -> i32 {
    let v = instance!(p);
    let Some(out) = (unsafe { out.as_mut() }) else {
        return STATUS_INVALID_ARGUMENT;
    };
    *out = match index {
        0 => v.lead as f64,
        10 => v.mhz as f64,
        12 => v.master as f64,
        13 => v.velocity as f64,
        14..=69 => 0.,
        70..=76 => v.encoder_positions[(index - 70) as usize] as f64,
        78 => v.firmware_id as f64,
        1..=9 | 11 | 77 => v.stream.as_ref().map_or(0., |s| s.meter(index)),
        _ => return STATUS_UNKNOWN_PARAMETER,
    };
    STATUS_OK
}
unsafe extern "C" fn save(p: *mut c_void, dst: *mut u8, n: usize) -> usize {
    let Some(v) = (unsafe { p.cast::<Instance>().as_ref() }) else {
        return 0;
    };
    let [lo, hi] = v.master.to_le_bytes();
    unsafe { copy_to_host_buffer(&[3, v.lead, v.mhz as u8, lo, hi, v.velocity], dst, n) }
}
unsafe extern "C" fn load(p: *mut c_void, src: *const u8, n: usize) -> i32 {
    if p.is_null() || src.is_null() || !matches!(n, 2 | 3 | 6) {
        return STATUS_INVALID_ARGUMENT;
    }
    let state = unsafe { slice::from_raw_parts(src, n) };
    let (lead, clock, master, velocity) = match *state {
        [1, lead] => (lead, DEFAULT_MHZ as u8, 900, 100),
        [2, lead, clock] => (lead, clock, 900, 100),
        [3, lead, clock, lo, hi, velocity] => (lead, clock, u16::from_le_bytes([lo, hi]), velocity),
        _ => return STATUS_INVALID_ARGUMENT,
    };
    if !(6..=48).contains(&lead) || master > 1023 || !(1..=127).contains(&velocity) {
        return STATUS_INVALID_ARGUMENT;
    }
    for (index, value) in [
        (10, clock as f64),
        (0, lead as f64),
        (13, velocity as f64),
        (12, master as f64),
    ] {
        let status = unsafe { set(p, index, value) };
        if status != STATUS_OK {
            return status;
        }
    }
    STATUS_OK
}
unsafe extern "C" fn preset(p: *mut c_void, src: *const u8, n: usize) -> i32 {
    if p.is_null()
        || src.is_null()
        || n != 7
        || unsafe { slice::from_raw_parts(src, n) } != b"felucca"
    {
        return STATUS_INVALID_ARGUMENT;
    }
    STATUS_OK
}
unsafe extern "C" fn process(p: *mut c_void, b: *const ProcessBlockV1) -> i32 {
    let v = instance!(p);
    if v.stream.is_none() {
        return STATUS_INVALID_STATE;
    }
    if b.is_null() || unsafe { (*b).struct_size } < PROCESS_BLOCK_V1_1_SIZE {
        return STATUS_INVALID_ARGUMENT;
    }
    // SAFETY: current desktop supplies the full block and disjoint event and audio slices.
    let b = unsafe { &*b };
    if b.frames == 0
        || b.frames > v.max
        || b.frames > 32768
        || b.output_channels != 2
        || b.output_interleaved.is_null()
        || b.midi_event_count > 4096
        || b.parameter_event_count > 4096
        || (b.parameter_event_count != 0 && b.parameter_events.is_null())
    {
        return STATUS_INVALID_ARGUMENT;
    }
    let events = if b.midi_event_count == 0 {
        &[][..]
    } else if b.midi_events.is_null() {
        return STATUS_INVALID_ARGUMENT;
    } else {
        unsafe { slice::from_raw_parts(b.midi_events, b.midi_event_count as usize) }
    };
    let out = unsafe {
        slice::from_raw_parts_mut(b.output_interleaved.cast::<[f32; 2]>(), b.frames as usize)
    };
    if events.iter().any(|e| e.frame >= b.frames) {
        out.fill([0.; 2]);
        return STATUS_INVALID_ARGUMENT;
    }
    // MIDI Learn and sequencer automation arrive through the process block.
    // Clock and lead take effect at block boundaries, contacts on the timeline.
    if b.parameter_event_count != 0 {
        let parameters =
            unsafe { slice::from_raw_parts(b.parameter_events, b.parameter_event_count as usize) };
        for event in parameters {
            if event.frame >= b.frames {
                out.fill([0.; 2]);
                return STATUS_INVALID_ARGUMENT;
            }
            let status = apply(v, event.parameter_index, event.value, event.frame);
            if status != STATUS_OK {
                out.fill([0.; 2]);
                return status;
            }
        }
    }
    if let Some(s) = &mut v.stream {
        s.process(out, events, v.lead, v.two_blocks);
    }
    STATUS_OK
}
/// # Safety
/// Called by the native loader with a live instance before activate.
/// The host must keep context and publish valid until destroy returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rackforge_plugin_connect_panel_v1(
    p: *mut c_void,
    context: *mut c_void,
    publish: PublishPanelFnV1,
) {
    if let Some(v) = unsafe { p.cast::<Instance>().as_mut() } {
        v.sink = Some(panel::Sink { context, publish });
    }
}

static API: PluginApiV1 = PluginApiV1 {
    struct_size: size_of::<PluginApiV1>() as u32,
    api_version: ABI_VERSION,
    runtime_descriptor_json: descriptor,
    parameter_schema_json: schema,
    preset_catalog_json: catalog,
    create,
    destroy,
    activate,
    deactivate,
    reset,
    set_parameter: set,
    get_parameter: get,
    save_state: save,
    load_state: load,
    load_preset: preset,
    process,
};
#[unsafe(no_mangle)]
pub extern "C" fn rackforge_plugin_entry_v1() -> *const PluginApiV1 {
    &API
}

#[cfg(test)]
mod tests {
    use super::*;
    use rackforge_plugin_api::{ParameterSchema, PluginManifest, PresetCatalog, RuntimeDescriptor};
    #[test]
    fn only_measured_builds_receive_pi_profiles() {
        let catalog: serde_json::Value =
            serde_json::from_str(include_str!("../../package/web/community.json")).unwrap();
        let fallback = (Warmup::None, DEFAULT_LEAD, DEFAULT_MHZ);
        let mut matched = 0;
        for entry in catalog["firmwares"].as_array().unwrap() {
            let sha = entry["sha256"].as_str().unwrap();
            let expected = match entry["name"].as_str().unwrap() {
                "Felucca" => (Warmup::ChordAndNote, 12, 42),
                "FMini-1" => (Warmup::ChordAndNote, 16, 53),
                "X0X" => (Warmup::Drums, 14, 55),
                "SLOOP" => (Warmup::ChordAndNote, 22, 40),
                "JIANT FM" => (Warmup::ChordAndNote, 32, 40),
                "Skiff" => (Warmup::ChordAndNote, 22, 52),
                "FRASIL" => (Warmup::ChordAndNote, 26, 78),
                "AMB-1" => (Warmup::None, 18, 90),
                "CoralFlower" => (Warmup::Note, 28, 54),
                "Mutable Dreams" => (Warmup::ChordAndNote, 28, 69),
                _ => fallback,
            };
            if expected != fallback {
                matched += 1;
            }
            assert_eq!(pi4_profile(sha), expected);
            let upstream = match entry["name"].as_str().unwrap() {
                "Felucca" => (Warmup::ChordAndNote, 18, 42),
                "FMini-1" => (Warmup::ChordAndNote, 40, 53),
                "X0X" => (Warmup::Drums, 20, 55),
                _ => fallback,
            };
            assert_eq!(
                profile(sha, true),
                if cfg!(feature = "pi4-jit") {
                    expected
                } else {
                    upstream
                }
            );
            let desktop = match entry["name"].as_str().unwrap() {
                "Felucca" => (Warmup::Chord, DEFAULT_LEAD, DEFAULT_MHZ),
                "JIANT FM" if cfg!(windows) => (Warmup::None, 16, 90),
                "CoralFlower" if cfg!(windows) => (Warmup::None, 20, 90),
                _ => fallback,
            };
            assert_eq!(profile(sha, false), desktop);
            let same_display_id = format!("{}{}", &sha[..8], "0".repeat(56));
            assert_eq!(pi4_profile(&same_display_id), fallback);
            assert_eq!(profile(&same_display_id, false), fallback);
        }
        assert_eq!(matched, 10);
    }

    #[test]
    fn metadata_matches_rackforge() {
        let manifest: PluginManifest =
            toml::from_str(include_str!("../../package/rackforge-plugin.toml")).unwrap();
        manifest.validate().unwrap();
        assert_eq!(
            pack_version(manifest.api.major, manifest.api.minor),
            API.api_version
        );
        serde_json::from_slice::<RuntimeDescriptor>(DESCRIPTION)
            .unwrap()
            .validate_against(&manifest)
            .unwrap();
        serde_json::from_slice::<ParameterSchema>(SCHEMA)
            .unwrap()
            .validate()
            .unwrap();
        serde_json::from_slice::<PresetCatalog>(CATALOG)
            .unwrap()
            .validate()
            .unwrap();
    }

    #[test]
    fn settings_roundtrip_and_migrate_without_partial_changes() {
        let mut instance = Instance {
            fw: Arc::from([]),
            firmware_id: 0,
            two_blocks: false,
            warmup: Warmup::Chord,
            stream: None,
            master: 700,
            velocity: 88,
            encoder_positions: [64; 7],
            sink: None,
            lead: 14,
            mhz: 45,
            max: 0,
        };
        let p = (&raw mut instance).cast();
        let mut state = [0u8; 6];
        // SAFETY: the test owns the live handle and all ABI buffers.
        unsafe {
            assert_eq!(save(p, state.as_mut_ptr(), state.len()), 6);
            assert_eq!(state, [3, 14, 45, 188, 2, 88]);
            assert_eq!(load(p, [1, 16].as_ptr(), 2), STATUS_OK);
            assert_eq!((instance.lead, instance.mhz), (16, DEFAULT_MHZ));
            for invalid in [[2, 15, 39], [2, 5, 60], [2, 10, 241], [1, 10, 50]] {
                assert_eq!(load(p, invalid.as_ptr(), 3), STATUS_INVALID_ARGUMENT);
                assert_eq!((instance.lead, instance.mhz), (16, DEFAULT_MHZ));
            }
            assert_eq!(load(p, state.as_ptr(), state.len()), STATUS_OK);
            assert_eq!((instance.lead, instance.mhz), (14, 45));
            assert_eq!((instance.master, instance.velocity), (700, 88));
        }
    }
}
