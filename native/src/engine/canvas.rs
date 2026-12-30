//! Zeichenfläche für das, was in den Szenen über `getContext("2d")` läuft: Zeichenvorlagen, Haustier, Uhr, Effekte.
use super::text::Coverage;
use std::rc::Rc;
use tiny_skia::*;

/// Ein aufgestempeltes Bild: Nummer der Vorlage, Lage und Deckkraft
#[derive(Clone, Copy)]
pub struct Sprite { pub src: i32, pub t: Transform, pub alpha: f32 }
/// `list`: Große Flächen, die jedes Bild geleert und nur mit Vorlagen bestempelt werden (Regen, Schnee, Nebel),
/// merken sich die Stempel. Zeichnen darf sie die Grafikkarte; `data` bleibt dabei leer.
pub struct Canvas { pub w: u32, pub h: u32, pub data: Vec<u8>, pub changed: bool, pub list: Option<Vec<Sprite>>, clips: Vec<Rc<Mask>> }

pub enum Style { Color([u8; 4]), Gradient(Rc<Gradient>) }
pub struct Gradient { pub radial: bool, pub p: [f32; 6], pub stops: Vec<(f32, [u8; 4])> }

pub struct Paint2 { pub style: Style, pub alpha: f32, pub blend: BlendMode, pub clip: usize, pub m: [f32; 6], pub blur: f32, pub shadow: [u8; 4], pub smooth: bool }

