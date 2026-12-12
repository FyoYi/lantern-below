use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    SimplifiedChinese,
}

impl Language {
    pub fn text<'a>(self, english: &'a str, chinese: &'a str) -> &'a str {
        match self {
            Self::English => english,
            Self::SimplifiedChinese => chinese,
        }
    }

    pub fn load() -> Self {
        let value = fs::read_to_string(settings_dir().join("language.cfg")).unwrap_or_default();
        match value.trim() {
            "en" => Self::English,
            _ => Self::SimplifiedChinese,
        }
    }

    pub fn save(self) -> io::Result<()> {
        let folder = settings_dir();
        fs::create_dir_all(&folder)?;
        let temp = folder.join("language.tmp");
        fs::write(&temp, self.text("en", "zh-CN"))?;
        fs::rename(temp, folder.join("language.cfg"))
    }
}

pub fn settings_dir() -> PathBuf {
    let mut folder =
        std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    folder.push("Lantern Below");
    folder
}
