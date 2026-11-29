"""Ports pavl's FPS HUD into the Hydra mod panel: shared GDI pass, HUD panel."""

import pathlib

p = pathlib.Path("crates/victory-gpu/src/host/modpanel.rs")
s = p.read_text(encoding="utf-8")

start = s.index("/// Draws the typeface into the RGBA picture with GDI")
end = s.index("/// One picture's buffers")

new = r'''/// GDI typeface into the RGBA picture: Bahnschrift SemiBold, the left column
/// and the right-aligned values, in the row kinds' colours.
fn gdi_rows(picture: &mut [u8], w: u32, h: u32, rows: &[modart::Row], lay: &modart::Layout) {
    // SAFETY: a private memory DC and a DIB of our own; every handle checked.
    unsafe {
        let screen = CreateCompatibleDC(None);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut local = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Ok(dib) = CreateDIBSection(Some(screen), &local, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                let target =
                    std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
                for i in (0..(w * h * 4) as usize).step_by(4) {
                    target[i] = picture[i + 2];
                    target[i + 1] = picture[i + 1];
                    target[i + 2] = picture[i];
                    target[i + 3] = 255;
                }
                let previous = SelectObject(screen, dib.into());
                let face: Vec<u16> = "Bahnschrift SemiBold\u{0}".encode_utf16().collect();
                let font = CreateFontW(
                    -(lay.line_h * 3 / 4),
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_TT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                    PCWSTR(face.as_ptr()),
                );
                let old_font = SelectObject(screen, font.into());
                SetBkMode(screen, TRANSPARENT);
                let right_x = w as i32 - lay.pad;
                for (i, row) in rows.iter().enumerate() {
                    let y = lay.text_top + i as i32 * lay.line_h;
                    if !row.text.is_empty() {
                        let wide: Vec<u16> = row.text.encode_utf16().collect();
                        SetTextColor(screen, colourref(left_colour(row.kind)));
                        let _ = TextOutW(screen, lay.left, y, &wide);
                    }
                    if !row.right.is_empty() {
                        let wide: Vec<u16> = row.right.encode_utf16().collect();
                        let mut extent = SIZE::default();
                        let _ = GetTextExtentPoint32W(screen, &wide, &mut extent);
                        SetTextColor(screen, colourref(right_colour(row.kind)));
                        let _ = TextOutW(screen, right_x - extent.cx, y, &wide);
                    }
                }
                SelectObject(screen, old_font);
                let _ = DeleteObject(font.into());
                for i in (0..(w * h * 4) as usize).step_by(4) {
                    picture[i] = target[i + 2];
                    picture[i + 1] = target[i + 1];
                    picture[i + 2] = target[i];
                    picture[i + 3] = 255;
                }
                SelectObject(screen, previous);
                let _ = DeleteObject(dib.into());
            }
        }
        let _ = DeleteDC(screen);
    }
}

/// The menu's own type pass: wrap the panel's lines, then draw them.
fn paint_text(picture: &mut [u8], w: u32, h: u32, lines: &[victory_mods::menu::Line], unit: f32) {
    let lay = modart::layout(w, h, lines, unit);
    let rows = modart::wrap(lines, lay.columns);
    gdi_rows(picture, w, h, &rows, &lay);
}

/// Turns an RGBA picture into one upload's worth of pixels, in swap chain order.
fn picture_bytes(picture: &[u8], w: u32, h: u32, pitch: u32, order: [usize; 3]) -> Vec<u8> {
    let mut pixels = vec![0u8; pitch as usize * h as usize];
    for (row, chunk) in picture.chunks_exact(w as usize * 4).enumerate() {
        let to = row * pitch as usize;
        for (x, px) in chunk.chunks_exact(4).enumerate() {
            let spot = to + x * 4;
            pixels[spot] = px[order[0]];
            pixels[spot + 1] = px[order[1]];
            pixels[spot + 2] = px[order[2]];
            pixels[spot + 3] = 255;
        }
    }
    pixels
}

'''

s = s[:start] + new + s[end:]

old_upload = '''            let mut pixels = vec![0u8; surface.pitch as usize * panel_h as usize];
            for (row, chunk) in picture.chunks_exact(panel_w as usize * 4).enumerate() {
                let to = row * surface.pitch as usize;
                for (x, px) in chunk.chunks_exact(4).enumerate() {
                    let spot = to + x * 4;
                    pixels[spot] = px[order[0]];
                    pixels[spot + 1] = px[order[1]];
                    pixels[spot + 2] = px[order[2]];
                    pixels[spot + 3] = 255;
                }
            }
            surface.write(&pixels);'''
new_upload = '''            let pixels = picture_bytes(&picture, panel_w, panel_h, surface.pitch, order);
            surface.write(&pixels);'''
assert old_upload in s
s = s.replace(old_upload, new_upload, 1)

