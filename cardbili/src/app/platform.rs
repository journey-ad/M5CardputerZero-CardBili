use super::input::InputEvent;
#[cfg(feature = "desktop")]
use super::input::{Dir, Key};
use super::*;
#[cfg(not(feature = "desktop"))]
use memmap2::MmapOptions;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::PhysicalSize;
#[cfg(not(feature = "desktop"))]
use std::fs::{File, OpenOptions};
use std::rc::Rc;

const FB_BYTES: usize = (WIDTH as usize) * (HEIGHT as usize) * 2;

struct AppPlatform {
    window: Rc<MinimalSoftwareWindow>,
}
impl Platform for AppPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn click_interval(&self) -> Duration {
        // 界面使用单击和长按，每次按下独立处理
        Duration::ZERO
    }
}

/// 桌面预览：把窗口按键映射为与真机一致的强类型按键
#[cfg(feature = "desktop")]
fn desktop_key(k: minifb::Key) -> Option<Key> {
    use minifb::Key as K;
    Some(match k {
        K::Left | K::Z => Key::Dir(Dir::Left),
        K::Right | K::C => Key::Dir(Dir::Right),
        K::Up | K::F => Key::Dir(Dir::Up),
        K::Down | K::X => Key::Dir(Dir::Down),
        K::PageUp => Key::PageUp,
        K::PageDown => Key::PageDown,
        K::Enter => Key::Enter,
        K::Space => Key::Space,
        K::Escape => Key::Esc,
        K::Backspace => Key::Backspace,
        K::Tab => Key::Tab,
        K::Key1 => Key::Char('1'),
        K::Key2 => Key::Char('2'),
        K::Key3 => Key::Char('3'),
        K::Key4 => Key::Slot(0),
        K::Key5 => Key::Slot(1),
        K::Key6 => Key::Slot(2),
        K::Key7 => Key::Slot(3),
        K::Key8 => Key::Slot(4),
        K::Q => Key::Char('q'),
        K::W => Key::Char('w'),
        K::E => Key::Char('e'),
        K::A => Key::Char('a'),
        K::V => Key::Char('v'),
        K::B => Key::Char('b'),
        K::D => Key::Char('d'),
        K::R => Key::Char('r'),
        K::L => Key::Char('l'),
        K::H => Key::Char('h'),
        K::U => Key::Char('u'),
        K::P => Key::Char('p'),
        K::M => Key::Char('m'),
        K::J => Key::Char('j'),
        K::K => Key::Char('k'),
        K::S => Key::Char('s'),
        _ => return None,
    })
}

/// 桌面预览：提取搜索打字态的可打印字符
#[cfg(feature = "desktop")]
fn desktop_text(k: minifb::Key, shift: bool) -> Option<char> {
    use minifb::Key as K;
    let letter = match k {
        K::A => Some('a'), K::B => Some('b'), K::C => Some('c'), K::D => Some('d'),
        K::E => Some('e'), K::F => Some('f'), K::G => Some('g'), K::H => Some('h'),
        K::I => Some('i'), K::J => Some('j'), K::K => Some('k'), K::L => Some('l'),
        K::M => Some('m'), K::N => Some('n'), K::O => Some('o'), K::P => Some('p'),
        K::Q => Some('q'), K::R => Some('r'), K::S => Some('s'), K::T => Some('t'),
        K::U => Some('u'), K::V => Some('v'), K::W => Some('w'), K::X => Some('x'),
        K::Y => Some('y'), K::Z => Some('z'),
        _ => None,
    };
    if let Some(ch) = letter {
        return Some(if shift { ch.to_ascii_uppercase() } else { ch });
    }
    Some(match k {
        K::Key0 => '0', K::Key1 => '1', K::Key2 => '2', K::Key3 => '3', K::Key4 => '4',
        K::Key5 => '5', K::Key6 => '6', K::Key7 => '7', K::Key8 => '8', K::Key9 => '9',
        K::Space => ' ',
        K::Minus => if shift { '_' } else { '-' },
        K::Equal => if shift { '+' } else { '=' },
        K::Period => '.',
        K::Slash => '/',
        K::Semicolon => if shift { ':' } else { ';' },
        _ => return None,
    })
}

