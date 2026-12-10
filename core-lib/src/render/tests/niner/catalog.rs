//! 共有カタログの参照が、初期ロード・切替・オフライン描画・カタログの state 準備で同じ音色になること。

use super::*;
use crate::midi::{MidiEvent, TimedMidiEvent};
use crate::render::render_to_memory;
use crate::{kind_for_patch, plugin_kinds, AudioPluginInfo, PatchBases};
use cmrt_server_config::{resolve_patch_catalog, PatchForm, ServerConfig};

/// 本体の一覧の順の部位。
const FACTORY_PARTS: [&str; 14] = [
    "kick",
    "kick",
    "kick",
    "kick",
    "kick",
    "hi-hat",
    "kick",
    "kick",
    "kick",
    "snare",
    "snare",
    "kick",
    "percussion",
    "kick",
];

/// 部位ごとの代表。どれも Drift 0 なので、同じ state なら打鍵ごとの音が一致する。
const REPRESENTATIVES: [&str; 4] = ["Clean Sub", "sd1", "hh", "clap"];

fn server_config(bundle: &str) -> ServerConfig {
    ServerConfig::from_toml_str(&format!(
        r#"
output_midi = "output.mid"
output_wav = "output.wav"
sample_rate = 48000
buffer_size = {BUFFER_SIZE}

[plugins.Niner]
plugin_path = "{}"
"#,
        bundle.replace('\\', "/")
    ))
    .unwrap()
}

struct CatalogEntry {
    name: String,
    part: Option<String>,
    /// server が受ける形（基点で絶対パスへ直した wire）。
    wire: String,
    reference: std::path::PathBuf,
}

fn catalog_entries(bundle: &str, kinds: &[crate::PluginKind]) -> Vec<CatalogEntry> {
    let resolution = resolve_patch_catalog(Some(NINER_PLUGIN_ID), bundle, None);
    assert_eq!(resolution.source_error, None);
    let info = AudioPluginInfo::new(
        "Niner",
        bundle,
        Some(NINER_PLUGIN_ID.into()),
        resolution.base.clone(),
    );
    let bases = PatchBases::from_kinds(kinds);
    resolution
        .resolved_patches
        .unwrap()
        .into_iter()
        .map(|reference| {
            let display = resolution.base.display(&reference);
            let patch = info.describe_patch(&display, Some(&reference));
            let wire = bases.resolve(&patch.reference.wire()).unwrap();
            let (_, name) = plugin_presets::niner::factory_preset_of(&reference).unwrap();
            CatalogEntry {
                name: name.to_string(),
                part: patch.selector_category,
                wire,
                reference,
            }
        })
        .collect()
}

fn note_schedule() -> RealtimePlaybackSchedule {
    RealtimePlaybackSchedule::new(
        vec![TimedMidiEvent {
            sample_pos: 0,
            message: MidiEvent::NoteOn {
                channel: 0,
                key: 36,
                velocity: 127,
            },
        }],
        NOTE_BLOCKS as u64 * BUFFER_SIZE as u64,
    )
}

