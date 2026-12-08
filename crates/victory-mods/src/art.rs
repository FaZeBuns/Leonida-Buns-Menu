//! The Buns Menu panel painter: sunset chrome, the animated Buns banner,
//! selection bands and menu type.
//!
//! Pure pixels: it takes the menu's lines and returns RGBA. The panel uploads
//! the picture to the back buffer itself, so none of this depends on either
//! host's compositor.

use crate::menu::{Kind, Line};

const PINK: [u8; 3] = [255, 45, 149];

const ORANGE: [u8; 3] = [255, 138, 61];

const CYAN: [u8; 3] = [59, 232, 213];

const CREAM: [u8; 3] = [255, 243, 214];

const MUTED: [u8; 3] = [178, 160, 205];

const INK: [u8; 3] = [14, 6, 24];

/// Every colour the panel paints with this frame. The presets keep the stock
/// looks; `custom` takes the six named colours from the Settings page.
pub struct Palette {
    pub ink: [u8; 3],
    pub strip: [u8; 3],
    pub note_bg: [u8; 3],
    pub title: [u8; 3],
    pub header: [u8; 3],
    pub item: [u8; 3],
    pub selected_text: [u8; 3],
    pub readout: [u8; 3],
    pub note: [u8; 3],
    pub footer: [u8; 3],
    pub value: [u8; 3],
    pub sel: ([u8; 3], [u8; 3]),
    pub rule: ([u8; 3], [u8; 3]),
}

/// The named colours the Settings page offers.
fn named(name: &str) -> [u8; 3] {
    match name {
        "pink" => [255, 45, 149],
        "magenta" => [255, 60, 170],
        "orange" => [255, 138, 61],
        "gold" => [255, 205, 110],
        "lime" => [140, 255, 120],
        "cyan" => [59, 232, 213],
        "blue" => [80, 140, 255],
        "purple" => [140, 60, 255],
        "red" => [220, 40, 50],
        "white" => [236, 226, 245],
        _ => INK,
    }
}

fn pick(name: &'static str, fallback: &str) -> [u8; 3] {
    crate::menu::choice(name)
        .map(named)
        .unwrap_or_else(|| named(fallback))
}

fn lift(rgb: [u8; 3], amount: f32) -> [u8; 3] {
    blend(rgb, [255, 255, 255], amount)
}

pub fn palette() -> Palette {
    let theme = crate::menu::choice("menu.theme").unwrap_or("sunset");
    let (sel, rule, ink, text, header, readout, footer, value, note) = match theme {
        "vice" => (
            ([255, 60, 170], [255, 130, 220]),
            (CYAN, PINK),
            INK,
            [236, 226, 245],
            CREAM,
            CYAN,
            CREAM,
            CREAM,
            MUTED,
        ),
        "mono" => (
            ([198, 198, 208], [152, 152, 166]),
            ([206, 206, 218], [122, 122, 142]),
            [10, 10, 12],
            [232, 232, 236],
            [220, 220, 228],
            [210, 210, 220],
            [210, 210, 220],
            [200, 200, 210],
            [154, 154, 164],
        ),
        "custom" => {
            let text = pick("menu.color.text", "white");
            (
                (
                    pick("menu.color.sel.a", "orange"),
                    pick("menu.color.sel.b", "gold"),
                ),
                (
                    pick("menu.color.edge.a", "pink"),
                    pick("menu.color.edge.b", "orange"),
                ),
                pick("menu.color.ink", "ink"),
                text,
                pick("menu.color.header", "orange"),
                pick("menu.color.readout", "cyan"),
                pick("menu.color.footer", "gold"),
                pick("menu.color.value", "gold"),
                pick("menu.color.note", "white"),
            )
        }
        _ => (
            ([255, 150, 55], [255, 205, 110]),
            (PINK, ORANGE),
            INK,
            [236, 226, 245],
            [255, 196, 140],
            [216, 206, 230],
            [255, 214, 160],
            [255, 190, 120],
            MUTED,
        ),
    };
    let custom = theme == "custom";
    let mid = blend(sel.0, sel.1, 0.5);
    let luma = (i32::from(mid[0]) * 299 + i32::from(mid[1]) * 587 + i32::from(mid[2]) * 114) / 1000;
    let selected_text = if custom {
        pick(
            "menu.color.selected",
            if luma > 140 { "ink" } else { "white" },
        )
    } else if luma > 140 {
        [26, 12, 24]
    } else {
        CREAM
    };
    Palette {
        ink,
        strip: if custom {
            pick("menu.color.strip", "ink")
        } else {
            lift(ink, 0.10)
        },
        note_bg: lift(ink, 0.05),
        title: if custom {
            pick("menu.color.title", "white")
        } else {
            CREAM
        },
        header,
        item: text,
        selected_text,
        readout,
        note,
        footer,
        value,
        sel,
        rule,
    }
}

