use super::*;

#[test]
fn a_patch_is_a_key_of_its_bundle_or_a_file() {
    let dir = std::env::temp_dir().join(format!("cmrt-nakst-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bundle = dir.join("Apricot.clap");
    let factory = bundle.join("patches/Factory Pads/PD A.synthpatch");
    let user = dir.join("mine.synthpatch");
    assert!(check_synthpatch(&factory).is_err(), "bundle が無い");
    assert!(check_synthpatch(&user).is_err(), "file が無い");
    for file in [&bundle, &user, &dir.join("mine.fxp")] {
        std::fs::write(file, b"x").unwrap();
    }
    let Location::Factory { key } = locate(&factory).unwrap() else {
        panic!("factory ではない");
    };
    assert_eq!(key.to_str(), Ok("patches/Factory Pads/PD A.synthpatch"));
    let Location::File { path } = locate(&user).unwrap() else {
        panic!("user file ではない");
    };
    assert_eq!(path.to_str().ok(), user.to_str());
    assert!(check_synthpatch(&dir.join("mine.fxp")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
