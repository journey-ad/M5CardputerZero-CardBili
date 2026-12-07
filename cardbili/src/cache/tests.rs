use super::*;
use serde_json::json;

#[test]
fn cache_keys_and_sharded_paths_are_stable() {
    assert_eq!(key_of("hello"), "5d41402abc4b2a76b9719d911017c592");
    let key = key_of("hello");
    assert_eq!(
        cache_path(Path::new("cache"), &key, "json"),
        Path::new("cache")
            .join("5")
            .join("d")
            .join(format!("{key}.json"))
    );
    assert_ne!(key_of("url\nu:1"), key_of("url\nu:2"));
    assert_ne!(key_of("url\na"), key_of("url\nu:1"));
}

#[test]
fn cached_json_accepts_fresh_files_and_rejects_expired_or_invalid_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("data.json");
    assert!(read_cached(&path, 60).is_none());
    fs::write(&path, br#"{"code":0,"data":[1]}"#).unwrap();
    assert_eq!(
        read_cached(&path, 60),
        Some(json!({"code": 0, "data": [1]}))
    );
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_times(
        fs::FileTimes::new().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1)),
    )
    .unwrap();
    assert!(read_cached(&path, 60).is_none());
    fs::write(&path, b"not json").unwrap();
    assert!(read_cached(&path, 60).is_none());
}

#[test]
fn cache_policy_controls_preview_hit_miss_and_force_refresh() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("entry.json");
    fs::write(&path, br#"{"code":0,"data":"cached"}"#).unwrap();

    // CachedOnly 命中本地缓存，未命中时直接返回错误
    let hit = read_or_fetch("test", &path, 60, CachePolicy::CachedOnly, || {
        panic!("unexpected fetch on cached hit")
    })
    .unwrap();
    assert_eq!(hit["data"], "cached");

    let missing = directory.path().join("missing.json");
    assert!(read_or_fetch("test", &missing, 60, CachePolicy::CachedOnly, || {
        panic!("unexpected fetch on cached miss")
    })
    .is_err());

    // Standard 命中新鲜缓存，ForceRefresh 跳过缓存并写回最新数据
    let standard = read_or_fetch("test", &path, 60, CachePolicy::Standard, || {
        panic!("unexpected fetch on standard hit")
    })
    .unwrap();
    assert_eq!(standard["data"], "cached");

    let refreshed = read_or_fetch("test", &path, 60, CachePolicy::ForceRefresh, || {
        Ok(r#"{"code":0,"data":"fresh"}"#.to_string())
    })
    .unwrap();
    assert_eq!(refreshed["data"], "fresh");
    assert_eq!(
        read_cached(&path, 60),
        Some(json!({"code": 0, "data": "fresh"}))
    );
}
