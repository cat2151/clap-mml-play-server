//! Sforzando program-source adapter.
//!
//! ARIA bank IDs, manifests, and the Windows registry stay here. Callers get plain paths and
//! diagnostics in [`SforzandoCatalog`].
//!
//! Scan roots come only from ARIA's registry (user bank + installed banks); a configured
//! `patches_dirs` is ignored. Sforzando's state names a program by bank coordinates, so a
//! directory ARIA has not registered could be listed but not played.

mod ariax;
mod drum_kit;
mod excluded;
mod installed_bank;
mod manifest;
mod note_assignments;
mod roots;
mod sample_weight;
mod sfz_regions;
mod unplayable;
mod user_bank;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub use ariax::{resolve_sforzando_preset, SforzandoPresetRef};
pub use drum_kit::sfz_is_drum_kit;
pub use note_assignments::{sfz_note_assignments, sfz_one_shot_notes};
pub use sample_weight::{sfz_sample_files, sfz_sample_weight, SfzSampleWeight};
pub use sfz_regions::sfz_files_without_cc1;

use roots::{catalog_roots, CatalogRoots};

/// A program that ARIA can resolve from a canonical SFZ path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SforzandoProgramRef {
    pub sfz_path: PathBuf,
    pub bank_id: String,
    pub bank_version: String,
    pub program_name: String,
    /// Human-readable provenance for diagnostics (registry user bank or bank manifest).
    pub source: String,
}

/// Resolve one requested SFZ without guessing a program name from its filename.
pub fn resolve_sforzando_program(path: &Path) -> anyhow::Result<SforzandoProgramRef> {
    let canonical = crate::lexical_absolute(path).map_err(|error| {
        anyhow::anyhow!(
            "SFZ path を絶対パスにできない '{}': {error}",
            path.display()
        )
    })?;
    if !canonical.is_file() {
        anyhow::bail!("SFZ file が無い: '{}'", canonical.display());
    }
    if !is_sfz(&canonical) {
        anyhow::bail!(
            "ARIA program は .sfz file でなければならない: '{}'",
            canonical.display()
        );
    }

    let user_lookup = user_bank::read_user_bank_source();
    if let Some(source) = user_lookup.source.as_ref() {
        if let Some(program) = source.program_for(&canonical) {
            return Ok(program);
        }
    }

    let mut inspected = Vec::new();
    let mut manifest_errors = Vec::new();
    for manifest_path in manifest::manifests_near(&canonical) {
        inspected.push(manifest_path.display().to_string());
        match manifest::read_manifest(&manifest_path) {
            Ok(parsed) => {
                if let Some(program) = parsed
                    .programs
                    .into_iter()
                    .find(|program| canonical_key(&program.sfz_path) == canonical_key(&canonical))
                {
                    return Ok(program);
                }
            }
            Err(error) => manifest_errors.push(format!("{}: {error:#}", manifest_path.display())),
        }
    }

    let registry = user_lookup
        .error
        .unwrap_or_else(|| "registry user bank の範囲外".to_string());
    let mut manifests = if inspected.is_empty() {
        "近傍に *.bank.xml がない".to_string()
    } else {
        format!("登録がない: {}", inspected.join(" / "))
    };
    if !manifest_errors.is_empty() {
        manifests.push_str(&format!("; parse error: {}", manifest_errors.join(" / ")));
    }
    anyhow::bail!(
        "ARIA program source を解決できない '{}': user bank {registry}; installed bank {manifests}",
        canonical.display()
    )
}

/// Scan roots and loadable programs resolved from ARIA's registry.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SforzandoCatalog {
    /// Existing, canonical scan roots, sorted by `dir`.
    pub roots: Vec<SforzandoRoot>,
    /// Loadable `.sfz` / `.ariax` files. `None` when only the roots were resolved.
    pub resolved_patches: Option<Vec<PathBuf>>,
    /// No usable program source could be resolved.
    pub source_error: Option<String>,
    /// Partial failures and excluded-file counts. Usable programs remain available.
    pub notices: Vec<String>,
}

impl SforzandoCatalog {
    pub fn dirs(&self) -> Vec<String> {
        self.roots.iter().map(|root| root.dir.clone()).collect()
    }
}

