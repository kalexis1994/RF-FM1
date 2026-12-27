//! Boot each verified local firmware through RackForge without audio devices.
use rackforge_core::{LoadedPlugin, PluginPackage};
use rackforge_plugin_api::abi::MidiEventV1;
use rackforge_resource_api::{BindSelectionRequest, ResourceEntryKind};
use rackforge_resource_host::NativeResourceBrowser;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let package = PluginPackage::open(PathBuf::from(args.next().unwrap()))?;
    let library = PathBuf::from(args.next().unwrap());
    let browser =
        NativeResourceBrowser::new_persistent([], library.join("state/resource-grants.json"))?;
    // SAFETY: the package is the local release build prepared by this repo.
    let plugin = unsafe {
        LoadedPlugin::load(
            &package,
            None,
            &BTreeMap::new(),
            Some(&PathBuf::from("target/install-probe/data")),
        )
    }?;
    assert!(
        plugin
            .validate_resource_file("firmware", "Cargo.toml")
            .is_err()
    );
    let id = "org.rackforge.rffm1";
    let mut factory = plugin.create_instance()?;
    assert_eq!(factory.get_parameter(78)?, 0.);
    for file in args.map(PathBuf::from) {
        println!("Checking {}", file.display());
        plugin.validate_resource_file("firmware", &file)?;
        let mut instance = plugin.create_instance_with_resource_overrides(&BTreeMap::from([(
            "firmware".to_owned(),
            file.clone(),
        )]))?;
        assert!(instance.get_parameter(78)? > 1.);
        assert_eq!(factory.get_parameter(78)?, 0.);
        let panel = instance.panel_reader().unwrap();
        instance.activate(48000., 480, 0, 2)?;
        instance.load_preset("felucca")?;
        // X0X starts with an empty 909 pattern in the emulator.
        let drums = file.file_name().is_some_and(|f| f == "x0x-1.3.1.fwsc");
        if drums {
            rackforge_core::set_plugin_parameter(&plugin, &mut instance, 0, 36.)?;
        }
        let start = Instant::now();
        let mut output = [0f32; 960];
        let mut screen = false;
        let mut ready = false;
        let mut progress = 0.;
        while start.elapsed() < Duration::from_secs(35) {
            instance.process_interleaved(&[], &mut output, 480, 0, 2, &[], &[])?;
            let state = instance.get_parameter(7)?;
            let next = instance.get_parameter(77)?;
            assert!(next >= progress && next <= 100.);
            progress = next;
            if state == 2. {
                break;
            }
            if state == 1. && progress == 100. {
                ready = true;
            }
            if panel.read().is_some() {
                screen = true;
            }
            if ready && screen {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let elapsed = start.elapsed();
        let startup_gaps = instance.get_parameter(3)?;
        // The ready block already consumed 10 ms of buffered audio.
        std::thread::sleep(Duration::from_millis(10));
        let mut peak = 0f32;
        let mut background = 0f32;
        for i in 0..68 {
            let event = MidiEventV1 {
                frame: 0,
                length: 3,
                data: [
                    if i == 10 { 0x90 } else { 0x80 },
                    60,
                    if i == 10 { 100 } else { 0 },
                ],
            };
            let midi = if i == 10 || i == 43 {
                std::slice::from_ref(&event)
            } else {
                &[]
            };
            instance.process_interleaved(&[], &mut output, 480, 0, 2, midi, &[])?;
            let level = output.iter().copied().map(f32::abs).fold(0., f32::max);
            if i < 10 {
                background = background.max(level)
            } else {
                peak = peak.max(level)
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // A drum machine may only produce audio when its sequencer runs.
        let mut transport = String::new();
        if drums {
            let mut play_peak = 0f32;
            for i in 0..130 {
                if matches!(i, 0 | 18 | 55 | 73) {
                    rackforge_core::set_plugin_parameter(
                        &plugin,
                        &mut instance,
                        if i < 55 { 28 } else { 26 },
                        if i == 0 || i == 55 { 1. } else { 0. },
                    )?;
                }
                instance.process_interleaved(&[], &mut output, 480, 0, 2, &[], &[])?;
                play_peak = output
                    .iter()
                    .copied()
                    .map(f32::abs)
                    .fold(play_peak, f32::max);
                std::thread::sleep(Duration::from_millis(10));
            }
            transport = format!(" · step 1 + PLAY peak {play_peak:.4}");
        }
        assert_ne!(instance.get_parameter(7)?, 2.);
        assert_eq!(instance.get_parameter(8)?, 0.);
        let playback_gaps = instance.get_parameter(3)? - startup_gaps;
        instance.deactivate()?;
        if !ready || !screen {
            return Err(format!("Startup failed at {progress}%").into());
        }
        let selected = browser.register_native_selection(&file)?;
        let grant = browser.bind_selection(
            &BindSelectionRequest {
                plugin_id: id.into(),
                resource_id: "firmware".into(),
                selection_id: selected.selection_id,
            },
            ResourceEntryKind::File,
        )?;
        assert_eq!(
            browser.resolve_granted_file(id, &grant.grant_id, None)?,
            file.canonicalize()?
        );
        println!(
            "READY {} in {:.2}s · baseline {background:.4} · C4 peak {peak:.4}{transport} · startup gaps {startup_gaps} · playback gaps {playback_gaps}",
            grant.display_name,
            elapsed.as_secs_f64()
        );
    }
    Ok(())
}