pub fn blend(id: u32) -> BlendMode {
    use BlendMode::*;
    [SourceOver, Multiply, Screen, Plus, DestinationOut, DestinationOver, SourceAtop, SourceIn, SourceOut, DestinationIn, Xor, Source, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight, SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity]
        .get(id as usize).copied().unwrap_or(SourceOver)
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas { let (w, h) = (w.clamp(1, 16384), h.clamp(1, 16384)); Canvas { w, h, data: vec![0; (w * h * 4) as usize], changed: true, list: None, clips: vec![] } }
    pub fn from_rgba(w: u32, h: u32, mut data: Vec<u8>) -> Canvas { for p in data.chunks_exact_mut(4) { premul(p); } Canvas { w, h, data, changed: true, list: None, clips: vec![] } }
    fn px(&mut self) -> PixmapMut<'_> { self.changed = true; PixmapMut::from_bytes(&mut self.data, self.w, self.h).unwrap() }
    fn clip(&self, id: usize) -> Option<Rc<Mask>> { if id == 0 { None } else { self.clips.get(id - 1).cloned() } }
    pub fn drop_clips(&mut self) { self.clips.clear(); }

    fn shader<'a>(p: &Paint2) -> Shader<'a> {
        let col = |c: [u8; 4]| Color::from_rgba8(c[0], c[1], c[2], (c[3] as f32 * p.alpha + 0.5) as u8);
        match &p.style {
            Style::Color(c) => Shader::SolidColor(col(*c)),
            Style::Gradient(g) => {
                let stops: Vec<_> = g.stops.iter().map(|s| GradientStop::new(s.0, col(s.1))).collect(); let last = g.stops.last().map_or([0; 4], |s| s.1); let t = ts(p.m);
                let s = if g.radial { RadialGradient::new(Point::from_xy(g.p[0], g.p[1]), Point::from_xy(g.p[3], g.p[4]), g.p[5].max(0.001), stops, SpreadMode::Pad, t) }
                        else { LinearGradient::new(Point::from_xy(g.p[0], g.p[1]), Point::from_xy(g.p[3], g.p[4]), stops, SpreadMode::Pad, t) };
                s.unwrap_or(Shader::SolidColor(col(last)))
            }
        }
    }
    /// pts: schon umgerechnete Punkte als [Art, x, y, …]; Art 0 = Anfang, 1 = Linie, 2 = Kurve, 3 = schließen
    pub fn path(pts: &[f32]) -> Option<Path> {
        let mut b = PathBuilder::new(); let mut i = 0;
        while i < pts.len() { match pts[i] as i32 {
            0 => { b.move_to(pts[i + 1], pts[i + 2]); i += 3; } 1 => { b.line_to(pts[i + 1], pts[i + 2]); i += 3; }
            2 => { b.cubic_to(pts[i + 1], pts[i + 2], pts[i + 3], pts[i + 4], pts[i + 5], pts[i + 6]); i += 7; } _ => { b.close(); i += 1; } } }
        b.finish()
    }
    pub fn fill(&mut self, path: &Path, p: &Paint2, stroke: Option<&Stroke>) {
        if p.blur > 0.0 && p.shadow[3] > 0 { self.shadow(p, |c, q| c.fill(path, q, stroke)); }
        let mask = self.clip(p.clip);
        let paint = Paint { shader: Self::shader(p), blend_mode: p.blend, anti_alias: true, force_hq_pipeline: false };
        match stroke { Some(s) => self.px().stroke_path(path, &paint, s, Transform::identity(), mask.as_deref()), None => self.px().fill_path(path, &paint, FillRule::Winding, Transform::identity(), mask.as_deref()) }
    }
    pub fn rect(&mut self, r: [f32; 4], p: &Paint2) {
        let (x, y, w, h) = (r[0], r[1], r[2], r[3]);
        // häufigster Fall: volle Fläche oder gerade Kästchen in einer Farbe
        if let (Style::Color(c), true, true) = (&p.style, p.clip == 0 && p.blur == 0.0 && p.blend == BlendMode::SourceOver, p.m[1] == 0.0 && p.m[2] == 0.0) {
            let (x0, y0, x1, y1) = (x * p.m[0] + p.m[4], y * p.m[3] + p.m[5], (x + w) * p.m[0] + p.m[4], (y + h) * p.m[3] + p.m[5]);
            if [x0, y0, x1, y1].iter().all(|v| (v - v.round()).abs() < 1e-3) {
                let a = (c[3] as f32 * p.alpha + 0.5) as u32; if a == 0 { return; }
                let mut s = [c[0], c[1], c[2], a as u8]; premul(&mut s);
                let (x0, x1, y0, y1) = (x0.min(x1).max(0.0) as usize, x0.max(x1).clamp(0.0, self.w as f32) as usize, y0.min(y1).max(0.0) as usize, y0.max(y1).clamp(0.0, self.h as f32) as usize);
                self.changed = true;
                for y in y0..y1.max(y0) { if x1 <= x0 { break; } let row = &mut self.data[(y * self.w as usize + x0) * 4..(y * self.w as usize + x1) * 4];
                    for q in row.chunks_exact_mut(4) { if a == 255 { q.copy_from_slice(&s); } else { over(q, s, 255); } } }
                return;
            }
        }
        let Some(r) = Rect::from_ltrb(x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)) else { return };
        if let Some(path) = PathBuilder::from_rect(r).transform(ts(p.m)) { self.fill(&path, p, None); }
    }
    pub fn clear(&mut self, r: [f32; 4], m: [f32; 6]) {
        let (x0, y0, x1, y1) = (r[0] * m[0] + m[4], r[1] * m[3] + m[5], (r[0] + r[2]) * m[0] + m[4], (r[1] + r[3]) * m[3] + m[5]);
        let (x0, x1, y0, y1) = (x0.round().max(0.0) as usize, x1.round().clamp(0.0, self.w as f32) as usize, y0.round().max(0.0) as usize, y1.round().clamp(0.0, self.h as f32) as usize);
        self.changed = true; if x1 <= x0 { return; }
        if x0 == 0 && y0 == 0 && x1 == self.w as usize && y1 == self.h as usize && x1 * y1 > 300_000 { if self.list.is_none() { self.data.fill(0); } self.list = Some(vec![]); return; }
        if x0 == 0 && x1 == self.w as usize { if y1 > y0 { self.data[y0 * x1 * 4..y1 * x1 * 4].fill(0); } return; }
        for y in y0..y1.max(y0) { self.data[(y * self.w as usize + x0) * 4..(y * self.w as usize + x1) * 4].fill(0); }
    }
    pub fn add_clip(&mut self, path: Option<&Path>, prev: usize) -> usize {
        let mut m = Mask::new(self.w, self.h).unwrap(); if let Some(p) = path { m.fill_path(p, FillRule::Winding, true, Transform::identity()); }
        if let Some(q) = self.clip(prev) { for (a, b) in m.data_mut().iter_mut().zip(q.data()) { *a = (*a as u16 * *b as u16 / 255) as u8; } }
        self.clips.push(Rc::new(m)); self.clips.len()
    }
    /// Stempel für die Grafikkarte vormerken; `false`: geht nur auf dem gewöhnlichen Weg
    pub fn stamp(&mut self, id: i32, src: &Canvas, s: [f32; 4], d: [f32; 4], p: &Paint2) -> bool {
        let Some(l) = &mut self.list else { return false };
        if p.blend != BlendMode::SourceOver || p.clip != 0 || p.blur > 0.0 || s != [0.0, 0.0, src.w as f32, src.h as f32] || src.list.is_some() || l.len() > 6000 { return false; }
        let (kx, ky) = (d[2] / s[2], d[3] / s[3]); l.push(Sprite { src: id, t: Transform::from_row(kx, 0.0, 0.0, ky, d[0], d[1]).post_concat(ts(p.m)), alpha: p.alpha }); self.changed = true; true
    }
    pub fn image(&mut self, src: &Canvas, s: [f32; 4], d: [f32; 4], p: &Paint2) {
        let part; let mut img = src; let (mut sx, mut sy) = (s[0], s[1]);
        // nur ein Ausschnitt: herauskopieren, damit an den Rändern nichts vom Nachbarn einfließt
        if s[0] != 0.0 || s[1] != 0.0 || s[2] != src.w as f32 || s[3] != src.h as f32 {
            let (x0, y0) = (s[0].floor().max(0.0) as u32, s[1].floor().max(0.0) as u32); let (x1, y1) = (((s[0] + s[2]).ceil() as u32).min(src.w), ((s[1] + s[3]).ceil() as u32).min(src.h));
            if x1 <= x0 || y1 <= y0 { return; }
            let mut c = Canvas::new(x1 - x0, y1 - y0);
            for y in 0..c.h { let a = (((y + y0) * src.w + x0) * 4) as usize; let b = (y * c.w * 4) as usize; let n = (c.w * 4) as usize; c.data[b..b + n].copy_from_slice(&src.data[a..a + n]); }
            part = c; img = &part; sx -= x0 as f32; sy -= y0 as f32;
        }
        if s[2] == 0.0 || s[3] == 0.0 { return; }
        let (kx, ky) = (d[2] / s[2], d[3] / s[3]);
        let t = Transform::from_row(kx, 0.0, 0.0, ky, d[0] - sx * kx, d[1] - sy * ky).post_concat(ts(p.m));
        let whole = (t.tx - t.tx.round()).abs() < 1e-3 && (t.ty - t.ty.round()).abs() < 1e-3;
        // eins zu eins, ohne Drehung: direkt mischen
        if t.sx == 1.0 && t.sy == 1.0 && t.kx == 0.0 && t.ky == 0.0 && p.blend == BlendMode::SourceOver && p.clip == 0 && (whole || !p.smooth || img.w * img.h < 40000) {
            let (fx, fy) = if whole { (t.tx.round(), t.ty.round()) } else { ((t.tx * 2.0).round() / 2.0, (t.ty * 2.0).round() / 2.0) };
            self.blit(img, fx, fy, (p.alpha * 256.0) as u32); return;
        }
        let q = if p.smooth && !(whole && t.sx == 1.0 && t.sy == 1.0) { FilterQuality::Bilinear } else { FilterQuality::Nearest };
        let Some(r) = PixmapRef::from_bytes(&img.data, img.w, img.h) else { return }; let mask = self.clip(p.clip);
        self.px().draw_pixmap(0, 0, r, &PixmapPaint { opacity: p.alpha, blend_mode: p.blend, quality: q }, t, mask.as_deref());
    }
    /// Kopiert mit Deckkraft; Lage auf halbe Bildpunkte genau
    fn blit(&mut self, s: &Canvas, x: f32, y: f32, a: u32) {
        self.changed = true; if a == 0 { return; }
        let (hx, hy) = ((x.fract() != 0.0) as usize, (y.fract() != 0.0) as usize); let (x, y) = (x.floor() as i32, y.floor() as i32); let (sw, sh, w) = (s.w as usize, s.h as usize, self.w as usize);
        let at = |u: usize, v: usize, k: usize| if u < sw && v < sh { s.data[(v * sw + u) * 4 + k] as u32 } else { 0 };
        for v in 0..sh + hy { let py = y + v as i32; if py < 0 || py >= self.h as i32 { continue; }
            for u in 0..sw + hx { let px = x + u as i32; if px < 0 || px >= self.w as i32 { continue; }
                let mut c = [0u8; 4];
                if hx + hy == 0 { c.copy_from_slice(&s.data[(v * sw + u) * 4..][..4]); if c[3] == 0 { continue; } }
                else { for (k, q) in c.iter_mut().enumerate() { let (u1, v1) = (u.wrapping_sub(hx), v.wrapping_sub(hy)); *q = ((at(u, v, k) + at(u1, v, k) + at(u, v1, k) + at(u1, v1, k)) / 4) as u8; } if c[3] == 0 { continue; } }
                over(&mut self.data[(py as usize * w + px as usize) * 4..][..4], c, a.min(256));
            } }
    }
    pub fn text(&mut self, c: &Coverage, p: &Paint2) {
        if p.blur > 0.0 && p.shadow[3] > 0 { self.shadow(p, |s, q| s.text(c, q)); }
        if let (Style::Color(col), true) = (&p.style, p.blend == BlendMode::SourceOver && p.clip == 0) {
            self.changed = true; let mut s = [col[0], col[1], col[2], (col[3] as f32 * p.alpha + 0.5) as u8]; premul(&mut s); let w = self.w as i32;
            for y in 0..c.h as i32 { let py = c.y + y; if py < 0 || py >= self.h as i32 { continue; }
                for x in 0..c.w as i32 { let px = c.x + x; if px < 0 || px >= w { continue; } let a = c.data[(y as u32 * c.w + x as u32) as usize] as u32; if a > 0 { over(&mut self.data[((py * w + px) * 4) as usize..][..4], s, a + (a >> 7)); } } }
            return;
        }
        let mut t = Mask::new(self.w, self.h).unwrap();
        for y in 0..c.h as i32 { let py = c.y + y; if py < 0 || py >= self.h as i32 { continue; } for x in 0..c.w as i32 { let px = c.x + x; if px >= 0 && px < self.w as i32 { t.data_mut()[(py * self.w as i32 + px) as usize] = c.data[(y as u32 * c.w + x as u32) as usize]; } } }
        if let Some(q) = self.clip(p.clip) { for (a, b) in t.data_mut().iter_mut().zip(q.data()) { *a = (*a as u16 * *b as u16 / 255) as u8; } }
        let paint = Paint { shader: Self::shader(p), blend_mode: p.blend, anti_alias: false, force_hq_pipeline: false };
        let (Some(r), id) = (Rect::from_xywh(0.0, 0.0, self.w as f32, self.h as f32), Transform::identity()) else { return };
        self.px().fill_rect(r, &paint, id, Some(&t));
    }
    fn shadow(&mut self, p: &Paint2, draw: impl Fn(&mut Canvas, &Paint2)) {
        let mut s = Canvas::new(self.w, self.h);
        draw(&mut s, &Paint2 { style: Style::Color(p.shadow), alpha: p.alpha, blend: BlendMode::SourceOver, clip: 0, m: p.m, blur: 0.0, shadow: [0; 4], smooth: true });
        blur(&mut s.data, s.w as usize, s.h as usize, p.blur / 2.0);
        self.image(&s, [0.0, 0.0, s.w as f32, s.h as f32], [0.0, 0.0, s.w as f32, s.h as f32], &Paint2 { style: Style::Color([0; 4]), alpha: 1.0, blend: p.blend, clip: p.clip, m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], blur: 0.0, shadow: [0; 4], smooth: false });
    }
    pub fn get(&self, x: i32, y: i32, w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0u8; (w * h * 4) as usize];
        for v in 0..h as i32 { let sy = y + v; if sy < 0 || sy >= self.h as i32 { continue; }
            let (a, b) = (x.max(0), (x + w as i32).min(self.w as i32)); if b <= a { continue; }
            let src = &self.data[((sy * self.w as i32 + a) * 4) as usize..((sy * self.w as i32 + b) * 4) as usize]; let o = ((v * w as i32 + a - x) * 4) as usize; out[o..o + src.len()].copy_from_slice(src); }
        for p in out.chunks_exact_mut(4) { unmul(p); } out
    }
    pub fn put(&mut self, src: &[u8], w: u32, h: u32, x: i32, y: i32) {
        self.changed = true;
        for v in 0..h as i32 { let py = y + v; if py < 0 || py >= self.h as i32 { continue; }
            let (a, b) = (x.max(0), (x + w as i32).min(self.w as i32)); if b <= a { continue; } let i = ((v * w as i32 + a - x) * 4) as usize; let n = ((b - a) * 4) as usize; if i + n > src.len() { return; }
            let row = &mut self.data[((py * self.w as i32 + a) * 4) as usize..][..n]; row.copy_from_slice(&src[i..i + n]); for p in row.chunks_exact_mut(4) { if p[3] != 255 { premul(p); } } }
    }
}

