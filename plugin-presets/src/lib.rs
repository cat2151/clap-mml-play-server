//! CLAP の preset-discovery を持たないプラグインについて、host が代わりに受け持つ音色の知識。
//!
//! プラグインごとの module に「何を 1 件とするか」と「1 件をどう解釈し、何を送るバイト列にするか」を置く。
//! CLAP で実際に送る層は持たない（`clack` に依存しないため）。
//! 背景は `docs/adr/0006-no-generic-clap-preset-api.md`。

pub mod airwindows_consolidated;
mod cc1;
pub mod dexed;
pub mod dragonfly;
mod drum_kit_note;
pub mod effect_preset;
pub mod floe;
pub mod jc303;
pub mod juce_value_tree;
mod lexical_path;
pub mod nakst;
pub mod niner;
pub mod obxf;
pub mod patch_list;
pub mod sforzando;
pub mod shu;
pub mod six_sines;
pub mod surge_fx;
pub mod tone3000;
pub mod u_he;
pub mod vaporizer2;
pub mod voyage_voyage;

pub use cc1::Cc1Reach;
pub use drum_kit_note::DrumKitNote;
pub use lexical_path::lexical_absolute;
