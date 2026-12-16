//! Native integration smoke test. Run through tools/check-core.ps1.
use rackforge_core::{LoadedPlugin, PluginPackage, set_plugin_parameter};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};

fn main() {
    let root = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let package = PluginPackage::open(PathBuf::from(std::env::args_os().nth(2).unwrap())).unwrap();
    // SAFETY: the local audition tool built this DLL from this workspace.
    let plugin =
        unsafe { LoadedPlugin::load(&package, None, &BTreeMap::new(), Some(&root.join("data"))) }
            .unwrap();
    let mut instance = plugin
        .create_instance_with_resource_overrides(&BTreeMap::new())
        .unwrap();
    let panel = instance
        .panel_reader()
        .expect("panel extension unavailable");
    assert!(panel.read().is_none());
    instance.activate(48000., 480, 0, 2).unwrap();
    instance.load_preset("felucca").unwrap();
    let mut output = [0f32; 960];
    let start = Instant::now();
    while instance.get_parameter(7).unwrap() != 1. {
        assert!(start.elapsed() < Duration::from_secs(25));
        assert_ne!(instance.get_parameter(7).unwrap(), 2.);
        instance
            .process_interleaved(&[], &mut output, 480, 0, 2, &[], &[])
            .unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
    let start = Instant::now();
    let mut peak = 0f32;
    let mut tail = 0f32;
    let mut screens = std::collections::HashSet::new();
    let mut onset = 0;
    let mut stalls = Vec::new();
    let mut late = Duration::ZERO;
    for block in 0..550 {
        if block == 45 || block == 80 {
            let key = if block == 45 { 1. } else { 0. };
            set_plugin_parameter(&plugin, &mut instance, 35, key).unwrap();
        }
        if block == 365 {
            set_plugin_parameter(&plugin, &mut instance, 68, 1.).unwrap();
        }
        if block % 10 == 0 {
            let (schema, values) =
                rackforge_core::plugin_parameters(&plugin, &mut instance).unwrap();
            assert_eq!(schema.parameters.len(), 79);
            assert_eq!(values.len(), 79);
            if let Some(packet) = panel.read() {
                assert!(packet.starts_with("AQ") && packet.len() <= 174764);
                screens.insert(packet);
            }
        }
        let due = start + Duration::from_millis(block * 10);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        instance
            .process_interleaved(&[], &mut output, 480, 0, 2, &[], &[])
            .unwrap();
        late = late.max(due.elapsed());
        if instance.get_parameter(3).unwrap() > stalls.len() as f64 {
            stalls.push(block);
        }
        let level = output.iter().fold(0f32, |a, b| a.max(b.abs()));
        if (45..80).contains(&block) {
            if level >= 0.001 && onset == 0 {
                onset = block;
            }
            peak = peak.max(level);
        }
        if (335..365).contains(&block) {
            tail = tail.max(level);
        }
    }
    println!(
        "Maximum scheduling delay + callback {late:?}, first starved blocks {:?}",
        &stalls[..stalls.len().min(12)]
    );
    let gaps = instance.get_parameter(3).unwrap();
    let dma = instance.get_parameter(11).unwrap();
    let dropped = instance.get_parameter(8).unwrap();
    println!(
        "Core: {} distinct frames, key attack block {}, peak {peak:.4}, tail {tail:.5}, gaps {gaps}, DMA {dma}, dropped {dropped}",
        screens.len(),
        onset
    );
    assert!(screens.len() > 3 && peak > 0.001 && tail < 0.001);
    assert_eq!((gaps, dma, dropped), (0., 0., 0.));
    instance.deactivate().unwrap();
}
