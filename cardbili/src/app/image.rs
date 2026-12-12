use slint::Rgb8Pixel;

/// 把 RGB 字节打包成像素缓冲，可在工作线程构造后交给 UI 线程
pub(crate) fn rgb_buffer(w: u32, h: u32, raw: &[u8]) -> slint::SharedPixelBuffer<Rgb8Pixel> {
    let mut pb = slint::SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    for (pixel, channels) in pb.make_mut_slice().iter_mut().zip(raw.chunks_exact(3)) {
        *pixel = Rgb8Pixel {
            r: channels[0],
            g: channels[1],
            b: channels[2],
        };
    }
    pb
}

pub(in crate::app) fn raw_to_image(w: u32, h: u32, raw: &[u8]) -> slint::Image {
    slint::Image::from_rgb8(rgb_buffer(w, h, raw))
}

pub(in crate::app) fn make_placeholder() -> slint::Image {
    let mut pb = slint::SharedPixelBuffer::<Rgb8Pixel>::new(2, 2);
    for p in pb.make_mut_slice() {
        *p = Rgb8Pixel {
            r: 26,
            g: 33,
            b: 46,
        };
    }
    slint::Image::from_rgb8(pb)
}

pub(in crate::app) fn make_qr(url: &str) -> Option<slint::Image> {
    use qrcodegen::{QrCode, QrCodeEcc};
    let code = QrCode::encode_text(url, QrCodeEcc::Low).ok()?;
    let n = code.size();
    let quiet = 4usize;
    let total = n as usize + 2 * quiet;
    let scale = (118usize / total).max(1);
    let dim = (total * scale) as u32;
    let mut pb = slint::SharedPixelBuffer::<Rgb8Pixel>::new(dim, dim);
    {
        let sl = pb.make_mut_slice();
        for p in sl.iter_mut() {
            *p = Rgb8Pixel {
                r: 255,
                g: 255,
                b: 255,
            };
        }
        for y in 0..n {
            for x in 0..n {
                if code.get_module(x, y) {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = (x as usize + quiet) * scale + dx;
                            let py = (y as usize + quiet) * scale + dy;
                            if px < dim as usize && py < dim as usize {
                                sl[py * dim as usize + px] = Rgb8Pixel { r: 0, g: 0, b: 0 };
                            }
                        }
                    }
                }
            }
        }
    }
    Some(slint::Image::from_rgb8(pb))
}