pub struct Layout {
    /// Left and top of the panel inside the picture.
    pub x0: i32,
    pub y0: i32,
    /// The panel's own size.
    pub panel_w: i32,
    pub panel_h: i32,
    /// Height of the banner band.
    pub header_h: i32,
    /// Pixels of air inside the panel.
    pub pad: i32,
    /// Distance between two rows.
    pub line_h: i32,
    /// The top of the first row of text.
    pub text_top: i32,
    /// The left edge of the text.
    pub left: i32,
    /// How many rows the lines wrap to.
    pub rows: usize,
    /// The dot size it settled on.
    pub scale: usize,
    /// Characters per row before the text wraps.
    pub columns: usize,
}

#[derive(Debug, Clone)]
pub struct Row {
    /// Index into the lines it was wrapped from.
    pub line: usize,
    pub text: String,
    pub right: String,
    pub kind: Kind,
}

pub fn hud_layout(lines: &[Line], scale: usize) -> Layout {
    let scale = scale.max(1);
    let pad = 8 * scale as i32;
    let line_h = 14 * scale as i32;
    let widest = lines
        .iter()
        .map(|l| l.text.chars().count())
        .max()
        .unwrap_or(1) as i32;
    // Room under the numbers for the frame rate's own trace.
    let graph_h = 30 * scale as i32;
    let panel_w = (widest * 7 * scale as i32 + 2 * pad).max(72 * scale as i32);
    let panel_h = lines.len().max(1) as i32 * line_h + 2 * pad + graph_h;
    Layout {
        x0: 0,
        y0: 0,
        panel_w,
        panel_h,
        header_h: 0,
        pad,
        line_h,
        text_top: pad,
        left: pad,
        rows: lines.len(),
        scale,
        columns: 200,
    }
}

/// The notification box: one line, no trace, no rules — just the ink, a thin
/// accent on the left and a hairline under it.
pub fn toast_layout(lines: &[Line], scale: usize) -> Layout {
    let scale = scale.max(1);
    let pad = 10 * scale as i32;
    let line_h = 14 * scale as i32;
    let widest = lines
        .iter()
        .map(|l| l.text.chars().count())
        .max()
        .unwrap_or(1) as i32;
    let panel_w = (widest * 7 * scale as i32 + 2 * pad).max(64 * scale as i32);
    let panel_h = lines.len().max(1) as i32 * line_h + 2 * pad;
    Layout {
        x0: 0,
        y0: 0,
        panel_w,
        panel_h,
        header_h: 0,
        pad,
        line_h,
        text_top: pad,
        left: pad,
        rows: lines.len(),
        scale,
        columns: 200,
    }
}

pub fn rasterise_toast(w: u32, h: u32, scale: usize) -> Vec<u8> {
    let (wi, hi) = (w as usize, h as usize);
    let mut px = vec![0u8; wi * hi * 4];
    if wi == 0 || hi == 0 {
        return px;
    }
    let scale = scale.max(1) as i32;
    fill(&mut px, wi, hi, 0, 0, w as i32, h as i32, INK, 0.78);
    let (from, to) = rule();
    fill(&mut px, wi, hi, 0, 0, 3 * scale, h as i32, from, 0.95);
    fill_gradient(
        &mut px,
        wi,
        hi,
        0,
        (h as i32 - scale).max(0),
        w as i32,
        scale,
        from,
        to,
        0.8,
    );
    px
}

