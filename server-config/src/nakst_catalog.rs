//! nakst 製の音源は、内蔵 factory（bundle 以下の仮想 directory）と Documents の user 音色を並べる。
use std::path::Path;

use plugin_presets::nakst::NakstSynth;

pub(super) fn roots(synth: &NakstSynth, bundle: &str) -> crate::PatchCatalogResolution {
    let dirs = synth.preset_dirs();
    let mut resolution = super::patch_catalog::resolve_plain_directories(Some(&dirs));
    // Factory は bundle 以下の仮想 directory。resolved_patches を持つので通常 walk はしない。
    if Path::new(bundle).is_file() {
        resolution.dirs.push(bundle.into());
    }
    let mut bases = dirs;
    bases.push(bundle.into());
    resolution.base = crate::PatchBase::per_root(
        bases
            .iter()
            .map(|dir| crate::PatchRoot::named_by_folder(dir))
            .collect(),
    );
    resolution
}

pub(super) fn resolve(synth: &NakstSynth, bundle: &str) -> crate::PatchCatalogResolution {
    let product = synth.product;
    let mut resolution = roots(synth, bundle);
    let mut patches = match factory_patches(synth, Path::new(bundle)) {
        Ok(patches) => patches,
        Err(error) => {
            resolution
                .notices
                .push(format!("{product} factory: {error:#}"));
            Vec::new()
        }
    };
    for root in resolution.dirs.iter().filter(|p| Path::new(p).is_dir()) {
        match plugin_presets::patch_list::collect_patches(root, |s| resolution.notices.push(s)) {
            Ok(user) => patches.extend(user.into_iter().filter(|p| {
                p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("synthpatch"))
            })),
            Err(error) => resolution
                .notices
                .push(format!("{product} user: {error:#}")),
        }
    }
    if patches.is_empty() {
        resolution.source_error = Some(format!("{product} の音色を解決できない"));
    }
    patches.sort();
    patches.dedup();
    resolution.resolved_patches = Some(patches);
    resolution
}

mod discovery;
use discovery::factory_patches;

#[cfg(test)]
mod tests;
