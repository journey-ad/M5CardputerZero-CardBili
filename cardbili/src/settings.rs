use crate::{diagnostics, MenuPosition, VideoLayout};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub list_view: VideoLayout,
    pub danmaku_enabled: bool,
    pub danmaku_opacity: i32,
    pub menu_position: MenuPosition,
    pub record_history: bool,
    pub debug_log: bool,
    pub color_emoji: bool,
    pub cdn: String,
    pub pixel_optimize: bool,
    pub scale_algorithm: ScaleAlgorithm,
    /// 界面语言，默认简体中文
    pub language: crate::i18n::Language,
    /// 标题自动翻译服务，序列化为 0 Google / 1 Bing
    pub translate_provider: crate::api::translate::Provider,
    pub voice_backend: crate::voice::Backend,
    pub voice_punctuation: crate::voice::Punctuation,
    pub voice_add_spaces: bool,
    /// 已展示过版本说明的版本号
    pub notes_version: String,
    /// 每天检查一次新版本并弹窗提示
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            list_view: VideoLayout::ThreeColumns,
            danmaku_enabled: true,
            danmaku_opacity: 90,
            menu_position: MenuPosition::Top,
            record_history: true,
            debug_log: false,
            color_emoji: true,
            cdn: "backup".into(),
            pixel_optimize: false,
            scale_algorithm: ScaleAlgorithm::Area,
            language: crate::i18n::Language::ZhHans,
            translate_provider: crate::api::translate::Provider::default(),
            voice_backend: crate::voice::Backend::default(),
            voice_punctuation: crate::voice::Punctuation::default(),
            voice_add_spaces: false,
            notes_version: String::new(),
            auto_update: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleAlgorithm {
    Neighbor,
    FastBilinear,
    Bilinear,
    Bicubic,
    Lanczos,
    Area,
    Spline,
}

impl ScaleAlgorithm {
    pub const ALL: [Self; 7] = [
        Self::Neighbor,
        Self::FastBilinear,
        Self::Bilinear,
        Self::Bicubic,
        Self::Lanczos,
        Self::Area,
        Self::Spline,
    ];

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|item| *item == self).unwrap_or(0) as i32
    }

    pub fn cycle(self, step: i32) -> Self {
        Self::from_index((self.index() + step).rem_euclid(Self::ALL.len() as i32))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Neighbor => "Nearest",
            Self::FastBilinear => "Fast",
            Self::Bilinear => "Bilinear",
            Self::Bicubic => "Bicubic",
            Self::Lanczos => "Lanczos",
            Self::Area => "Area",
            Self::Spline => "Spline",
        }
    }

    pub fn ffmpeg_flag(self) -> &'static str {
        match self {
            Self::Neighbor => "neighbor",
            Self::FastBilinear => "fast_bilinear",
            Self::Bilinear => "bilinear",
            Self::Bicubic => "bicubic",
            Self::Lanczos => "lanczos",
            Self::Area => "area",
            Self::Spline => "spline",
        }
    }
}

impl Serialize for ScaleAlgorithm {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.index())
    }
}

impl<'de> Deserialize<'de> for ScaleAlgorithm {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        i32::deserialize(deserializer).map(Self::from_index)
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut settings: Self = std::fs::read(Self::path())
            .map_err(|error| error.to_string())
            .and_then(|data| serde_json::from_slice(&data).map_err(|error| error.to_string()))
            .unwrap_or_else(|error| {
                diagnostics::write(format_args!("[设置] 使用默认值，读取失败: {error}"));
                Self::default()
            });
        settings.danmaku_opacity = settings.danmaku_opacity.clamp(0, 100);
        settings.cdn = crate::cdn::OPTIONS[crate::cdn::index(&settings.cdn)]
            .id
            .into();
        settings
    }

    pub fn save(&self) -> Result<(), String> {
        let result = (|| {
            let path = Self::path();
            if let Some(directory) = path.parent() {
                std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
            }
            let data = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
            std::fs::write(path, data).map_err(|error| error.to_string())
        })();
        diagnostics::write(format_args!("[设置] 保存 {self:?} 结果={result:?}"));
        result
    }

    fn path() -> PathBuf {
        crate::paths::config_dir().join("settings.json")
    }
}

impl VideoLayout {
    pub const ALL: [Self; 3] = [Self::List, Self::ThreeColumns, Self::TwoColumns];

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn index(self) -> i32 {
        match self {
            Self::List => 0,
            Self::ThreeColumns => 1,
            Self::TwoColumns => 2,
        }
    }

    pub fn cycle(self, step: i32) -> Self {
        Self::from_index((self.index() + step).rem_euclid(Self::ALL.len() as i32))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::List => crate::i18n::tr("列表"),
            Self::ThreeColumns => crate::i18n::tr("3列"),
            Self::TwoColumns => crate::i18n::tr("2列"),
        }
    }
}

impl Serialize for VideoLayout {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.index())
    }
}

impl<'de> Deserialize<'de> for VideoLayout {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        i32::deserialize(deserializer).map(Self::from_index)
    }
}

impl MenuPosition {
    pub const ALL: [Self; 3] = [Self::Top, Self::Left, Self::Right];

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn index(self) -> i32 {
        match self {
            Self::Top => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    pub fn cycle(self, step: i32) -> Self {
        Self::from_index((self.index() + step).rem_euclid(Self::ALL.len() as i32))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Top => crate::i18n::tr("顶部"),
            Self::Left => crate::i18n::tr("左侧"),
            Self::Right => crate::i18n::tr("右侧"),
        }
    }
}

impl Serialize for MenuPosition {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.index())
    }
}

impl<'de> Deserialize<'de> for MenuPosition {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        i32::deserialize(deserializer).map(Self::from_index)
    }
}

#[cfg(test)]
mod tests;