pub fn rasterise_hud(w: u32, h: u32, samples: &[f32], rows: usize, scale: usize) -> Vec<u8> {
    let (wi, hi) = (w as usize, h as usize);
    let mut px = vec![0u8; wi * hi * 4];
    if wi == 0 || hi == 0 {
        return px;
    }
    let scale = scale.max(1) as i32;
    fill(&mut px, wi, hi, 0, 0, w as i32, h as i32, INK, 0.72);
    let (from, to) = rule();
    fill(&mut px, wi, hi, 0, 0, 4 * scale, h as i32, from, 0.95);
    fill_gradient(
        &mut px,
        wi,
        hi,
        0,
        h as i32 - 2 * scale,
        w as i32,
        2 * scale,
        from,
        to,
        0.95,
    );
    // The trace: the last ten seconds of frame rate, newest at the right.
    let pad = 8 * scale;
    let line_h = 14 * scale;
    let (gx, gw) = (pad, w as i32 - 2 * pad);
    let gy = pad + rows.max(1) as i32 * line_h + pad / 2;
    let gh = h as i32 - pad - gy;
    if gw <= 0 || gh <= 0 {
        return px;
    }
    // The top is the next whole 30 fps above the busiest sample, so the trace
    // does not breathe as the rate moves.
    let top = samples.iter().copied().fold(60.0f32, f32::max);
    let peak = ((top / 30.0).ceil() * 30.0).max(60.0);
    let value_y = |v: f32| gy + gh - ((v.clamp(0.0, peak) / peak) * gh as f32).round() as i32;
    // Dashed lines at every 30 fps below the top: the trace is read against
    // real numbers, not fractions of a box.
    let dash = (4 * scale).max(3);
    let mut mark = 30.0;
    while mark < peak {
        let y = value_y(mark);
        let mut x = gx;
        while x < gx + gw {
            fill(
                &mut px,
                wi,
                hi,
                x,
                y,
                dash.min(gx + gw - x),
                1,
                [255, 255, 255],
                0.11,
            );
            x += dash * 2;
        }
        mark += 30.0;
    }
    fill(&mut px, wi, hi, gx, gy + gh, gw, 1, from, 0.5);
    if samples.len() >= 2 {
        let step = gw as f32 / (samples.len() - 1).max(1) as f32;
        let thick = scale.max(1);
        // The wash under the line, brightest against it. Each column runs to
        // the next sample's edge, so neighbouring washes do not overlap.
        for (i, value) in samples.iter().enumerate() {
            let x = gx + (i as f32 * step).round() as i32;
            let next = if i + 1 < samples.len() {
                gx + ((i + 1) as f32 * step).round() as i32
            } else {
                gx + gw
            };
            let column = (next - x).max(1);
            let y = value_y(*value);
            let height = (gy + gh - y).max(1);
            fill(&mut px, wi, hi, x, y, column, height, from, 0.12);
            fill(
                &mut px,
                wi,
                hi,
                x,
                y,
                column,
                (thick * 2).min(height),
                from,
                0.12,
            );
        }
        let mut previous: Option<(i32, i32)> = None;
        for (i, value) in samples.iter().enumerate() {
            let x = gx + (i as f32 * step).round() as i32;
            let y = value_y(*value);
            if let Some((px0, py0)) = previous {
                // One column per pixel across, so the stroke costs a row of
                // pixels rather than a walk along its length.
                let dx = (x - px0).max(1);
                for s in 0..=dx {
                    let xx = px0 + s;
                    let yy = py0 + (y - py0) * s / dx;
                    fill(&mut px, wi, hi, xx, yy - thick, 1, thick * 2, to, 0.18);
                    fill(&mut px, wi, hi, xx, yy - thick / 2, 1, thick, to, 1.0);
                }
            }
            previous = Some((x, y));
        }
        // The sample now, marked at the right edge.
        if let Some((last_x, last_y)) = previous {
            let dot = (2 * scale).max(2);
            fill(
                &mut px,
                wi,
                hi,
                last_x - dot,
                last_y - dot,
                dot * 2,
                dot * 2,
                [255, 255, 255],
                0.9,
            );
        }
    }
    px
}