fn ts(m: [f32; 6]) -> Transform { Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]) }
fn premul(p: &mut [u8]) { let a = p[3] as u32; for c in &mut p[..3] { *c = ((*c as u32 * a + 127) / 255) as u8; } }
pub fn unmul(p: &mut [u8]) { let a = p[3] as u32; if a == 0 { p[..3].fill(0); } else if a < 255 { for c in &mut p[..3] { *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8; } } }
/// legt s (vormultipliziert) mit Deckung k/256 über d
fn over(d: &mut [u8], s: [u8; 4], k: u32) { let k = if k == 255 { 256 } else { k }; let q = 255 - ((s[3] as u32 * k) >> 8); for i in 0..4 { d[i] = (((s[i] as u32 * k) >> 8) + (d[i] as u32 * q + 127) / 255).min(255) as u8; } }

/// Weichzeichner: drei Kästchen hintereinander, das kommt der Gauß-Kurve sehr nah
fn blur(d: &mut [u8], w: usize, h: usize, sigma: f32) {
    let r = ((sigma * 0.94).round() as usize).max(1); let mut line = vec![[0u32; 4]; w.max(h)];
    let mut pass = |d: &mut [u8], n: usize, step: usize, start: usize| {
        for (i, l) in line[..n].iter_mut().enumerate() { let o = start + i * step; for k in 0..4 { l[k] = d[o + k] as u32; } }
        let mut sum = [0u32; 4]; for l in line[..(r + 1).min(n)].iter() { for k in 0..4 { sum[k] += l[k]; } }
        let q = (2 * r + 1) as u32;
        for i in 0..n { let o = start + i * step; for k in 0..4 { d[o + k] = (sum[k] / q) as u8; } if i + r + 1 < n { for k in 0..4 { sum[k] += line[i + r + 1][k]; } } if i >= r { for k in 0..4 { sum[k] -= line[i - r][k]; } } }
    };
    for _ in 0..3 { for y in 0..h { pass(d, w, 4, y * w * 4); } for x in 0..w { pass(d, h, w * 4, x * 4); } }
}
