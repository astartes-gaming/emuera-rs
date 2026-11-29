use serde::{Deserialize, Serialize};

/// EM+EE sound commands, played by the frontend (files live in the game's `sound/` folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundCommand {
    PlaySound { file: String, count: i64 },
    StopSound,
    PlayBgm { file: String },
    StopBgm,
    SoundVolume(i64),
    BgmVolume(i64),
}
