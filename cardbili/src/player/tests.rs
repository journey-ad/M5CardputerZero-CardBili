use super::*;

#[test]
fn video_filter_keeps_pts_monotonic_on_nan_or_backward_steps() {
    let filter = video_filter(1.5, "scale=320:170");
    assert!(filter.contains("isnan(PTS)+isnan(PREV_INPTS),PREV_OUTPTS+1/30/TB"));
    assert!(filter.contains("PREV_OUTPTS+max(0,PTS-PREV_INPTS)/1.5"));
    assert!(filter.contains(",fps=30,scale=320:170,pad=320:170:"));
}

#[test]
fn http_reconnect_args_match_vod_live_and_local_inputs() {
    let mut vod = Vec::new();
    push_http_reconnect_args(&mut vod, "https://example.com/video.m4s", false);
    assert!(vod.windows(2).any(|w| w == ["-reconnect", "1"]));
    assert!(vod.windows(2).any(|w| w == ["-reconnect_on_network_error", "1"]));
    assert!(vod.windows(2).any(|w| w == ["-reconnect_on_http_error", "4xx,5xx"]));
    assert!(vod.windows(2).any(|w| w == ["-reconnect_delay_max", "5"]));
    assert!(!vod.iter().any(|arg| arg == "-reconnect_streamed"));
    assert!(!vod.iter().any(|arg| arg == "-reconnect_at_eof"));

    let mut live = Vec::new();
    push_http_reconnect_args(&mut live, "http://example.com/live.flv", true);
    assert!(live.windows(2).any(|w| w == ["-reconnect", "1"]));
    assert!(live.windows(2).any(|w| w == ["-reconnect_streamed", "1"]));

    let mut local = Vec::new();
    push_http_reconnect_args(&mut local, "/tmp/demo.mp4", false);
    assert!(local.is_empty());
}

#[test]
fn stalled_video_recovery_checks_mid_stream_stall_and_bounds() {
    assert!(!should_recover_video(
        false,
        true,
        false,
        false,
        0,
        false,
        Duration::from_millis(100),
        10.1,
        10.0,
        120.0,
    ));

    // 暂停、直播、已结束和加载未就绪时不触发点播画面恢复
    for (live, ready, paused, finished) in [
        (true, true, false, false),
        (false, false, false, false),
        (false, true, true, false),
        (false, true, false, true),
    ] {
        assert!(!should_recover_video(
            live,
            ready,
            paused,
            finished,
            0,
            true,
            Duration::from_secs(10),
            30.0,
            20.0,
            120.0,
        ));
    }

    // 接近片尾不足 2 秒时不把正常视频结束误判为卡顿
    assert!(!should_recover_video(
        false,
        true,
        false,
        false,
        0,
        true,
        Duration::from_secs(3),
        118.5,
        118.0,
        120.0,
    ));

    // 中段视频流提前结束满 2 秒触发恢复
    assert!(should_recover_video(
        false,
        true,
        false,
        false,
        0,
        true,
        Duration::from_secs(2),
        45.0,
        44.5,
        120.0,
    ));

    // 停帧 5 秒且音频进度至少推进 3 秒触发恢复；若音频同样停滞则交由整体超时处理
    assert!(should_recover_video(
        false,
        true,
        false,
        false,
        0,
        false,
        Duration::from_secs(5),
        53.0,
        50.0,
        120.0,
    ));
    assert!(!should_recover_video(
        false,
        true,
        false,
        false,
        0,
        false,
        Duration::from_secs(5),
        50.5,
        50.0,
        120.0,
    ));

    // 达到自动恢复上限后不再重复触发
    assert!(!should_recover_video(
        false,
        true,
        false,
        false,
        MAX_AUTO_VIDEO_RECOVERIES,
        true,
        Duration::from_secs(10),
        55.0,
        50.0,
        120.0,
    ));
}