/// The label that names the ARIA user bank (`user_files_dir`) in a display, whatever the folder is
/// called. Saved displays already start with it, because the folder was named `sfz`.
pub const USER_BANK_LABEL: &str = "sfz";

/// One scan root and the label that stands for it in a display.
///
/// The label comes from what ARIA registered, not from the folder name, so a library moved to a
/// folder of another name on another PC keeps its displays: the user bank is [`USER_BANK_LABEL`]
/// and an installed bank is its registered product name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SforzandoRoot {
    pub label: String,
    pub dir: String,
}

/// What ARIA has registered. Empty when the plugin itself is absent.
pub struct RegistrySources {
    user: user_bank::UserBankLookup,
    installed: installed_bank::InstalledBankLookup,
}

impl RegistrySources {
    pub fn read(plugin_installed: bool) -> Self {
        if !plugin_installed {
            return Self {
                user: user_bank::UserBankLookup {
                    source: None,
                    error: None,
                },
                installed: installed_bank::InstalledBankLookup {
                    products: Vec::new(),
                    error: None,
                },
            };
        }
        Self {
            user: user_bank::read_user_bank_source(),
            installed: installed_bank::read_installed_banks(),
        }
    }

    #[cfg(test)]
    fn fixture(
        user: Option<user_bank::UserBankSource>,
        products: Vec<installed_bank::AriaProduct>,
    ) -> Self {
        Self {
            user: user_bank::UserBankLookup {
                source: user,
                error: None,
            },
            installed: installed_bank::InstalledBankLookup {
                products,
                error: None,
            },
        }
    }
}

pub fn resolve_catalog(sources: RegistrySources) -> SforzandoCatalog {
    resolve_catalog_and_unplayable(sources).0
}

/// [`resolve_catalog`] と、登録された program のうち鳴らないので一覧から外したもの。
fn resolve_catalog_and_unplayable(
    sources: RegistrySources,
) -> (SforzandoCatalog, unplayable::UnplayableParts) {
    let CatalogRoots {
        roots,
        labeled,
        mut notices,
        user_lookup,
    } = catalog_roots(sources);
    let mut programs = BTreeMap::<String, SforzandoProgramRef>::new();
    let mut conflicts = HashSet::new();
    if let Some(source) = user_lookup.source.as_ref() {
        for path in collect_patch_files(&source.root, &mut notices).sfz {
            if let Some(program) = source.program_for(&path) {
                insert_program(&mut programs, &mut conflicts, program, &mut notices);
            }
        }
    }

    let mut seen_manifests = HashSet::new();
    let mut bank_roots = HashSet::new();
    for root in &roots {
        for manifest_path in manifest::manifests_near(root) {
            bank_roots.insert(canonical_key(root));
            if !seen_manifests.insert(canonical_key(&manifest_path)) {
                continue;
            }
            match manifest::read_manifest(&manifest_path) {
                Ok(parsed) => {
                    notices.extend(parsed.diagnostics);
                    for program in parsed.programs {
                        if roots
                            .iter()
                            .any(|root| path_is_within(&program.sfz_path, root))
                        {
                            insert_program(&mut programs, &mut conflicts, program, &mut notices);
                        }
                    }
                }
                Err(error) => notices.push(format!(
                    "ARIA bank manifest を読めない '{}': {error:#}",
                    manifest_path.display()
                )),
            }
        }
    }

    let mut all_files = BTreeMap::new();
    let mut ariax_files = BTreeMap::new();
    for root in &roots {
        let files = collect_patch_files(root, &mut notices);
        for path in files.sfz {
            all_files.entry(canonical_key(&path)).or_insert(path);
        }
        for path in files.ariax {
            ariax_files.entry(canonical_key(&path)).or_insert(path);
        }
    }
    let excluded = all_files
        .into_iter()
        .filter(|(key, _)| !programs.contains_key(key) && !conflicts.contains(key))
        .map(|(_, path)| path)
        .collect::<Vec<_>>();
    notices.extend(excluded::notice(
        &excluded,
        &excluded::ExcludedContext {
            roots: &roots,
            bank_roots: &bank_roots,
            user_root: user_lookup
                .source
                .as_ref()
                .map(|source| source.root.as_path()),
        },
    ));

    let unplayable = unplayable::UnplayableParts::find(&programs);
    programs.retain(|key, _| !unplayable.contains(key));

    let mut resolved_patches = programs
        .values()
        .map(|program| program.sfz_path.clone())
        .chain(ariax::listable_presets(ariax_files.into_values().collect()))
        .collect::<Vec<_>>();
    resolved_patches.sort_by_key(|path| canonical_key(path));
    let source_error = resolved_patches.is_empty().then(|| {
        "ARIA program source からロード可能な SFZ / .ariax を 1 件も解決できない".to_string()
    });

    (
        SforzandoCatalog {
            roots: labeled,
            resolved_patches: Some(resolved_patches),
            source_error,
            notices,
        },
        unplayable,
    )
}