pub fn layout(width: u32, height: u32, lines: &[Line], unit: f32) -> Layout {
    let (w, h) = (width as i32, height as i32);
    // The picture *is* the panel: any inset here shows as a black frame.
    let x0 = 0;
    let y0 = 0;
    let panel_w = w.max(64);
    // The unit is a multiplier of the base menu size, not a whole step: 0.5 is
    // half the panel, 3 is three times it. Every measure rounds from it.
    let mut unit = unit.max(0.25);
    let tscale = crate::menu::text_scale().clamp(0.5, 2.0);
    // Only the list may widen the panel. The hint under the footer is a
    // sentence, not a column: counting it here made a long hint shrink every
    // row a step, which is the size jump that showed as the menu randomly
    // going smaller. Notes wrap instead.
    let longest = lines
        .iter()
        .filter(|line| line.kind != Kind::Note)
        .map(|line| line.text.chars().count())
        .max()
        .unwrap_or(1) as f32;
    while unit > 0.25 && (longest * 6.0 * tscale + 20.0) * unit > panel_w as f32 {
        unit = (unit - 0.25).max(0.25);
    }
    let pad = (7.0 * unit).round().max(1.0) as i32;
    let spacing = crate::menu::spacing_factor();
    let line_h = (17.0 * unit * tscale * spacing).round().max(5.0) as i32;
    // The band is the banner's own aspect, so the art fills it edge to edge:
    // nothing is letterboxed here, and the bake already holds the whole logo.
    let (fw, fh) = crate::banner::size();
    let header_factor = crate::menu::header_factor();
    let header_h = if fw > 0 && crate::menu::toggle("menu.banner") {
        ((panel_w * fh as i32 / fw as i32) as f32 * header_factor).round() as i32
    } else {
        0
    };
    let _ = h;
    // The value column is drawn against the right edge; the text wraps first.
    let widest_right = lines
        .iter()
        .map(|l| l.right.chars().count())
        .max()
        .unwrap_or(0) as i32;
    let char_w = (6.0 * unit * tscale).max(1.0);
    let right_col = if widest_right == 0 {
        0
    } else {
        ((widest_right as f32 + 2.0) * char_w) as i32
    };
    let columns = (((panel_w - 2 * pad - right_col) as f32) / char_w).max(8.0) as usize;
    let mut rows = 0usize;
    for (i, line) in lines.iter().enumerate() {
        let chars = line.text.chars().count();
        let mut height = if chars == 0 {
            1
        } else {
            chars.div_ceil(columns)
        };
        // The hint sits in a fixed two-row band under the footer, so moving
        // the cursor between a one-line and a two-line hint no longer changes
        // the panel's height.
        if i + 1 == lines.len() && line.kind == Kind::Note {
            height = height.max(2);
        }
        rows += height;
    }
    // Tight under the banner, a little more air beneath the last line.
    let text_top = header_h + pad / 2;
    let panel_h = (text_top + rows as i32 * line_h + pad / 2).max(line_h);
    let _ = h;
    Layout {
        x0,
        y0,
        panel_w,
        panel_h,
        header_h,
        pad,
        line_h,
        text_top,
        left: x0 + pad,
        rows,
        scale: unit.round().max(1.0) as usize,
        columns,
    }
}

/// The menu lines a panel of this height can draw without cutting a row off.
///
/// The panel is allowed to be at most `height - 24` pixels tall (the same cap
/// both renderers already applied). The menu keeps the cursor inside the
/// visible window, so moving onto a row near the bottom scrolls the list down
/// instead of hiding it below the panel edge.
///
/// Returns the lines, the first page entry drawn, and how many entries are in
/// the window. Click and hover mapping adds the first index back.
pub fn fitted_lines(panel_w: u32, height: u32, unit: f32) -> (Vec<Line>, usize, usize) {
    let all = crate::menu::lines();
    let max_height = (height as i32).saturating_sub(24).max(1);
    let probe = layout(panel_w, height, &all, unit);
    let available = (max_height - probe.text_top - probe.pad / 2) / probe.line_h.max(1);
    // The breadcrumb, footer, two-row hint and status line are not page
    // entries. Leave room for them before deciding how many entries fit.
    let mut max_entries = (available.max(1) as usize).saturating_sub(5).max(1);
    loop {
        let (lines, first, count) = crate::menu::scrolled_lines(max_entries);
        let lay = layout(panel_w, height, &lines, unit);
        if lay.panel_h <= max_height || max_entries <= 1 {
            return (lines, first, count);
        }
        max_entries -= 1;
    }
}

pub fn rasterise(width: u32, height: u32, lines: &[Line], unit: f32) -> Vec<u8> {
    rasterise_with(width, height, lines, unit, true)
}

