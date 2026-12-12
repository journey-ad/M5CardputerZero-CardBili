//! 用户目录自更新：以普通用户权限解压安装包并在启动时切换到新版本

use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::{is_newer, valid_version, Installed, Latest, LATEST_URL, VERSION};

/// 两次检查的最小间隔
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// 安装包内的程序目录，用户目录中的每个版本保持同样的文件结构
const PACKAGE_BIN: &str = "usr/share/APPLaunch/bin";
/// 安装包内主程序文件名
const BIN_NAME: &str = "M5CardputerZero-CardBili";
/// 待完成首次启动验证的标记文件
const UNVERIFIED_MARK: &str = ".unverified";
/// 正在验证启动的新版本标记文件，若下次启动仍存在说明上次启动异常
const LAUNCHING_MARK: &str = ".launching";
/// 启动异常并已回退的版本列表，检查更新时跳过其中版本
const FAILED_FILE: &str = "update-failed";

/// 各版本目录所在位置，目录名为版本号
fn root() -> PathBuf {
    crate::paths::data_dir().join("app")
}

/// 用户目录中最新的完整版本
fn newest(root: &Path) -> Option<(String, PathBuf)> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            valid_version(&name).then(|| (name, entry.path()))
        })
        .reduce(|best, next| {
            if is_newer(&next.0, &best.0) {
                next
            } else {
                best
            }
        })
}

fn exec_in(dir: &Path) -> std::io::Error {
    let fixed = dir.join(BIN_NAME);
    let target = if fixed.exists() {
        fixed
    } else {
        let name = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.file_name().map(|name| name.to_owned()))
            .unwrap_or_default();
        dir.join(name)
    };
    Command::new(target)
        .args(std::env::args_os().skip(1))
        .exec()
}

