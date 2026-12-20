use super::*;
use plugin_presets::nakst::{ALTITUDE, APRICOT};

fn installed_factory_discovery(synth: &NakstSynth, env: &str, min: usize) {
    let bundle = std::env::var(env).unwrap();
    let patches = factory_patches(synth, Path::new(&bundle)).unwrap();
    eprintln!(
        "{}: {} patches; first={:?}",
        synth.product,
        patches.len(),
        patches.first()
    );
    assert!(patches.len() > min);
    let source = resolve(synth, &bundle);
    let startup = roots(synth, &bundle);
    assert_eq!(source.base, startup.base);
    assert!(source.source_error.is_none());
    assert!(!source.dirs.is_empty());
    for patch in source.resolved_patches.unwrap() {
        let display = source.base.display(&patch);
        assert_eq!(Path::new(&startup.base.resolve(&display)), patch);
    }
}

#[test]
#[ignore = "実 Apricot CLAP が必要"]
fn installed_apricot_factory_discovery() {
    installed_factory_discovery(&APRICOT, "CMRT_TEST_APRICOT_CLAP", 80);
}

#[test]
#[ignore = "実 Altitude CLAP が必要"]
fn installed_altitude_factory_discovery() {
    installed_factory_discovery(&ALTITUDE, "CMRT_TEST_ALTITUDE_CLAP", 80);
}

#[test]
#[ignore = "実 Apricot と Altitude の CLAP が必要"]
fn a_provider_of_another_product_is_not_used() {
    let apricot = std::env::var("CMRT_TEST_APRICOT_CLAP").unwrap();
    assert!(factory_patches(&ALTITUDE, Path::new(&apricot)).is_err());
}
