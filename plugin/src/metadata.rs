pub const DESCRIPTION: &[u8] =
    br#"{"schema_version":1,"id":"org.rackforge.rffm1","version":"0.3.17","state_version":1}"#;
pub const SCHEMA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/parameters.json"));
pub const CATALOG:&[u8]=br#"{"schema_version":1,"banks":[{"id":"factory","name":"Firmware","order":0}],"presets":[{"id":"felucca","name":"Felucca 1.8.5","bank":"factory","category":"Groovebox","order":0,"tags":[]}]}"#;
