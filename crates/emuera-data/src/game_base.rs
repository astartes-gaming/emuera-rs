use emuera_core::{Config, DiagnosticSink, EmueraError, EraStreamReader, LexOptions, ScriptPosition, WarningLevel};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const EMUERA_INTERNAL_VERSION: (u32, u32, u32, u32) = (1, 824, 24, 0);
pub const EMUERA_VERSION_TEXT: &str = "Emuera Ver. 1.824+v24";

/// Metadata loaded from `csv/GAMEBASE.CSV` (`GameBase.cs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameBase {
    pub author: String,
    pub detail: String,
    pub year: String,
    pub title: String,
    pub unique_code: i64,
    pub version: i64,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub url: String,
    pub version_defined: bool,
    pub compatible_min_version: i64,
    pub compatible_emuera_ver: String,
    pub window_title: String,
    pub default_character: i64,
    pub default_no_item: i64,
}

impl Default for GameBase {
    fn default() -> Self {
        Self {
            author: String::new(),
            detail: String::new(),
            year: String::new(),
            title: String::new(),
            unique_code: 0,
            version: 0,
            version_name: String::new(),
            url: String::new(),
            version_defined: false,
            compatible_min_version: -1,
            compatible_emuera_ver: "0.000.0.0".to_string(),
            window_title: "Emuera".to_string(),
            default_character: -1,
            default_no_item: 0,
        }
    }
}

impl GameBase {
    pub fn version_text(&self) -> String {
        let major = self.version / 1000;
        let minor = self.version % 1000;
        if self.version % 10 != 0 {
            format!("{major}.{minor:03}")
        } else {
            format!("{major}.{:02}", minor / 10)
        }
    }

    pub fn unique_code_equal_to(&self, target: i64) -> bool {
        if target == 0 {
            return true;
        }
        target == self.unique_code
    }

    pub fn check_version(&self, target: i64) -> bool {
        if !self.version_defined && target != 1000 {
            return true;
        }
        if self.compatible_min_version <= target {
            return true;
        }
        self.version == target
    }

    pub fn load_from_csv(
        path: &Path,
        config: &Config,
        diag: &mut DiagnosticSink,
    ) -> Result<Self, EmueraError> {
        let mut gb = Self::default();
        if !path.exists() {
            return Ok(gb);
        }
        let mut reader = match EraStreamReader::open(path, None, config.use_language, false) {
            Ok(r) => r,
            Err(_) => return Ok(gb),
        };
        let lex_opts = LexOptions {
            system_allow_full_space: config.system_allow_full_space,
            ..LexOptions::default()
        };

        let mut raw_window_title: Option<String> = None;

        while let Some(st) = reader.read_enabled_line(false, None, &lex_opts)? {
            let line = st.substring_from_current();
            let tokens: Vec<&str> = line.split(',').collect();
            if tokens.len() < 2 {
                continue;
            }
            let pos = ScriptPosition::new(reader.filename(), reader.line_no());

            match tokens[0] {
                "バージョン名" => gb.version_name = tokens[1].to_string(),
                "バージョン情報URL" => gb.url = tokens[1].to_string(),
                "コード" => {
                    if let Some(code) = try_atoi(tokens[1]) {
                        gb.unique_code = code;
                        if gb.unique_code == 0 {
                            diag.warn(
                                "コード:0のセーブデータはいかなるコードのスクリプトからも読めるデータとして扱われます",
                                Some(pos),
                                WarningLevel::Info,
                            );
                        }
                    }
                }
                "バージョン" => {
                    if let Some(ver) = try_atoi(tokens[1]) {
                        gb.version = ver;
                        gb.version_defined = true;
                    }
                }
                "バージョン違い認める" => {
                    if let Some(min_ver) = try_atoi(tokens[1]) {
                        gb.compatible_min_version = min_ver;
                    }
                }
                "最初からいるキャラ" => {
                    if let Some(ch) = try_atoi(tokens[1]) {
                        gb.default_character = ch;
                    }
                }
                "アイテムなし" => {
                    if let Some(ni) = try_atoi(tokens[1]) {
                        gb.default_no_item = ni;
                    }
                }
                "タイトル" => gb.title = tokens[1].to_string(),
                "作者" => gb.author = tokens[1].to_string(),
                "製作年" => gb.year = tokens[1].to_string(),
                "追加情報" => gb.detail = tokens[1].to_string(),
                "ウィンドウタイトル" => raw_window_title = Some(tokens[1].to_string()),
                "動作に必要なEmueraのバージョン" => {
                    gb.compatible_emuera_ver = tokens[1].to_string();
                    match parse_four_part_version(&gb.compatible_emuera_ver) {
                        Some(target_ver) => {
                            if EMUERA_INTERNAL_VERSION < target_ver {
                                diag.warn(
                                    format!(
                                        "このバリアント動作させるにはVer. {EMUERA_VERSION_TEXT}以降のバージョンのEmueraが必要です"
                                    ),
                                    Some(pos.clone()),
                                    WarningLevel::Error,
                                );
                                return Err(EmueraError::code_at(
                                    "動作に必要なEmueraのバージョンを満たしていません",
                                    pos,
                                ));
                            }
                        }
                        None => {
                            diag.warn(
                                "バージョン指定を読み取れなかったので処理を省略します",
                                Some(pos),
                                WarningLevel::Info,
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        gb.window_title = match raw_window_title {
            Some(w) => w,
            None if gb.title.is_empty() => "Emuera".to_string(),
            None => format!("{} {}", gb.title, gb.version_text()),
        };

        Ok(gb)
    }
}

fn try_atoi(s: &str) -> Option<i64> {
    if let Ok(v) = s.trim().parse::<i64>() {
        return Some(v);
    }
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i64>().ok()
    }
}

fn parse_four_part_version(s: &str) -> Option<(u32, u32, u32, u32)> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
        parts[3].parse().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_text_formatting() {
        let mut gb = GameBase {
            version: 1020,
            ..Default::default()
        };
        assert_eq!(gb.version_text(), "1.02");
        gb.version = 1234;
        assert_eq!(gb.version_text(), "1.234");
        gb.version = 0;
        assert_eq!(gb.version_text(), "0.00");
    }
}