pub(super) struct Display {
    window: Rc<MinimalSoftwareWindow>,
    buffer: Vec<slint::platform::software_renderer::Rgb565Pixel>,
    #[cfg(not(feature = "desktop"))]
    fbmap: memmap2::MmapMut,
    #[cfg(not(feature = "desktop"))]
    fb_file: File,
    #[cfg(feature = "desktop")]
    win: minifb::Window,
    #[cfg(feature = "desktop")]
    dbuf: Vec<u32>,
    #[cfg(feature = "desktop")]
    input_tx: mpsc::Sender<InputEvent>,
    #[cfg(feature = "desktop")]
    scripted: Vec<InputEvent>,
    #[cfg(feature = "desktop")]
    script_idx: usize,
    #[cfg(feature = "desktop")]
    script_next: Instant,
    #[cfg(feature = "desktop")]
    prev_keys: HashSet<minifb::Key>,
    #[cfg(feature = "desktop")]
    pointer_down: bool,
    #[cfg(feature = "desktop")]
    pointer_position: Option<(f32, f32)>,
    #[cfg(feature = "desktop")]
    mouse_slot: Option<u8>,
    #[cfg(feature = "desktop")]
    hold_key: Option<Key>,
    #[cfg(feature = "desktop")]
    hold_ms: u64,
    #[cfg(feature = "desktop")]
    hold_started: bool,
    #[cfg(feature = "desktop")]
    hold_release: Option<Instant>,
}

impl Display {
    pub(super) fn new(input_tx: mpsc::Sender<InputEvent>) -> Self {
        #[cfg(not(feature = "desktop"))]
        let fb_path = launch::fb_device();
        #[cfg(not(feature = "desktop"))]
        let kb_path = launch::kb_device();

        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        window.set_size(PhysicalSize::new(WIDTH, HEIGHT));
        crate::fonts::register(window.as_ref());
        slint::platform::set_platform(Box::new(AppPlatform {
            window: window.clone(),
        }))
        .expect("set_platform");

        #[cfg(not(feature = "desktop"))]
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&fb_path)
            .expect("open fb");
        #[cfg(not(feature = "desktop"))]
        let fbmap = unsafe {
            MmapOptions::new()
                .len(FB_BYTES)
                .map_mut(&file)
                .expect("mmap fb")
        };

        #[cfg(feature = "desktop")]
        let win = minifb::Window::new(
            "CardBili 320x170",
            WIDTH as usize,
            HEIGHT as usize,
            minifb::WindowOptions {
                scale: minifb::Scale::X2,
                resize: false,
                ..Default::default()
            },
        )
        .expect("创建预览窗口失败");
        #[cfg(feature = "desktop")]
        let dbuf: Vec<u32> = vec![0; (WIDTH * HEIGHT) as usize];

        #[cfg(not(feature = "desktop"))]
        input::evdev::spawn_keys(kb_path, input_tx);
        #[cfg(feature = "desktop")]
        let scripted = launch::scripted_keys();
        #[cfg(feature = "desktop")]
        let script_idx = 0usize;
        #[cfg(feature = "desktop")]
        let script_next = Instant::now() + Duration::from_millis(900);
        #[cfg(feature = "desktop")]
        let prev_keys: HashSet<minifb::Key> = HashSet::new();
        #[cfg(feature = "desktop")]
        let (hold_key, hold_ms) = launch::hold_key();
        #[cfg(feature = "desktop")]
        let hold_started = false;
        #[cfg(feature = "desktop")]
        let hold_release: Option<Instant> = None;