hud = r'''

/// The FPS box pavl draws: dark plate, accent rule, ten seconds of trace and
/// three lines of type. Its own buffers, so it never touches the menu's.
pub(super) struct HudPanel {
    surface: Option<Surface>,
    retired: Vec<Surface>,
    painted: Option<String>,
    history: Vec<f32>,
    frames: u32,
    since: std::time::Instant,
    seq: u64,
}

impl HudPanel {
    pub(super) fn new() -> HudPanel {
        HudPanel {
            surface: None,
            retired: Vec::new(),
            painted: None,
            history: Vec::new(),
            frames: 0,
            since: std::time::Instant::now(),
            seq: 0,
        }
    }

    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        if victory_mods::menu::visible() || !victory_mods::menu::toggle("overlay.fps") {
            return;
        }
        let Some(order) = swap_order(format) else { return };
        self.frames += 1;
        let elapsed = self.since.elapsed();
        if elapsed >= std::time::Duration::from_millis(200) {
            let fps = self.frames as f32 / elapsed.as_secs_f32().max(0.001);
            self.frames = 0;
            self.since = std::time::Instant::now();
            self.history.push(fps);
            // Ten seconds of it, five samples a second.
            if self.history.len() > 50 {
                self.history.remove(0);
            }
            self.seq += 1;
        }
        let fps = self.history.last().copied().unwrap_or(0.0);
        if fps <= 0.0 {
            return;
        }
        let ms = 1000.0 / fps;
        let lowest = self.history.iter().copied().fold(f32::MAX, f32::min);
        let highest = self.history.iter().copied().fold(0.0f32, f32::max);
        let average = self.history.iter().sum::<f32>() / self.history.len().max(1) as f32;
        let scale = match victory_mods::menu::choice("overlay.size") {
            Some("small") => 2,
            Some("large") => 4,
            Some("extra large") => 6,
            _ => 3,
        };
        let lines = vec![
            victory_mods::menu::Line {
                text: format!("{fps:.0} FPS"),
                right: String::new(),
                kind: Kind::Title,
            },
            victory_mods::menu::Line {
                text: format!("FRAME {ms:.1} MS"),
                right: String::new(),
                kind: Kind::Note,
            },
            victory_mods::menu::Line {
                text: format!("AVG {average:.0}  MIN {lowest:.0}  MAX {highest:.0}"),
                right: String::new(),
                kind: Kind::Note,
            },
        ];
        let lay = modart::hud_layout(&lines, scale);
        let w = lay.panel_w.max(1) as u32;
        let h = lay.panel_h.max(1) as u32;
        let size = (w, h);
        let stale = self
            .surface
            .as_ref()
            .map(|s| s.size != size || s.format != format)
            .unwrap_or(true);
        if stale {
            if let Some(old) = self.surface.take() {
                self.retired.push(old);
            }
            self.surface = Surface::new(host, size, format);
            self.painted = None;
        }
        let Some(surface) = self.surface.as_mut() else { return };
        let key = format!("{}/{}", lay.scale, self.seq);
        if self.painted.as_deref() != Some(key.as_str()) {
            let mut picture = modart::rasterise_hud(w, h, &self.history, lines.len(), lay.scale);
            let rows: Vec<modart::Row> = lines
                .iter()
                .map(|line| modart::Row {
                    line: 0,
                    text: line.text.clone(),
                    right: String::new(),
                    kind: line.kind,
                })
                .collect();
            gdi_rows(&mut picture, w, h, &rows, &lay);
            let pixels = picture_bytes(&picture, w, h, surface.pitch, order);
            surface.write(&pixels);
            self.painted = Some(key);
        }
        let margin = 18;
        let (x, y) = match victory_mods::menu::choice("overlay.corner") {
            Some("top right") => (width as i32 - w as i32 - margin, margin),
            Some("bottom left") => (margin, height as i32 - h as i32 - margin),
            Some("bottom right") => (
                width as i32 - w as i32 - margin,
                height as i32 - h as i32 - margin,
            ),
            _ => (margin, margin),
        };
        surface.copy(&list.list, back, (x.max(0), y.max(0)), h, (width, height));
    }
}
'''
s = s.rstrip() + hud
p.write_text(s, encoding="utf-8")
print("hud panel added")

r = pathlib.Path("crates/victory-gpu/src/host.rs")
hs = r.read_text(encoding="utf-8")
hs = hs.replace("    modpanel: modpanel::ModPanel,\n}", "    modpanel: modpanel::ModPanel,\n    hud: modpanel::HudPanel,\n}", 1)
hs = hs.replace(
    "                modpanel: modpanel::ModPanel::new(),",
    "                modpanel: modpanel::ModPanel::new(),\n                hud: modpanel::HudPanel::new(),",
    1,
)
hs = hs.replace(
    "            p.menu.draw_fps(self, copy, &back, (width, height), format);\n            p.modpanel.draw(self, copy, &back, (width, height), format);",
    "            p.hud.draw(self, copy, &back, (width, height), format);\n            p.modpanel.draw(self, copy, &back, (width, height), format);",
    1,
)
r.write_text(hs, encoding="utf-8")
print("host wired")