/// Realtime startup fallback: resolve roots and diagnostics without walking SFZ files.
pub fn resolve_roots(sources: RegistrySources) -> SforzandoCatalog {
    let CatalogRoots {
        labeled, notices, ..
    } = catalog_roots(sources);
    let source_error = labeled
        .is_empty()
        .then(|| "ARIA program sourceのrootを1件も解決できない".to_string());
    SforzandoCatalog {
        roots: labeled,
        resolved_patches: None,
        source_error,
        notices,
    }
}

fn insert_program(
    programs: &mut BTreeMap<String, SforzandoProgramRef>,
    conflicts: &mut HashSet<String>,
    program: SforzandoProgramRef,
    notices: &mut Vec<String>,
) {
    let key = canonical_key(&program.sfz_path);
    if conflicts.contains(&key) {
        return;
    }
    if let Some(existing) = programs.get(&key) {
        if existing.bank_id == program.bank_id
            && existing.bank_version == program.bank_version
            && existing.program_name == program.program_name
        {
            return;
        }
        notices.push(format!(
            "同じ SFZ に異なる ARIA program が競合したため除外 '{}': {} / {}",
            program.sfz_path.display(),
            existing.source,
            program.source
        ));
        programs.remove(&key);
        conflicts.insert(key);
        return;
    }
    programs.insert(key, program);
}

/// Canonical `.sfz` and `.ariax` files under one root.
#[derive(Default)]
struct PatchFiles {
    sfz: Vec<PathBuf>,
    ariax: Vec<PathBuf>,
}

fn collect_patch_files(root: &Path, notices: &mut Vec<String>) -> PatchFiles {
    fn visit(dir: &Path, files: &mut PatchFiles, notices: &mut Vec<String>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                notices.push(format!(
                    "SFZ directory を読めない '{}': {error}",
                    dir.display()
                ));
                return;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, files, notices);
                continue;
            }
            let list = if is_sfz(&path) {
                &mut files.sfz
            } else if ariax::is_ariax(&path) {
                &mut files.ariax
            } else {
                continue;
            };
            if let Ok(canonical) = crate::lexical_absolute(&path) {
                list.push(canonical);
            }
        }
    }
    let mut files = PatchFiles::default();
    visit(root, &mut files, notices);
    files
}

fn is_sfz(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sfz"))
}

pub(super) fn canonical_key(path: &Path) -> String {
    let key = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        key.to_lowercase()
    } else {
        key
    }
}

/// `..` が残ったパスは、root の外へ出うるので配下とみなさない。
pub(super) fn path_is_within(path: &Path, root: &Path) -> bool {
    strip_prefix_portable(path, root).is_some_and(|relative| {
        relative
            .components()
            .all(|component| !matches!(component, std::path::Component::ParentDir))
    })
}

pub(super) fn strip_prefix_portable(path: &Path, root: &Path) -> Option<PathBuf> {
    let mut path_components = path.components();
    for root_component in root.components() {
        let path_component = path_components.next()?;
        let equal = if cfg!(windows) {
            path_component
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&root_component.as_os_str().to_string_lossy())
        } else {
            path_component == root_component
        };
        if !equal {
            return None;
        }
    }
    Some(path_components.collect())
}

#[cfg(test)]
mod tests;
