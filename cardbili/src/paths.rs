use std::path::PathBuf;

#[cfg(not(windows))]
pub fn state_dir() -> PathBuf {
    app_dir("XDG_STATE_HOME", ".local/state", "/var/tmp")
}

#[cfg(not(windows))]
pub fn config_dir() -> PathBuf {
    app_dir("XDG_CONFIG_HOME", ".config", "/tmp")
}

/// 用户数据目录，存放自更新安装的程序
#[cfg(not(windows))]
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub fn data_dir() -> PathBuf {
    app_dir("XDG_DATA_HOME", ".local/share", "/var/tmp")
}

#[cfg(not(windows))]
pub fn cache_dir() -> PathBuf {
    app_dir("XDG_CACHE_HOME", ".cache", "/var/tmp")
}

#[cfg(windows)]
pub fn state_dir() -> PathBuf {
    windows_dir("LOCALAPPDATA", "AppData\\Local")
}

#[cfg(windows)]
pub fn config_dir() -> PathBuf {
    windows_dir("APPDATA", "AppData\\Roaming")
}

#[cfg(windows)]
pub fn cache_dir() -> PathBuf {
    state_dir().join("cache")
}

// Windows 使用 LOCALAPPDATA / APPDATA，缺失时回退到 USERPROFILE 下的默认位置
#[cfg(windows)]
fn windows_dir(variable: &str, fallback: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|home| PathBuf::from(home).join(fallback))
        })
        .unwrap_or_else(|| PathBuf::from(fallback))
        .join("cardbili")
}

// 优先读取 XDG 环境变量，仅接受绝对路径，未设置时回退到 HOME 下的默认位置
#[cfg(not(windows))]
fn app_dir(variable: &str, default: &str, fallback_home: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| fallback_home.into()))
                .join(default)
        })
        .join("cardbili")
}
