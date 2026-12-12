use super::frames::Frames;
use crate::diagnostics;
use std::io::{BufRead, BufReader};
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;

pub(super) fn start(frames: Arc<Frames>, live: bool) -> std::io::Result<(Child, OwnedFd)> {
    // 直播紧跟实时，沿用原有的低延迟参数；点播加大缓冲吸收调度抖动
    let (latency_msec, process_msec) = if live { (300, 10) } else { (500, 40) };
    let mut child = Command::new("pacat")
        .args([
            "--playback",
            "--raw",
            "--format=s16le",
            "--rate=44100",
            "--channels=2",
        ])
        .arg(format!("--latency-msec={latency_msec}"))
        .arg(format!("--process-time-msec={process_msec}"))
        .args([
            // 播放期间使用 2048 采样周期，给声卡调度留出余量
            "--property=node.force-quantum=2048",
            "--verbose",
            "--client-name=CardBili",
            "--stream-name=CardBili",
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let input: OwnedFd = child.stdin.take().unwrap().into();
    // 点播放大管道，避免调度抖动时 pacat 取不到数据断音；直播保持默认，避免把直播流积压得更久
    if !live {
        super::enlarge_pipe(input.as_raw_fd(), super::AUDIO_PIPE_BYTES);
    }
    let stderr = child.stderr.take().unwrap();
    let pid = child.id();
    diagnostics::write(format_args!(
        "[音频 pid={pid}] 目标总延迟 {latency_msec}ms，PipeWire 处理周期 2048 采样，使用实际播放时间同步，每 50ms 更新"
    ));
    thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut line = Vec::new();
        while reader.read_until(b'\r', &mut line).is_ok_and(|len| len > 0) {
            let text = String::from_utf8_lossy(&line);
            for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
                if let Some(time) = line
                    .rsplit_once("Time: ")
                    .and_then(|(_, value)| value.split_whitespace().next())
                    .and_then(|value| value.parse::<f64>().ok())
                {
                    frames.update_audio_clock(time);
                } else {
                    diagnostics::write(format_args!("[音频 pid={pid}] {line}"));
                }
            }
            line.clear();
        }
        frames.finish_audio();
    });
    Ok((child, input))
}
