/// 音色の中の接続をたどったとき、CC1 が音程に届くか。
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Cc1Reach {
    Unconnected,
    NonPitch,
    /// 音程を動かす modulator の速さや深さを変える。
    Vibrato,
    /// 音程を直接動かす。
    FixedPitch,
}