#[test]
#[ignore = "実 Niner CLAP が要る"]
fn catalog_references_load_switch_render_and_prepare_the_same_preset() {
    let bundle = plugin_path(NINER_CLAP_ENV);
    let cfg = server_config(&bundle);
    let kinds = plugin_kinds(&cfg, &test_config());
    let niner = kinds
        .iter()
        .position(|kind| kind.patch_form == PatchForm::NinerPreset)
        .expect("Niner が種別一覧に無い");
    assert_eq!(
        kinds[niner].core_cfg.plugin_id.as_deref(),
        Some(NINER_PLUGIN_ID)
    );
    let presets = factory_presets();
    let entries = catalog_entries(&bundle, &kinds);

    // キー集合と部位が本体の factory 全件と一致する。
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, FACTORY_NAMES);
    let parts: Vec<Option<&str>> = entries.iter().map(|entry| entry.part.as_deref()).collect();
    assert_eq!(parts, FACTORY_PARTS.map(Some));

    // 全件: 参照は Niner へ route され、カタログの state 準備は本体の音色から組んだ state と一致し、
    // 同じ instance で続けて切り替えると、その state を載せた fresh instance と同じ値が残る。
    let mut switching = renderer();
    for (entry, preset) in entries.iter().zip(&presets) {
        assert_eq!(
            kind_for_patch(&kinds, 0, Some(&entry.wire)),
            Ok(niner),
            "{}",
            entry.name
        );
        let parsed = crate::patch_tag::parse_patch_wire(&entry.wire).unwrap();
        assert_eq!(
            std::path::Path::new(parsed.path),
            entry.reference,
            "{}",
            entry.name
        );
        let prepared = crate::patch_state_prepare::prepare_catalog_clap_patch_state(
            NINER_PLUGIN_ID,
            std::path::Path::new(&bundle),
            &entry.reference,
        )
        .unwrap();
        assert_eq!(
            prepared,
            niner_state_blob(preset).unwrap(),
            "{}",
            entry.name
        );

        switching.set_patch(Some(&entry.wire)).unwrap();
        let mut fresh = renderer();
        load_plugin_state(fresh.plugin_instance_mut(), &prepared).unwrap();
        assert_eq!(
            saved_state(&mut switching).0,
            saved_state(&mut fresh).0,
            "{}",
            entry.name
        );
        assert!(peak(&render_hit(&mut switching)) > 0.01, "{}", entry.name);
    }

    let wire_of = |name: &str| {
        entries
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .wire
            .clone()
    };
    let fresh_hit = |name: &str| {
        let mut fresh = renderer();
        load(&mut fresh, preset_named(&presets, name));
        render_hit(&mut fresh)
    };

    // 代表 4 部位: 初期ロード（config の patch_path）と、そこからの切替が、fresh instance に
    // state を載せた音と一致する。
    let mut core_cfg = kinds[niner].core_cfg.clone();
    core_cfg.patch_path = Some(wire_of(REPRESENTATIVES[0]));
    let mut live = RealtimeRenderer::new(&core_cfg, entry()).unwrap();
    for name in REPRESENTATIVES {
        live.switch_patch(Some(&wire_of(name)), true, 0).unwrap();
        let diff = max_diff(&render_hit(&mut live), &fresh_hit(name));
        assert!(diff < 1e-4, "{name}: fresh instance と {diff} 違う");
    }

    // 未知のキーはエラーで、載っている音色は変わらない。初期ロードでもエラーにする。
    let unknown = format!(
        "{}:",
        std::path::Path::new(&bundle).join("nope.niner").display()
    );
    let error = live.set_patch(Some(&unknown)).unwrap_err();
    assert!(format!("{error:#}").contains("'nope'"), "{error:#}");
    let last = REPRESENTATIVES[REPRESENTATIVES.len() - 1];
    assert_eq!(live.current_patch.as_deref(), Some(wire_of(last).as_str()));
    let diff = max_diff(&render_hit(&mut live), &fresh_hit(last));
    assert!(diff < 1e-4, "未知のキーの後に音色が {diff} 変わった");
    core_cfg.patch_path = Some(unknown);
    assert!(RealtimeRenderer::new(&core_cfg, entry()).is_err());

    // オフライン描画: 同じ参照の音が鳴り、部位ごとに違う音になる。
    let offline: Vec<Vec<f32>> = REPRESENTATIVES
        .iter()
        .map(|name| {
            core_cfg.patch_path = Some(wire_of(name));
            render_to_memory(&core_cfg, entry(), note_schedule()).unwrap()
        })
        .collect();
    for (name, samples) in REPRESENTATIVES.iter().zip(&offline) {
        assert!(peak(samples) > 0.01, "{name}: offline が無音");
        assert!(samples.iter().all(|sample| sample.is_finite()), "{name}");
    }
    for (index, samples) in offline.iter().enumerate() {
        for other in &offline[index + 1..] {
            assert!(max_diff(samples, other) > 1e-3);
        }
    }
}