fn failed_versions(state_dir: &Path) -> Vec<String> {
    std::fs::read_to_string(state_dir.join(FAILED_FILE))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn record_failed(state_dir: &Path, version: &str) {
    let mut list = failed_versions(state_dir);
    if list.iter().any(|item| item == version) {
        return;
    }
    list.push(version.to_string());
    let _ = std::fs::create_dir_all(state_dir);
    let _ = std::fs::write(state_dir.join(FAILED_FILE), format!("{}\n", list.join("\n")));
}

fn prepare_launch(dir: &Path) {
    let unverified = dir.join(UNVERIFIED_MARK);
    if !unverified.exists() {
        return;
    }
    let launching = dir.join(LAUNCHING_MARK);
    if std::fs::rename(&unverified, &launching).is_err() {
        let _ = std::fs::write(&launching, "");
        let _ = std::fs::remove_file(&unverified);
    }
}

fn cleanup_except(root: &Path, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if keep.is_some_and(|dir| dir == path) {
            continue;
        }
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

/// 清理残留文件与临时目录，保留既有版本目录用于回退
fn cleanup_temp_entries(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let is_tmp = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".tmp"));
            if is_tmp {
                let _ = std::fs::remove_dir_all(&path);
            }
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn select_launch_target(
    root: &Path,
    state_dir: &Path,
    current_version: &str,
) -> Option<(String, PathBuf)> {
    let selected = loop {
        let Some((version, dir)) = newest(root) else {
            cleanup_except(root, None);
            return None;
        };
        if !is_newer(&version, current_version) {
            cleanup_except(root, None);
            return None;
        }
        if dir.join(LAUNCHING_MARK).exists() {
            record_failed(state_dir, &version);
            eprintln!("v{version} 上次启动异常，已回退");
            let _ = std::fs::remove_dir_all(&dir);
            continue;
        }
        break (version, dir);
    };
    if selected.1.join(UNVERIFIED_MARK).exists() {
        cleanup_temp_entries(root);
        prepare_launch(&selected.1);
    } else {
        cleanup_except(root, Some(&selected.1));
    }
    Some(selected)
}

/// 启动时切换到用户目录中更新的版本，清理无效文件并隔离启动异常版本
pub fn launch_installed() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let root = root();
    if exe.starts_with(&root) {
        return;
    }
    let state_dir = crate::paths::state_dir();
    if let Some((version, dir)) = select_launch_target(&root, &state_dir, VERSION) {
        let error = exec_in(&dir);
        eprintln!("启动 v{version} 失败: {error}");
        if dir.join(LAUNCHING_MARK).exists() {
            record_failed(&state_dir, &version);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// 重启进入用户目录中的最新版本
pub fn restart() {
    if let Some((version, dir)) = newest(&root()).filter(|(version, _)| is_newer(version, VERSION)) {
        prepare_launch(&dir);
        let error = exec_in(&dir);
        eprintln!("重启进入 v{version} 失败: {error}");
    }
}

fn mark_started_in(exe: &Path, root: &Path) {
    if !exe.starts_with(root) {
        return;
    }
    let Some(dir) = exe.parent() else {
        return;
    };
    if dir == root {
        return;
    }
    let _ = std::fs::remove_file(dir.join(LAUNCHING_MARK));
    let _ = std::fs::remove_file(dir.join(UNVERIFIED_MARK));
    cleanup_except(root, Some(dir));
}

/// 新版本首次渲染成功后调用：清除待验证标记并清理旧版本目录
pub fn mark_started() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    mark_started_in(&exe, &root());
}

fn check_due(stamp: &Path) -> bool {
    std::fs::metadata(stamp)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_none_or(|elapsed| elapsed >= CHECK_INTERVAL)
}

fn latest_url() -> String {
    std::env::var("CARDBILI_UPDATE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| LATEST_URL.to_string())
}

/// 将已检查的版本号写入时间戳文件，用于计算 24 小时检查间隔
pub fn mark_checked(version: &str) {
    let state_dir = crate::paths::state_dir();
    let _ = std::fs::create_dir_all(&state_dir);
    let _ = std::fs::write(state_dir.join("update-checked"), version);
}

/// 到期时请求远端版本清单，存在可用更新时返回清单内容
pub fn check() -> Result<Option<Latest>, String> {
    let stamp = crate::paths::state_dir().join("update-checked");
    if !check_due(&stamp) {
        return Ok(None);
    }
    let body = crate::net::get_with_headers(
        &latest_url(),
        None,
        &crate::net::RequestHeaders {
            user_agent: crate::net::API_UA,
            referer: "https://gh.ovo.re/",
            origin: "https://gh.ovo.re",
        },
    )?;
    let latest: Latest =
        serde_json::from_str(&body).map_err(|error| format!("latest.json 格式异常: {error}"))?;
    if !valid_version(&latest.version) {
        return Err(format!("版本号异常: {}", latest.version));
    }
    let root = root();
    let state_dir = crate::paths::state_dir();
    let installed = newest(&root).is_some_and(|(version, _)| !is_newer(&latest.version, &version));
    let failed = failed_versions(&state_dir)
        .iter()
        .any(|version| version == &latest.version);
    if !is_newer(&latest.version, VERSION) || installed {
        mark_checked(&latest.version);
        return Ok(None);
    }
    if failed {
        crate::diagnostics::write(format_args!(
            "[更新] 跳过启动异常版本 v{}",
            latest.version
        ));
        mark_checked(&latest.version);
        return Ok(None);
    }
    Ok(Some(latest))
}

/// 用户确认更新后下载、校验并安装指定版本
pub fn install_latest(latest: &Latest) -> Result<Installed, String> {
    install(&root(), latest)?;
    mark_checked(&latest.version);
    Ok(Installed {
        version: latest.version.clone(),
        notes: latest.notes.clone(),
    })
}

fn verify_binary(dir: &Path, version: &str) -> Result<(), String> {
    let bin = dir.join(BIN_NAME);
    let output = Command::new(&bin)
        .arg("--version")
        .output()
        .map_err(|error| format!("版本校验启动失败: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("版本校验异常 {}: {}", output.status, stderr.trim()));
    }
    let actual = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if actual != version {
        return Err(format!("版本号不匹配 {actual}"));
    }
    Ok(())
}

fn install(root: &Path, latest: &Latest) -> Result<(), String> {
    let version = &latest.version;
    let deb = root.join(format!("{version}.deb"));
    let staging = root.join(format!("{version}.tmp"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let result = (|| {
        download(latest, &deb)?;
        let status = Command::new("dpkg-deb")
            .arg("-x")
            .arg(&deb)
            .arg(&staging)
            .status()
            .map_err(|error| format!("dpkg-deb 启动失败: {error}"))?;
        if !status.success() {
            return Err(format!("dpkg-deb 解包失败: {status}"));
        }
        let bin_dir = staging.join(PACKAGE_BIN);
        verify_binary(&bin_dir, version)?;
        std::fs::write(bin_dir.join(UNVERIFIED_MARK), "")
            .map_err(|error| format!("写入待验证标记失败: {error}"))?;
        let target = root.join(version);
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(|error| format!("清理旧目录失败: {error}"))?;
        }
        std::fs::rename(&bin_dir, &target).map_err(|error| format!("安装失败: {error}"))
    })();
    let _ = std::fs::remove_file(&deb);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// 商店按 IP 判定的地区，CN 走国内源，其余地区走 GitHub
fn store_region() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let path = Path::new(&home).join(".local/share/cardputerzero-appstore/registries.json");
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("active_region")?.as_str().map(str::to_string)
}

/// 按商店地区确定下载地址顺序，缺少地区信息时默认国内源优先
fn download_order<'a>(latest: &'a Latest, region: Option<&str>) -> [&'a str; 2] {
    let cn = latest.downloads.cn.as_str();
    let global = latest.downloads.global.as_str();
    if region.is_none_or(|region| region.eq_ignore_ascii_case("CN")) {
        [cn, global]
    } else {
        [global, cn]
    }
}

/// 依次尝试各下载地址，校验 SHA-256 后保留
fn download(latest: &Latest, path: &Path) -> Result<(), String> {
    let mut last = String::new();
    let region = store_region();
    for url in download_order(latest, region.as_deref()) {
        crate::diagnostics::write(format_args!("[更新] 下载 {url}"));
        let result = crate::net::download(url, path, 600).and_then(|()| {
            let digest = sha256(path)?;
            if digest.eq_ignore_ascii_case(&latest.sha256) {
                Ok(())
            } else {
                Err(format!("sha256 不一致 {digest}"))
            }
        });
        match result {
            Ok(()) => return Ok(()),
            Err(error) => {
                crate::diagnostics::write(format_args!("[更新] 下载失败 {url}: {error}"));
                last = error;
            }
        }
    }
    Err(last)
}

fn sha256(path: &Path) -> Result<String, String> {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|error| format!("sha256sum 启动失败: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("sha256sum 执行失败 {}: {}", output.status, stderr.trim()));
    }
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .map(str::to_string)
        .ok_or_else(|| "sha256sum 无输出".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_version_transitions_to_launching_and_keeps_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        let state = tmp.path().join("state");
        let old = root.join("0.3.2");
        let new = root.join("0.3.3");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join(UNVERIFIED_MARK), "").unwrap();
        std::fs::write(root.join("0.3.3.deb"), "leftover").unwrap();
        std::fs::create_dir_all(root.join("0.3.3.tmp")).unwrap();

        let picked = select_launch_target(&root, &state, "0.3.1").unwrap();
        assert_eq!(picked.0, "0.3.3");
        assert!(!new.join(UNVERIFIED_MARK).exists());
        assert!(new.join(LAUNCHING_MARK).exists());
        assert!(old.is_dir());
        assert!(!root.join("0.3.3.deb").exists());
        assert!(!root.join("0.3.3.tmp").exists());
    }

    #[test]
    fn crashed_launching_version_records_failure_and_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        let state = tmp.path().join("state");
        let old = root.join("0.3.2");
        let bad = root.join("0.3.3");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join(LAUNCHING_MARK), "").unwrap();

        let picked = select_launch_target(&root, &state, "0.3.1").unwrap();
        assert_eq!(picked.0, "0.3.2");
        assert!(!bad.exists());
        assert_eq!(failed_versions(&state), vec!["0.3.3".to_string()]);

        let only_bad = tempfile::tempdir().unwrap();
        let bad_root = only_bad.path().join("app");
        let bad_state = only_bad.path().join("state");
        let bad_dir = bad_root.join("0.3.3");
        std::fs::create_dir_all(&bad_dir).unwrap();
        std::fs::write(bad_dir.join(LAUNCHING_MARK), "").unwrap();
        assert!(select_launch_target(&bad_root, &bad_state, "0.3.1").is_none());
        assert!(!bad_dir.exists());
        assert_eq!(failed_versions(&bad_state), vec!["0.3.3".to_string()]);
    }

    #[test]
    fn mark_started_clears_markers_and_removes_older_versions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        let old = root.join("0.3.2");
        let current = root.join("0.3.3");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&current).unwrap();
        std::fs::write(current.join(LAUNCHING_MARK), "").unwrap();
        std::fs::write(current.join(UNVERIFIED_MARK), "").unwrap();

        mark_started_in(&current.join(BIN_NAME), &root);
        assert!(!current.join(LAUNCHING_MARK).exists());
        assert!(!current.join(UNVERIFIED_MARK).exists());
        assert!(!old.exists());
        assert!(current.is_dir());
    }

    #[test]
    fn equal_or_older_user_versions_are_cleaned_up() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        let state = tmp.path().join("state");
        let old = root.join("0.3.1");
        std::fs::create_dir_all(&old).unwrap();

        assert!(select_launch_target(&root, &state, "0.3.1").is_none());
        assert!(!old.exists());
    }
}
