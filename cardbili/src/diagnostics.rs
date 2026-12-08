use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, IsTerminal, Write};
#[cfg(not(feature = "desktop"))]
use std::os::fd::FromRawFd;
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(all(unix, not(feature = "desktop")))]
use std::os::fd::OwnedFd;
#[cfg(not(feature = "desktop"))]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
pub(crate) type AudioPipe = std::os::fd::OwnedFd;
#[cfg(not(unix))]
pub(crate) type AudioPipe = ();

const MAX_FILES: usize = 5;

struct Logger {
    file: Option<File>,
    started: bool,
    mirror: bool,
}

static LOG: Mutex<Logger> = Mutex::new(Logger {
    file: None,
    started: false,
    mirror: false,
});

pub(crate) fn path() -> &'static std::path::Path {
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| crate::paths::state_dir().join("player.log"))
}

pub(crate) fn set_enabled(enabled: bool) -> io::Result<()> {
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if enabled {
        std::fs::create_dir_all(path().parent().unwrap())?;
        if !log.started {
            for index in (1..MAX_FILES).rev() {
                let source = if index == 1 {
                    path().to_path_buf()
                } else {
                    path().with_file_name(format!("player.{}.log", index - 1))
                };
                let target = path().with_file_name(format!("player.{index}.log"));
                match std::fs::rename(source, target) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
        log.file = Some(OpenOptions::new().create(true).append(true).open(path())?);
        log.started = true;
        log.mirror = std::io::stderr().is_terminal();
    } else {
        log.file = None;
        log.mirror = false;
    }
    Ok(())
}

// 是否同时把日志写到 stderr，便于从终端启动时直接查看
pub(crate) fn set_mirror(enabled: bool) {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).mirror = enabled;
}

pub(crate) fn write(message: fmt::Arguments<'_>) {
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if log.file.is_none() && !log.mirror {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let line = format!("[{}.{:03}] {message}\n", now.as_secs(), now.subsec_millis());
    if let Some(file) = log.file.as_mut() {
        if let Err(error) = file.write_all(line.as_bytes()) {
            eprintln!("写入诊断日志失败 {}: {error}", path().display());
        }
    }
    if log.mirror {
        let _ = io::stderr().write_all(line.as_bytes());
    }
}

#[cfg(all(feature = "desktop", windows))]
static INSTALL_ATTEMPTED: std::sync::Once = std::sync::Once::new();

// Windows 下通过 winget 安装 ffmpeg，其他平台由用户自行安装
#[cfg(all(feature = "desktop", windows))]
pub(crate) fn install_ffmpeg() {
    INSTALL_ATTEMPTED.call_once(|| {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let script = crate::i18n::tr("winget install --id Gyan.FFmpeg -e --accept-source-agreements --accept-package-agreements; Write-Host 'FFmpeg 安装完成，按回车关闭窗口'; Read-Host | Out-Null");
        match Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
        {
            Ok(_) => write(format_args!(
                "[ffmpeg] 已打开 PowerShell 调用 winget 安装"
            )),
            Err(error) => write(format_args!("[ffmpeg] 打开安装窗口失败: {error}")),
        }
    });
}

#[cfg(feature = "desktop")]
pub(crate) fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub(crate) fn spawn(
    kind: &'static str,
    args: &[String],
    cookies: &str,
    stdout: Stdio,
    audio: Option<AudioPipe>,
    stats: Arc<crate::player::telemetry::DecoderStats>,
) -> Option<Child> {
    #[cfg(not(unix))]
    let _ = &audio;
    let mut redactions = Vec::new();
    if !cookies.is_empty() {
        redactions.push((cookies.to_string(), crate::i18n::tr("<Cookie 已隐藏>").to_string()));
    }
    for arg in args {
        if arg.starts_with("http://") || arg.starts_with("https://") {
            if let Some((path, _)) = arg.split_once('?') {
                redactions.push((arg.clone(), format!("{path}?<签名已隐藏>")));
            }
        }
    }
    let redact = move |text: &str| {
        redactions
            .iter()
            .fold(text.to_string(), |text, (secret, label)| {
                text.replace(secret, label)
            })
    };
    let logged_args: Vec<_> = args.iter().map(|arg| redact(arg)).collect();
    write(format_args!("[{kind}] ffmpeg 参数: {logged_args:?}"));
    #[cfg(feature = "desktop")]
    let executable = std::path::PathBuf::from("ffmpeg");
    #[cfg(not(feature = "desktop"))]
    let executable = std::env::current_exe()
        .map(|path| path.with_file_name("cardbili-ffmpeg"))
        .unwrap_or_default();
    write(format_args!("[{kind}] 解码器={}", executable.display()));
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 桌面版没有控制台，避免每个 ffmpeg 子进程弹出控制台窗口
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(Stdio::piped());
    #[cfg(feature = "desktop")]
    command.args(args);
    #[cfg(not(feature = "desktop"))]
    let pipe_args = match (|| -> std::io::Result<_> {
        let mut payload = Vec::new();
        for arg in args {
            payload.extend_from_slice(std::ffi::CString::new(arg.as_str())?.as_bytes_with_nul());
        }
        let (reader, writer) = UnixStream::pair()?;
        // 描述符 3 用于音频，4 用于参数，传输源保留在 5 及以上
        let fd = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 5) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((unsafe { OwnedFd::from_raw_fd(fd) }, writer, payload))
    })() {
        Ok(value) => Some(value),
        Err(error) => {
            write(format_args!("[{kind}] 创建参数管道失败: {error}"));
            return None;
        }
    };
    #[cfg(unix)]
    if let Some(audio) = audio.as_ref() {
        let fd = audio.as_raw_fd();
        // 子进程的描述符 3 接收解码后的 PCM 音频
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(fd, 3) < 0 || libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(not(feature = "desktop"))]
    if let Some((arguments, _, _)) = pipe_args.as_ref() {
        let fd = arguments.as_raw_fd();
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(fd, 4) < 0 || libc::fcntl(4, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    match command.spawn() {
        Ok(mut child) => {
            #[cfg(not(feature = "desktop"))]
            if let Some((_, mut writer, payload)) = pipe_args {
                let result = writer.write_all(&payload);
                drop(writer);
                if let Err(error) = result {
                    write(format_args!("[{kind}] 传递解码参数失败: {error}"));
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
            let pid = child.id();
            write(format_args!("[{kind}] ffmpeg 已启动 pid={pid}"));
            if let Some(stderr) = child.stderr.take() {
                thread::spawn(move || {
                    let mut reader = BufReader::new(stderr);
                    let mut buf = Vec::new();
                    loop {
                        buf.clear();
                        match reader.read_until(b'\n', &mut buf) {
                            Ok(0) => break,
                            Ok(_) => {
                                while buf.last().is_some_and(|b| matches!(b, b'\n' | b'\r')) {
                                    buf.pop();
                                }
                                let line = String::from_utf8_lossy(&buf);
                                if stats.observe(&line) {
                                    continue;
                                }
                                let line = redact(&line);
                                write(format_args!("[{kind} pid={pid}] {line}"));
                            }
                            Err(error) => {
                                write(format_args!("[{kind} pid={pid}] 读取 stderr 失败: {error}"));
                                break;
                            }
                        }
                    }
                });
            }
            Some(child)
        }
        Err(error) => {
            write(format_args!("[{kind}] ffmpeg 启动失败: {error}"));
            None
        }
    }
}