        let buffer = vec![slint::platform::software_renderer::Rgb565Pixel(0); FB_BYTES / 2];
        Self {
            window,
            buffer,
            #[cfg(not(feature = "desktop"))]
            fbmap,
            #[cfg(not(feature = "desktop"))]
            fb_file: file,
            #[cfg(feature = "desktop")]
            win,
            #[cfg(feature = "desktop")]
            dbuf,
            #[cfg(feature = "desktop")]
            input_tx,
            #[cfg(feature = "desktop")]
            scripted,
            #[cfg(feature = "desktop")]
            script_idx,
            #[cfg(feature = "desktop")]
            script_next,
            #[cfg(feature = "desktop")]
            prev_keys,
            #[cfg(feature = "desktop")]
            pointer_down: false,
            #[cfg(feature = "desktop")]
            pointer_position: None,
            #[cfg(feature = "desktop")]
            mouse_slot: None,
            #[cfg(feature = "desktop")]
            hold_key,
            #[cfg(feature = "desktop")]
            hold_ms,
            #[cfg(feature = "desktop")]
            hold_started,
            #[cfg(feature = "desktop")]
            hold_release,
        }
    }

    pub(super) fn poll_keys(&mut self, _emulate_bottom_bar: bool) {
        #[cfg(feature = "desktop")]
        if let Some((x, y)) = self.win.get_mouse_pos(minifb::MouseMode::Clamp) {
            use slint::platform::{PointerEventButton, WindowEvent};
            let position = slint::LogicalPosition::new(x, y);
            if self.pointer_position != Some((x, y)) {
                self.pointer_position = Some((x, y));
                let _ = self.input_tx.send(InputEvent::Pointer);
                self.window
                    .window()
                    .dispatch_event(WindowEvent::PointerMoved { position });
            }
            let down = self.win.get_mouse_down(minifb::MouseButton::Left);
            if down != self.pointer_down {
                if down && _emulate_bottom_bar {
                    if let Some(slot) = crate::desktop_shim::bottom_bar_slot(x, y, HEIGHT as f32) {
                        self.mouse_slot = Some(slot);
                        let _ = self.input_tx.send(InputEvent::Press(Key::Slot(slot)));
                    }
                } else if let Some(slot) = self.mouse_slot.take() {
                    let _ = self.input_tx.send(InputEvent::Release(Key::Slot(slot)));
                }
                let _ = self.input_tx.send(InputEvent::Pointer);
                let event = if down {
                    WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    }
                } else {
                    WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    }
                };
                self.window.window().dispatch_event(event);
                self.pointer_down = down;
            }
            if let Some((delta_x, delta_y)) = self.win.get_scroll_wheel() {
                self.window.window().dispatch_event(WindowEvent::PointerScrolled {
                    position,
                    delta_x: delta_x * 22.0,
                    delta_y: delta_y * 22.0,
                });
            }
        }

        #[cfg(feature = "desktop")]
        if self.script_idx < self.scripted.len() && Instant::now() >= self.script_next {
            let _ = self.input_tx.send(self.scripted[self.script_idx].clone());
            self.script_idx += 1;
            self.script_next = Instant::now() + Duration::from_millis(700);
        }
        #[cfg(feature = "desktop")]
        if let Some(hk) = self.hold_key {
            if !self.hold_started && self.scripted.is_empty() && Instant::now() >= self.script_next
            {
                let _ = self.input_tx.send(InputEvent::Press(hk));
                self.hold_started = true;
                self.hold_release = Some(Instant::now() + Duration::from_millis(self.hold_ms));
            }
        }
        #[cfg(feature = "desktop")]
        if let Some(rt) = self.hold_release {
            if Instant::now() >= rt {
                if let Some(hk) = self.hold_key {
                    let _ = self.input_tx.send(InputEvent::Release(hk));
                }
                self.hold_release = None;
            }
        }
        #[cfg(feature = "desktop")]
        {
            let cur: HashSet<minifb::Key> = self.win.get_keys().into_iter().collect();
            for key in cur.iter() {
                if !self.prev_keys.contains(key) {
                    let shift = cur.contains(&minifb::Key::LeftShift)
                        || cur.contains(&minifb::Key::RightShift);
                    let mapped = desktop_key(*key).map(|mapped| {
                        if mapped == Key::Tab && shift {
                            Key::Backtab
                        } else {
                            mapped
                        }
                    });
                    if let Some(ch) = desktop_text(*key, shift) {
                        let _ = self.input_tx.send(InputEvent::TextPress { key: mapped, ch });
                    } else if let Some(mapped) = mapped {
                        let _ = self.input_tx.send(InputEvent::Press(mapped));
                    }
                }
            }
            for key in self.prev_keys.iter() {
                if !cur.contains(key) {
                    if let Some(released) = desktop_key(*key).filter(|k| k.tracks_release()) {
                        let _ = self.input_tx.send(InputEvent::Release(released));
                    }
                }
            }
            self.prev_keys = cur;
        }
    }

    pub(super) fn render(&mut self) -> bool {
        slint::platform::update_timers_and_animations();
        let redrawn = self.window.draw_if_needed(|r| {
            let _ = r.render(&mut self.buffer, WIDTH as usize);
        });
        if redrawn {
            #[cfg(not(feature = "desktop"))]
            {
                let out = unsafe {
                    std::slice::from_raw_parts(self.buffer.as_ptr() as *const u8, FB_BYTES)
                };
                self.fbmap[..FB_BYTES].copy_from_slice(out);
                // 完整帧写入后提交给显示驱动
                if let Err(error) = self.fb_file.sync_data() {
                    // 单次提交失败不影响后续渲染，下一帧继续重试
                    eprintln!("提交显示帧失败: {error}");
                }
            }
            #[cfg(feature = "desktop")]
            {
                for (i, px) in self.buffer.iter().enumerate() {
                    let v = px.0;
                    let r = ((v >> 11) & 0x1f) as u32 * 255 / 31;
                    let g = ((v >> 5) & 0x3f) as u32 * 255 / 63;
                    let b = (v & 0x1f) as u32 * 255 / 31;
                    self.dbuf[i] = (r << 16) | (g << 8) | b;
                }
                if self
                    .win
                    .update_with_buffer(&self.dbuf, WIDTH as usize, HEIGHT as usize)
                    .is_err()
                {
                    return false;
                }
            }
        }

        #[cfg(feature = "desktop")]
        if !redrawn {
            self.win.update();
        }
        #[cfg(feature = "desktop")]
        {
            self.win.is_open()
        }
        #[cfg(not(feature = "desktop"))]
        {
            true
        }
    }
}
