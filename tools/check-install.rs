//! Reproduce Desktop discovery in a fresh library, without opening audio or a UI.
use rackforge_core::{LoadedPlugin, PluginPackage};
use std::{collections::BTreeMap, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let package = PluginPackage::open(PathBuf::from(args.next().unwrap()))?;
    let data = PathBuf::from(args.next().unwrap());
    // SAFETY: only pass locally built RF-FM1 packages from this workspace.
    let plugin = unsafe { LoadedPlugin::load(&package, None, &BTreeMap::new(), Some(&data)) }?;
    let mut instance = plugin.create_instance()?;
    let catalog = instance.preset_catalog()?;
    assert_eq!(catalog.presets[0].id, "felucca");
    instance.load_preset("felucca")?;
    let (schema, values) = rackforge_core::plugin_parameters(&plugin, &mut instance)?;
    assert_eq!(schema.parameters.len(), 77);
    assert_eq!(values.len(), 77);
    println!(
        "Desktop discovery OK: {} {}, Felucca, {} parameters",
        package.manifest().id,
        package.manifest().version,
        values.len()
    );
    Ok(())
}