pub fn rasterise_chrome(width: u32, height: u32, lines: &[Line], unit: f32) -> Vec<u8> {
    rasterise_with(width, height, lines, unit, false)
}

fn rasterise_with(width: u32, height: u32, lines: &[Line], unit: f32, paint_text: bool) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut px = vec![0u8; w * h * 4];
    if lines.is_empty() {
        return px;
    }
    // Everything below comes from the one layout, so the border, the bands and
    // the text all sit inside the picture that gets copied.
    let lay = layout(width, height, lines, unit);
    let (x0, y0) = (lay.x0, lay.y0);
    let panel_w = lay.panel_w;
    let panel_h = lay.panel_h;
    let header_h = lay.header_h;
    let scale = lay.scale;
    let pad = lay.pad as usize;
    let line_h = lay.line_h as usize;
    // Word wrap: a line longer than the panel becomes several rows, and the
    // value column rides the first of them.
    let rows = wrap(lines, lay.columns);
    let pal = palette();
    fill(
        &mut px,
        w,
        h,
        x0,
        y0,
        panel_w as i32,
        panel_h as i32,
        pal.ink,
        opacity(),
    );
    fill_gradient(
        &mut px,
        w,
        h,
        x0,
        y0 + header_h as i32,
        panel_w as i32,
        2 * scale as i32,
        pal.rule.0,
        pal.rule.1,
        0.95,
    );
    let text_top = lay.text_top;
    let last = rows.len().saturating_sub(1);
    for (i, row) in rows.iter().enumerate() {
        let (text, kind) = (&row.text, &row.kind);
        let y = text_top + (i * line_h) as i32;
        // The strips: a breadcrumb over the tabs, the build under the items.
        // They sit behind the typeface, which GDI draws into this picture after.
        match kind {
            Kind::Selected => {
                let (from, to) = pal.sel;
                fill_gradient(&mut px, w, h, x0, y, panel_w, line_h as i32, from, to, 0.95);
            }
            Kind::Header | Kind::Footer => {
                fill(&mut px, w, h, x0, y, panel_w, line_h as i32, pal.strip, 0.9);
                let (from, to) = pal.rule;
                let edge = if *kind == Kind::Header { y } else { y - 1 };
                fill_gradient(&mut px, w, h, x0, edge, panel_w, 1, from, to, 0.95);
            }
            Kind::Note if i == last && !text.is_empty() => {
                fill(
                    &mut px,
                    w,
                    h,
                    x0,
                    y,
                    panel_w,
                    line_h as i32,
                    pal.note_bg,
                    0.85,
                );
            }
            _ => {}
        }
        if paint_text {
            draw_text(
                &mut px,
                w,
                h,
                x0 + pad as i32,
                y,
                scale,
                colour(*kind),
                text,
            );
        }
    }
    px
}

pub fn wrap(lines: &[Line], columns: usize) -> Vec<Row> {
    let columns = columns.max(8);
    let mut rows = Vec::new();
    for (line, source) in lines.iter().enumerate() {
        if source.text.is_empty() {
            rows.push(Row {
                line,
                text: String::new(),
                right: source.right.clone(),
                kind: source.kind,
            });
            continue;
        }
        let mut rest: String = source.text.clone();
        let mut right = source.right.clone();
        while !rest.is_empty() {
            if rest.chars().count() <= columns {
                rows.push(Row {
                    line,
                    text: rest,
                    right: std::mem::take(&mut right),
                    kind: source.kind,
                });
                break;
            }
            let head: Vec<char> = rest.chars().take(columns).collect();
            let cut = head
                .iter()
                .rposition(|c| *c == ' ')
                .map(|at| at + 1)
                .unwrap_or(columns);
            let piece: String = rest.chars().take(cut).collect();
            rows.push(Row {
                line,
                text: piece.trim_end().to_owned(),
                right: std::mem::take(&mut right),
                kind: source.kind,
            });
            let tail: String = rest.chars().skip(cut).collect();
            rest = tail.trim_start().to_owned();
        }
    }
    rows
}

