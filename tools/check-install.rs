//! Reproduce Desktop discovery in a fresh library, without opening audio or a UI.
use rackforge_core::{LoadedPlugin, PluginPackage};
use rackforge_surface_runtime::{
    ActiveMode, Input, Menu, MenuCommand, PlayPlugin,
    small::{PlaySymbol, PluginInterface, Viewport},
};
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
    assert_eq!(schema.parameters.len(), 79);
    assert_eq!(values.len(), 79);
    let asset = |path: &str| std::fs::read_to_string(package.root().join(path)).unwrap();
    let symbol = PlaySymbol::from_svg(
        Some(&asset("branding/symbol-small.svg")),
        Some(&asset("branding/symbol-medium.svg")),
        Some(&asset("branding/symbol-large.svg")),
    )
    .expect("Invalid SMALL symbol");
    let id = package.manifest().id.to_string();
    let ui = PluginInterface::parse(&asset("metadata/small.json"), &id, &symbol)?;
    for parameter in ui.live_parameters() {
        assert!(
            schema
                .parameters
                .iter()
                .any(|p| p.id == *parameter && !p.flags.read_only)
        );
    }
    // Exercise both Home pages through the same navigation and parameter
    // commands as Desktop, using the schema read back from the installed DLL.
    for (page, title, indices) in [
        (0, "FM-1", [72, 73, 74, 75]),
        (1, "Panel", [70, 71, 76, 12]),
    ] {
        for (focus, expected) in indices.into_iter().enumerate() {
            let mut menu = Menu::default();
            menu.set_play_plugins(vec![PlayPlugin::new("one", &id, "RF-FM1")], Some("one"));
            menu.sync_active_plugin("one", &id, "RF-FM1", vec![], None);
            menu.sync_plugin_parameters(schema.clone(), values.iter().map(|v| (v.index, v.value)));
            menu.sync_active_mode(ActiveMode::Play);
            menu.show_small_active_mode();
            if page == 1 {
                menu.apply_small_input(Input::Button3, |_| Some(&ui));
            }
            let screen = menu.render_small_with_interface(Viewport::KEYLAB, |_| Some(&ui));
            assert_eq!(screen.title, title);
            for _ in 0..focus {
                menu.apply_small_input(Input::EncoderRight, |_| Some(&ui));
            }
            menu.apply_small_input(Input::EncoderPress, |_| Some(&ui));
            menu.apply_small_input(Input::EncoderRight, |_| Some(&ui));
            let Some(MenuCommand::SetPluginParameter {
                parameter_index,
                value,
                ..
            }) = menu.take_command()
            else {
                panic!("Missing SMALL edit for {title} control {focus}");
            };
            assert_eq!(parameter_index, expected);
            assert!(value > instance.get_parameter(expected)?);
            rackforge_core::set_plugin_parameter(&plugin, &mut instance, expected, value)?;
            assert_eq!(instance.get_parameter(expected)?, value);
        }
    }
    println!("SMALL: two pages, eight controller edits OK");
    println!(
        "Desktop discovery OK: {} {}, Felucca, {} parameters",
        package.manifest().id,
        package.manifest().version,
        values.len()
    );
    Ok(())
}
