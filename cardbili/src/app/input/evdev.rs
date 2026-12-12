#[cfg(any(not(feature = "desktop"), test))]
use super::{Dir, Key};
#[cfg(not(feature = "desktop"))]
use super::InputEvent;
#[cfg(not(feature = "desktop"))]
use std::fs::File;
#[cfg(not(feature = "desktop"))]
use std::io::Read;
#[cfg(not(feature = "desktop"))]
use std::sync::mpsc;
#[cfg(not(feature = "desktop"))]
use std::thread;

#[cfg(any(not(feature = "desktop"), test))]
#[rustfmt::skip]
pub(in crate::app) fn code_key(code: u16) -> Option<Key> {
    Some(match code {
        103 | 33 => Key::Dir(Dir::Up),
        108 | 45 => Key::Dir(Dir::Down),
        105 | 44 => Key::Dir(Dir::Left),
        106 | 46 => Key::Dir(Dir::Right),
        104 => Key::PageUp,
        109 => Key::PageDown,
        28 => Key::Enter,
        57 => Key::Space,
        1 => Key::Esc,
        14 => Key::Backspace,
        15 => Key::Tab,
        5 | 40 => Key::Slot(0),
        6 | 41 => Key::Slot(1),
        7 | 43 => Key::Slot(2),
        8 | 51 => Key::Slot(3),
        9 | 52 => Key::Slot(4),
        2 | 26 => Key::Char('1'),
        3 | 27 => Key::Char('2'),
        4 | 39 => Key::Char('3'),
        10 | 53 => Key::Char('9'),
        11 | 94 => Key::Char('0'),
        16 => Key::Char('q'), 17 => Key::Char('w'), 18 => Key::Char('e'), 19 => Key::Char('r'),
        20 => Key::Char('t'), 21 => Key::Char('y'), 22 => Key::Char('u'), 23 => Key::Char('i'),
        24 => Key::Char('o'), 25 => Key::Char('p'), 30 => Key::Char('a'), 31 => Key::Char('s'),
        32 => Key::Char('d'),
        34 => Key::Char('g'), 35 => Key::Char('h'), 36 => Key::Char('j'), 37 => Key::Char('k'),
        38 => Key::Char('l'), 47 => Key::Char('v'), 48 => Key::Char('b'), 49 => Key::Char('n'),
        50 => Key::Char('m'),
        _ => return None,
    })
}

/// 将实体按键码映射为搜索打字态的可打印文本字符
#[cfg(any(not(feature = "desktop"), test))]
pub(in crate::app) fn code_text(code: u16, shift: bool) -> Option<char> {
    let ch = match code {
        2 | 26 => '1',
        3 | 27 => '2',
        4 | 39 => '3',
        5 | 40 => '4',
        6 | 41 => '5',
        7 | 43 => '6',
        8 | 51 => '7',
        9 | 52 => '8',
        10 | 53 => '9',
        11 | 94 => '0',
        12 => if shift { '_' } else { '-' },
        13 => if shift { '+' } else { '=' },
        57 => ' ',
        16 => 'q', 17 => 'w', 18 => 'e', 19 => 'r', 20 => 't',
        21 => 'y', 22 => 'u', 23 => 'i', 24 => 'o', 25 => 'p',
        30 => 'a', 31 => 's', 32 => 'd', 33 => 'f', 34 => 'g',
        35 => 'h', 36 => 'j', 37 => 'k', 38 => 'l',
        44 => 'z', 45 => 'x', 46 => 'c', 47 => 'v', 48 => 'b',
        49 => 'n', 50 => 'm',
        _ => return None,
    };
    Some(if shift && ch.is_ascii_alphabetic() {
        ch.to_ascii_uppercase()
    } else {
        ch
    })
}

#[cfg(not(feature = "desktop"))]
pub(in crate::app) fn spawn_keys(path: String, tx: mpsc::Sender<InputEvent>) {
    thread::spawn(move || {
        let mut buf = [0u8; 24];
        let mut esc_down: Option<std::time::Instant> = None;
        let mut shift = [false; 2];
        loop {
            let Ok(mut f) = File::open(&path) else {
                // 设备暂不可用，稍后重试
                thread::sleep(std::time::Duration::from_millis(500));
                continue;
            };
            loop {
                if f.read_exact(&mut buf).is_err() {
                    // 读取中断，重新打开设备后继续
                    break;
                }
                let ty = u16::from_le_bytes([buf[16], buf[17]]);
                let code = u16::from_le_bytes([buf[18], buf[19]]);
                let value = i32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]);
                if ty != 1 {
                    continue;
                }
                if code == 42 || code == 54 {
                    shift[usize::from(code == 54)] = value != 0;
                    continue;
                }
                // ESC 单独处理：短按返回，长按退出
                if code == 1 {
                    if value == 1 {
                        esc_down = Some(std::time::Instant::now());
                        if tx.send(InputEvent::EscDown).is_err() {
                            return;
                        }
                    } else if value == 0 {
                        let held = esc_down
                            .take()
                            .map(|t| t.elapsed().as_millis())
                            .unwrap_or(0);
                        if tx.send(InputEvent::EscUp).is_err() {
                            return;
                        }
                        let event = if held >= 2000 {
                            InputEvent::EscHold
                        } else {
                            InputEvent::Press(Key::Esc)
                        };
                        if tx.send(event).is_err() {
                            return;
                        }
                    }
                    continue;
                }
                if value == 1 {
                    let shift_down = shift.iter().any(|down| *down);
                    let key = code_key(code).map(|key| {
                        if key == Key::Tab && shift_down {
                            Key::Backtab
                        } else {
                            key
                        }
                    });
                    if let Some(ch) = code_text(code, shift_down) {
                        if tx.send(InputEvent::TextPress { key, ch }).is_err() {
                            return;
                        }
                    } else if let Some(key) = key {
                        if tx.send(InputEvent::Press(key)).is_err() {
                            return;
                        }
                    }
                } else if value == 0 {
                    // 松开事件用于结束长按操作
                    if let Some(key) = code_key(code).filter(|key| key.tracks_release()) {
                        if tx.send(InputEvent::Release(key)).is_err() {
                            return;
                        }
                    }
                }
            }
            thread::sleep(std::time::Duration::from_millis(200));
        }
    });
}