/// The value column and submenu marks, right-aligned in the same typeface.
pub fn draw_values(px: &mut [u8], w: usize, h: usize, lines: &[Line], unit: f32) {
    let lay = layout(w as u32, h as u32, lines, unit);
    let scale = lay.scale;
    let rows = wrap(lines, lay.columns);
    for (i, row) in rows.iter().enumerate() {
        if row.right.is_empty() {
            continue;
        }
        let y = lay.text_top + i as i32 * lay.line_h;
        let len = row.right.chars().count() as i32;
        let x = w as i32 - lay.pad - len * 6 * scale as i32;
        draw_text(px, w, h, x, y, scale, colour(row.kind), &row.right);
    }
}

fn colour(kind: Kind) -> [u8; 3] {
    let pal = palette();
    match kind {
        Kind::Title => pal.title,
        Kind::Header | Kind::Footer => pal.header,
        Kind::Item => pal.item,
        Kind::Selected => pal.selected_text,
        Kind::Readout => pal.readout,
        Kind::Note => pal.note,
    }
}

/// The typeface's colour for a line, shared with the GDI pass.
pub fn left_colour(kind: Kind) -> [u8; 3] {
    let pal = palette();
    match kind {
        Kind::Title => pal.title,
        Kind::Header => pal.header,
        Kind::Item => pal.item,
        Kind::Selected => pal.selected_text,
        Kind::Readout => pal.item,
        Kind::Note => pal.note,
        Kind::Footer => pal.footer,
    }
}

/// The colour of the value column, shared with the GDI pass.
pub fn right_colour(kind: Kind) -> [u8; 3] {
    let pal = palette();
    match kind {
        Kind::Selected => pal.selected_text,
        Kind::Readout => pal.readout,
        Kind::Header | Kind::Footer => pal.title,
        Kind::Note => pal.note,
        _ => pal.value,
    }
}

