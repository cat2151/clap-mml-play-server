//! Niner の音色は本体に埋め込まれた factory だけ。本体を置き場に見立て、その下の仮想パスで並べる。
use std::path::Path;

use plugin_presets::niner;

pub(super) fn roots(bundle: &str) -> crate::PatchCatalogResolution {
    let dirs: Vec<String> = Path::new(bundle)
        .is_file()
        .then(|| bundle.to_string())
        .into_iter()
        .collect();
    crate::PatchCatalogResolution {
        dirs,
        // 基点は本体の有無によらず同じにする（未導入の環境でも保存済みの音色を解決できる）。
        base: crate::PatchBase::per_root(vec![crate::PatchRoot::named_by_folder(bundle)]),
        ..Default::default()
    }
}

pub(super) fn resolve(bundle: &str) -> crate::PatchCatalogResolution {
    let mut resolution = roots(bundle);
    let bundle_path = Path::new(bundle);
    let mut patches = Vec::new();
    match niner::cached_factory_presets(bundle_path) {
        Ok(presets) => {
            for preset in presets.iter() {
                match niner::factory_reference(bundle_path, &preset.name) {
                    Some(reference) => patches.push(reference),
                    None => resolution.notices.push(format!(
                        "Niner factory: 音色名をパスにできないので外した: '{}'",
                        preset.name
                    )),
                }
            }
        }
        Err(error) => resolution.source_error = Some(format!("{error:#}")),
    }
    if patches.is_empty() && resolution.source_error.is_none() {
        resolution.source_error = Some("Niner の音色を解決できない".into());
    }
    resolution.resolved_patches = Some(patches);
    resolution
}

#[cfg(test)]
mod tests;
