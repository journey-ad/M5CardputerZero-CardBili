use super::*;

#[test]
fn compares_numeric_segments() {
    assert!(is_newer("0.4.0", "0.3.1"));
    assert!(is_newer("v0.3.10", "0.3.9"));
    assert!(!is_newer("0.3.1", "0.3.1"));
    assert!(!is_newer("0.3.0", "0.3.1"));
    assert!(is_newer("1.0", "0.9.9"));
}

#[test]
fn parses_version_with_suffix() {
    assert_eq!(parse("v0.4.0"), vec![0, 4, 0]);
    assert_eq!(parse("0.3.1-beta"), vec![0, 3, 1]);
}

#[test]
fn tidies_release_notes() {
    let notes = tidy(
        "> 摘要\n\n### 新增\n- **历史续播** 支持续播 [1208794](https://example.com/c/1208794)\n",
    );
    assert_eq!(notes, "摘要\n【新增】\n· 历史续播 支持续播");
}

#[test]
fn bundles_current_release_notes() {
    let notes = notes();
    assert!(!notes.is_empty());
    assert!(!notes.contains('#'), "{notes}");
    assert!(!notes.contains("http"), "{notes}");
}

#[test]
fn strips_markdown_links() {
    assert_eq!(strip_links("[提交](https://example.com/1)"), "提交");
    assert_eq!(strip_links("[1208794](https://example.com/1)"), "");
    assert_eq!(strip_links("无链接"), "无链接");
}

#[test]
fn validates_version_segments() {
    assert!(valid_version("0.3.1"));
    assert!(valid_version("1.0.10"));
    for bad in ["", ".", "..", ".1", "1.", "1..2", "0.3.1-beta", "../0.4.0"] {
        assert!(!valid_version(bad), "{bad}");
    }
}