#[allow(clippy::too_many_arguments)]
fn fill(
    px: &mut [u8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let x1 = (x + rw).clamp(0, w as i32);
    let y1 = (y + rh).clamp(0, h as i32);
    let x0 = x.clamp(0, w as i32);
    let y0 = y.clamp(0, h as i32);
    let sa = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    for row in y0..y1 {
        for column in x0..x1 {
            let i = (row as usize * w + column as usize) * 4;
            let da = f32::from(px[i + 3]) / 255.0;
            let out_a = sa + da * inv;
            if out_a <= 0.0 {
                continue;
            }
            for (c, value) in rgb.iter().enumerate() {
                let src = f32::from(*value) * sa;
                let dst = f32::from(px[i + c]);
                px[i + c] = (src + dst * inv).min(255.0) as u8;
            }
            px[i + 3] = (out_a * 255.0).min(255.0) as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_gradient(
    px: &mut [u8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    from: [u8; 3],
    to: [u8; 3],
    alpha: f32,
) {
    if rw <= 0 || rh <= 0 {
        return;
    }
    let span = (rw - 1).max(1) as f32;
    for column in 0..rw {
        let t = column as f32 / span;
        fill(px, w, h, x + column, y, 1, rh, blend(from, to, t), alpha);
    }
}

pub fn draw_border(px: &mut [u8], w: usize, h: usize) {
    draw_border_scaled(px, w, h, 1.0);
}

/// Like [`draw_border`], with `scale` the window's share of the title's
/// output: Hydra draws the frame at the output size and the window scales it
/// down, so the overlay draws the same border that much thinner.
pub fn draw_border_scaled(px: &mut [u8], w: usize, h: usize, scale: f32) {
    if !crate::menu::toggle("menu.border") || w == 0 || h == 0 {
        return;
    }
    let t = seconds();
    let bw = ((crate::menu::border_width().max(1) as f32) * scale.max(0.0))
        .round()
        .max(1.0) as i32;
    let speed = crate::menu::border_speed();
    for i in 0..h as i32 {
        let shade = sunset(i as f32 / h as f32 + t * speed + 0.3);
        fill(px, w, h, 0, i, bw, 1, shade, 0.95);
        fill(px, w, h, w as i32 - bw, i, bw, 1, shade, 0.95);
    }
    for i in 0..w as i32 {
        let shade = sunset(i as f32 / w as f32 + t * speed);
        fill(px, w, h, i, 0, 1, bw, shade, 0.95);
        fill(px, w, h, i, h as i32 - bw, 1, bw, shade, 0.95);
    }
}

pub fn draw_particles(px: &mut [u8], w: usize, h: usize, header_h: usize) {
    if !crate::menu::toggle("menu.particles") || header_h == 0 || w == 0 || h == 0 {
        return;
    }
    let t = seconds();
    let pal = palette();
    let amount = crate::menu::particle_amount();
    let speed = crate::menu::particle_speed();
    for i in 0..amount {
        let seed = i.wrapping_mul(2_654_435_761) as usize;
        let drift = ((t * speed + i as f32).sin() * 6.0) as i32;
        let x = (seed / 7) % w;
        let y = ((seed / 97) % header_h) as i32;
        let y = (y + drift).clamp(0, header_h as i32 - 1);
        let twinkle = ((t * 2.0 + i as f32 * 1.7).sin() * 0.5 + 0.5) * 0.9;
        let shade = match i % 3 {
            0 => pal.rule.0,
            1 => pal.sel.1,
            _ => pal.title,
        };
        let size = if i % 5 == 0 { 3 } else { 2 };
        fill(px, w, h, x as i32, y, size, size, shade, twinkle);
    }
}

pub fn draw_header(px: &mut [u8], w: usize, h: usize, index: usize, band_h: usize) {
    if !crate::menu::toggle("menu.banner") {
        return;
    }
    let Some((fw, fh, frame)) = crate::banner::frame(index) else {
        return;
    };
    if fw == 0 || fh == 0 || w < 48 || h < 48 || band_h == 0 {
        return;
    }
    // Same inset as the panel, so the header sits inside its edge. The band is
    // the layout's reserved height, so Header height crops/stretches the art.
    let x0 = 0usize;
    let band_w = w;
    let art_h = band_h.min(h);
    if art_h == 0 {
        return;
    }
    // The band the layout reserved is exactly the banner's aspect: no bars.
    let y0 = 0;
    // Bilinear: the bake is bigger than the band, so this is a proper downscale
    // rather than a stretch of a tiny strip.
    let scale_x = fw as f32 / band_w as f32;
    let scale_y = fh as f32 / art_h as f32;
    for y in 0..art_h {
        let sy = (y as f32 + 0.5) * scale_y - 0.5;
        let y0s = sy.floor().max(0.0) as usize;
        let y1s = (y0s + 1).min(fh - 1);
        let ty = (sy - y0s as f32).clamp(0.0, 1.0);
        let out_row = (y0 + y) * w;
        for x in 0..band_w {
            let sx = (x as f32 + 0.5) * scale_x - 0.5;
            let x0s = sx.floor().max(0.0) as usize;
            let x1s = (x0s + 1).min(fw - 1);
            let tx = (sx - x0s as f32).clamp(0.0, 1.0);
            let mut c = [0f32; 4];
            for channel in 0..4 {
                let a = frame[(y0s * fw + x0s) * 4 + channel] as f32;
                let b = frame[(y0s * fw + x1s) * 4 + channel] as f32;
                let d = frame[(y1s * fw + x0s) * 4 + channel] as f32;
                let e = frame[(y1s * fw + x1s) * 4 + channel] as f32;
                c[channel] =
                    (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (d * (1.0 - tx) + e * tx) * ty;
            }
            let alpha = c[3] / 255.0;
            let to = (out_row + x0 + x) * 4;
            px[to] = (c[0] * alpha) as u8;
            px[to + 1] = (c[1] * alpha) as u8;
            px[to + 2] = (c[2] * alpha) as u8;
            px[to + 3] = c[3] as u8;
        }
    }
    let tint = crate::menu::banner_tint();
    if tint > 0.0 {
        fill(
            px,
            w,
            h,
            0,
            0,
            band_w as i32,
            art_h as i32,
            palette().ink,
            tint,
        );
    }
}

pub fn sunset(t: f32) -> [u8; 3] {
    let (a, b) = palette().rule;
    let stops = [a, blend(a, b, 0.5), b, a];
    let scaled = t.rem_euclid(1.0) * 3.0;
    let one = (scaled.floor() as usize).min(2);
    let f = scaled - one as f32;
    let (a, b) = (stops[one], stops[one + 1]);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * f) as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * f) as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * f) as u8,
    ]
}

/// The two ends of the animated rule, from the active palette.
pub fn rule() -> ([u8; 3], [u8; 3]) {
    palette().rule
}

pub fn opacity() -> f32 {
    match crate::menu::choice("menu.opacity") {
        Some("solid") => 0.97,
        Some("clear") => 0.62,
        _ => 0.86,
    }
}

fn seconds() -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f32()
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    px: &mut [u8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    scale: usize,
    rgb: [u8; 3],
    text: &str,
) {
    let step = (6 * scale) as i32;
    let mut at = x;
    for c in text.chars() {
        let glyph = glyph(c.to_ascii_uppercase());
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                fill(
                    px,
                    w,
                    h,
                    at + (col * scale) as i32,
                    y + (row * scale) as i32,
                    scale as i32,
                    scale as i32,
                    rgb,
                    1.0,
                );
            }
        }
        at += step;
    }
}

fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '=' => [0, 0, 0x1F, 0, 0x1F, 0, 0],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0, 0x04],
        '*' => [0, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0],
        _ => [0; 7],
    }
}

fn blend(from: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mut out = [0u8; 3];
    for c in 0..3 {
        let a = f32::from(from[c]);
        let b = f32::from(to[c]);
        out[c] = (a + (b - a) * t).round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod dump {
    /// Renders the panel to a raw file so the picture can be looked at without
    /// launching the title: MODART_DUMP=1 cargo test -p victory-gpu dump_panel
    #[test]
    fn dump_panel() {
        if std::env::var_os("MODART_DUMP").is_none() {
            return;
        }
        crate::menu::install_default();
        let lines = crate::menu::lines();
        let w = 660u32;
        let unit = 1.5f32;
        let lay = super::layout(w, 1080, &lines, unit);
        let h = lay.panel_h as u32;
        let mut px = super::rasterise(w, h, &lines, unit);
        super::draw_values(&mut px, w as usize, h as usize, &lines, unit);
        super::draw_header(
            &mut px,
            w as usize,
            h as usize,
            0,
            lay.header_h.max(0) as usize,
        );
        super::draw_particles(
            &mut px,
            w as usize,
            h as usize,
            lay.header_h.max(0) as usize,
        );
        super::draw_border(&mut px, w as usize, h as usize);
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("modart.rgba"), &px).unwrap();
        std::fs::write(dir.join("modart.size"), format!("{w} {h}")).unwrap();
    }
}

#[cfg(test)]
mod walk {
    use crate::keys::Key;
    use crate::menu;

    /// Opens every page and submenu, drawing each, the way the panel does.
    #[test]
    fn walk_pages() {
        menu::install_default();
        menu::key(Key::F8);
        for step in 0..40 {
            let lines = menu::lines();
            let w = 990u32;
            let unit = 1.5f32;
            let lay = super::layout(w, 1080, &lines, unit);
            let h = (lay.panel_h as u32).min(1056);
            let mut px = super::rasterise(w, h, &lines, unit);
            super::draw_values(&mut px, w as usize, h as usize, &lines, unit);
            assert_eq!(px.len(), (w * h * 4) as usize);
            if step % 2 == 0 {
                menu::key(Key::Enter);
            } else {
                menu::key(Key::Down);
            }
        }
        menu::key(Key::Esc);
    }
}

#[cfg(test)]
mod sizing {
    use super::*;

    fn line(text: &str, kind: Kind) -> Line {
        Line {
            text: text.to_owned(),
            right: String::new(),
            kind,
        }
    }

    /// The hint is a sentence under the list; a long one used to step the whole
    /// panel down a size. Both hints must lay out at the same type size.
    #[test]
    fn a_long_hint_does_not_shrink_the_panel() {
        let base = vec![
            line("Home", Kind::Header),
            line("Close panel", Kind::Item),
            line("v0.5.4", Kind::Footer),
        ];
        let mut short = base.clone();
        short.push(line(
            "The player, and where the title keeps them",
            Kind::Note,
        ));
        let mut long = base;
        long.push(line(
            "Outfits, naked/strip clothes toggle, model changer & ped spawner",
            Kind::Note,
        ));
        let a = layout(756, 1080, &short, 2.0);
        let b = layout(756, 1080, &long, 2.0);
        assert_eq!(a.line_h, b.line_h, "the hint must not shrink the type");
        assert_eq!(a.panel_h, b.panel_h, "the hint must not resize the panel");
    }
}
