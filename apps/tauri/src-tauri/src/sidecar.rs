use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlotBookmark {
    pub slot_key: String,
    pub summary: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoryBookmarks {
    pub game_key: String,
    pub game_title: String,
    pub rolling_summary: String,
    pub last_summarized_lines: usize,
    pub updated_at: u64,
    pub slots: BTreeMap<String, SlotBookmark>,
}

pub fn game_key(game_dir: &Path) -> String {
    let path = game_dir.canonicalize().unwrap_or_else(|_| game_dir.to_owned());
    let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let hash = normalized.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    let name: String = path.file_name().unwrap_or_default().to_string_lossy().chars().take(40)
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("{name}-{hash:016x}")
}

pub fn load_bookmarks(app_data_dir: &Path, game_dir: &Path, game_title: &str) -> io::Result<StoryBookmarks> {
    let game_key = game_key(game_dir);
    let path = app_data_dir.join("ai_sidecars").join(&game_key).join("bookmarks.json");
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(StoryBookmarks {
            game_key, game_title: game_title.to_owned(), ..Default::default()
        }),
        Err(error) => Err(error),
    }
}

pub fn save_bookmarks(app_data_dir: &Path, game_dir: &Path, bookmarks: &StoryBookmarks) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = app_data_dir.join("ai_sidecars").join(game_key(game_dir));
    fs::create_dir_all(&path)?;
    let bytes = serde_json::to_vec_pretty(bookmarks)?;
    let (temp, mut file) = loop {
        let temp = path.join(format!("bookmarks-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temp, path.join("bookmarks.json")));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
