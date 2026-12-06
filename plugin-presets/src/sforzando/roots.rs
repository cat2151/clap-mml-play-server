//! Scan roots resolved from ARIA's registry, each with the label that names it in a display.

use std::collections::HashSet;
use std::path::PathBuf;

use super::{
    canonical_key, installed_bank, user_bank, RegistrySources, SforzandoRoot, USER_BANK_LABEL,
};

pub(super) struct CatalogRoots {
    /// Canonical roots, sorted.
    pub(super) roots: Vec<PathBuf>,
    /// The same roots with their labels.
    pub(super) labeled: Vec<SforzandoRoot>,
    pub(super) notices: Vec<String>,
    pub(super) user_lookup: user_bank::UserBankLookup,
}

pub(super) fn catalog_roots(sources: RegistrySources) -> CatalogRoots {
    let RegistrySources {
        user: user_lookup,
        installed,
    } = sources;
    let (installed_roots, mut notices) = installed_bank::installed_bank_roots(&installed.products);
    if let Some(error) = installed.error.as_ref() {
        notices.push(format!("ARIA installed bank: {error}"));
    }
    if let Some(error) = user_lookup.error.as_ref() {
        notices.push(format!("ARIA user bank: {error}"));
    }
    // The user bank comes first so it keeps its label when a product shares the directory.
    let candidates = user_lookup
        .source
        .as_ref()
        .map(|source| (USER_BANK_LABEL.to_string(), source.root.clone()))
        .into_iter()
        .chain(installed_roots);
    let mut seen_roots = HashSet::new();
    let mut used_labels = HashSet::new();
    let mut labeled = Vec::new();
    for (label, root) in candidates {
        if !seen_roots.insert(canonical_key(&root)) {
            continue;
        }
        let label = if used_labels.contains(&label) {
            let folder = folder_name(&root);
            notices.push(format!(
                "ARIA の置き場のラベル '{label}' が重複したため、'{}' はフォルダ名 '{folder}' で表示する",
                root.display()
            ));
            folder
        } else {
            label
        };
        used_labels.insert(label.clone());
        labeled.push((label, root));
    }
    labeled.sort_by_key(|(_, root)| canonical_key(root));
    CatalogRoots {
        roots: labeled.iter().map(|(_, root)| root.clone()).collect(),
        labeled: labeled
            .into_iter()
            .map(|(label, root)| SforzandoRoot {
                label,
                dir: root.to_string_lossy().into_owned(),
            })
            .collect(),
        notices,
        user_lookup,
    }
}

fn folder_name(root: &std::path::Path) -> String {
    root.file_name().map_or_else(
        || root.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}
