//! Was die kleine Browser-Schicht (shim.js) aus Rust aufruft.
use super::canvas::{Canvas, Gradient, Paint2, Style, blend};
use super::compositor::Slot;
use super::js::{Call, Fun};
use super::page::{Msg, Page, World};
use super::webgl::GlCanvas;
use std::rc::Rc;

type C<'a, 's, 'i> = Call<'a, 's, 'i, Page>;

impl Page {
    fn w(&mut self) -> &'static mut World { unsafe { &mut *self.world } }
    fn a(&self, n: usize) -> f32 { unsafe { *self.args.add(n) as f32 } }
    fn col(v: f64) -> [u8; 4] { (v as i64 as u32).to_be_bytes() }
    fn paint(&mut self) -> Paint2 {
        let st = unsafe { *self.args };
        let style = if st < 0.0 { self.w().grads.get(&(-st as i32)).cloned().map_or(Style::Color([0; 4]), Style::Gradient) } else { Style::Color(Self::col(st)) };
        Paint2 { style, alpha: self.a(1).clamp(0.0, 1.0), blend: blend(self.a(2) as u32), clip: self.a(3) as usize, m: std::array::from_fn(|i| self.a(4 + i)), blur: self.a(10) * 0.5 * 2.0, shadow: Self::col(unsafe { *self.args.add(11) }), smooth: self.a(12) == 1.0 }
    }
    fn four(&self, n: usize) -> [f32; 4] { std::array::from_fn(|i| self.a(n + i)) }
    fn path(&self, n: usize) -> Option<tiny_skia::Path> { Canvas::path(unsafe { std::slice::from_raw_parts(self.points, n.min(super::page::POINTS)) }) }
}
fn canvas(c: &mut C, id: i32) -> Option<&'static mut Canvas> { c.on.w().flatten(id); c.on.w().canvases.get_mut(&id).map(|s| &mut s.c) }

pub const FUNCTIONS: &[(&str, Fun<Page>)] = &[
    ("now", |c| { let t = c.on.w().now(); c.give(t) }),
    ("log", |c| { let (k, t) = (c.i(0), c.text(1)); let u = c.on.url.clone(); c.on.w().log(k, &format!("{}: {t}", super::page::short(&u))) }),
    ("go", |c| { let u = c.text(0); let u = if u.is_empty() { c.on.url.clone() } else { u }; if c.on.id == 0 { let _ = c.on.w().tx.send(Msg::Go(u)); } }),
    ("rate", |c| c.on.rate = c.num(0).clamp(1.0, 240.0)),
    ("store", |c| { let (k, v) = (c.text(0), c.text(1)); c.on.w().store_set(k, v) }),
    ("post", |c| { let t = c.text(0); let w = c.on.w(); (w.events)(super::page::Event::Post(t)) }),
    ("utf8", |c| { let t = c.bytes(0).map(|b| String::from_utf8_lossy(b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default(); c.give_text(&t) }),
    ("read", |c| { let p = c.text(0); match c.on.w().read(&p) { Some(b) => c.give_buffer(b), None => c.rv.set_null() } }),
    ("net", |c| { let (id, u, p) = (c.i(0), c.text(1), c.on.id); c.on.w().fetch(p, id, u) }),
    ("run", |c| { let p = c.text(0); let ok = c.on.run_file(c.scope, &p); c.rv.set_bool(ok) }),
    ("frame", |c| { let u = c.text(0); let id = c.on.w().open_frame(u); c.give_int(id) }), ("frameEnd", |c| { let id = c.i(0); c.on.w().closing.push(id) }), ("say", |c| { let (id, t) = (c.i(0), c.text(1)); c.on.w().mail.push((id, t)) }),
    // ---- Zeichenflächen
    ("canvas", |c| { let s = Slot::new(Canvas::new(c.u(0), c.u(1))); let id = c.on.w().id(); c.on.w().canvases.insert(id, s); c.give_int(id) }),
    ("size", |c| { let (id, w, h) = (c.i(0), c.u(1).max(1), c.u(2).max(1)); if let Some(q) = c.on.w().canvases.get_mut(&id).map(|s| &mut s.c) { q.list = None; if (q.w, q.h) == (w.min(16384), h.min(16384)) { q.data.fill(0); q.changed = true; q.drop_clips(); } else { *q = Canvas::new(w, h); } } }),
    ("free", |c| { let id = c.i(0); c.on.w().drop_canvas(id) }), ("unclip", |c| { let id = c.i(0); if let Some(q) = canvas(c, id) { q.drop_clips() } }),
    ("grad", |c| { let (k, p, s) = (c.i(0), c.floats(1), { let v = c.args.get(2); let o = v8::Local::<v8::Object>::try_from(v).unwrap(); let n = v8::Local::<v8::Array>::try_from(v).unwrap().length(); (0..n).map(|i| o.get_index(c.scope, i).unwrap().number_value(c.scope).unwrap()).collect::<Vec<f64>>() });
        let g = Gradient { radial: k == 1, p: std::array::from_fn(|i| p.get(i).copied().unwrap_or(0.0)), stops: s.chunks_exact(2).map(|q| (q[0] as f32, Page::col(q[1]))).collect() }; let w = c.on.w(); if w.grads.len() > 256 { w.grads.clear(); } let id = w.id(); w.grads.insert(id, Rc::new(g)); c.give_int(id) }),
    ("fill", |c| { let (id, n) = (c.i(0), c.u(1) as usize); let p = c.on.paint(); if let (Some(path), Some(q)) = (c.on.path(n), canvas(c, id)) { q.fill(&path, &p, None) } }),
    ("stroke", |c| { let (id, n) = (c.i(0), c.u(1) as usize); let p = c.on.paint(); let s = tiny_skia::Stroke { width: c.on.a(13).max(0.01), line_cap: [tiny_skia::LineCap::Butt, tiny_skia::LineCap::Round, tiny_skia::LineCap::Square][c.on.a(14) as usize], line_join: [tiny_skia::LineJoin::Miter, tiny_skia::LineJoin::Round, tiny_skia::LineJoin::Bevel][c.on.a(15) as usize], miter_limit: 10.0, dash: None }; if let (Some(path), Some(q)) = (c.on.path(n), canvas(c, id)) { q.fill(&path, &p, Some(&s)) } }),
    ("clip", |c| { let (id, n, prev) = (c.i(0), c.u(1) as usize, c.u(2) as usize); let path = c.on.path(n); let v = canvas(c, id).map_or(0, |q| q.add_clip(path.as_ref(), prev)); c.give_int(v as i32) }),
    ("rect", |c| { let id = c.i(0); let (p, r) = (c.on.paint(), c.on.four(16)); if let Some(q) = canvas(c, id) { q.rect(r, &p) } }), ("clear", |c| { let id = c.i(0); let (p, r) = (c.on.paint(), c.on.four(16)); let w = c.on.w(); if let Some(q) = w.canvases.get(&id) { if q.c.list.is_some() && !(p.m == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] && r[0] <= 0.0 && r[1] <= 0.0 && r[2] >= q.c.w as f32 && r[3] >= q.c.h as f32) { w.flatten(id); } } if let Some(q) = w.canvases.get_mut(&id) { q.c.clear(r, p.m) } }),
    ("font", |c| { let t = c.text(0); let w = c.on.w(); let f = w.fonts.parse(&t); w.font_list.push(f); let n = w.font_list.len(); c.give_int(n as i32) }),
    ("text", |c| { let (id, t) = (c.i(0), c.text(1)); let p = c.on.paint(); let (x, y, al, ba, f, sw) = (c.on.a(16), c.on.a(17), c.on.a(18) as u8, c.on.a(19) as u8, c.on.a(20) as usize, c.on.a(13)); let w = c.on.w(); let Some(f) = w.font_list.get(f.wrapping_sub(1)).cloned() else { return };
        if let Some(cov) = w.fonts.render(&f, &t, x, y, al, ba, p.m, (sw > 0.0).then_some(sw)) { if let Some(q) = canvas(c, id) { q.text(&cov, &p) } } }),
    ("measure", |c| { let (f, t, full) = (c.u(0) as usize, c.text(1), c.i(2) == 1); let w = c.on.w(); let Some(f) = w.font_list.get(f.wrapping_sub(1)).cloned() else { return }; let m = w.fonts.measure(&f, &t, full); if full { for (i, v) in [m.ascent, m.descent, m.left, m.right, m.em_ascent, m.em_descent].iter().enumerate() { unsafe { *c.on.args.add(17 + i) = *v as f64 } } } c.give(m.width as f64) }),
    ("image", |c| { let (id, src) = (c.i(0), c.i(1)); let p = c.on.paint(); let (s, d) = (c.on.four(16), c.on.four(20)); if id == src || src < 0 { return; } let w = c.on.w(); w.flatten(src); let Some(sp) = w.canvases.get(&src).map(|s| &s.c as *const Canvas) else { return }; if w.canvases.get_mut(&id).is_some_and(|q| q.c.stamp(src, unsafe { &*sp }, s, d, &p)) { return; } if let Some(q) = canvas(c, id) { q.image(unsafe { &*sp }, s, d, &p) } }),
    ("get", |c| { let (id, x, y, w, h) = (c.i(0), c.i(1), c.i(2), c.u(3).clamp(1, 16384), c.u(4).clamp(1, 16384)); let d = canvas(c, id).map_or(vec![0; (w * h * 4) as usize], |q| q.get(x, y, w, h)); let n = d.len(); let b = super::js::buffer(c.scope, d); let v = v8::Uint8ClampedArray::new(c.scope, b, 0, n).unwrap(); c.rv.set(v.into()) }),
    ("put", |c| { let (id, w, h, x, y) = (c.i(0), c.u(2), c.u(3), c.i(4), c.i(5)); let Some(b) = c.bytes(1) else { return }; if let Some(q) = canvas(c, id) { q.put(b, w, h, x, y) } }),
    ("decode", |c| { let Some(b) = c.bytes(0) else { return }; let Ok(i) = image::load_from_memory(b) else { c.rv.set_int32(0); return }; let i = i.into_rgba8(); let (w, h) = i.dimensions(); let s = Slot::new(Canvas::from_rgba(w, h, i.into_raw())); let id = c.on.w().id(); c.on.w().canvases.insert(id, s); unsafe { *c.on.args = w as f64; *c.on.args.add(1) = h as f64; } c.give_int(id) }),
    ("base64", |c| { let t = c.text(0); let mut out = Vec::with_capacity(t.len() * 3 / 4); let (mut acc, mut n) = (0u32, 0); for b in t.bytes() { let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue }; acc = acc << 6 | v as u32; n += 6; if n >= 8 { n -= 8; out.push((acc >> n) as u8); } } c.give_buffer(out) }),
    // ---- WebGL
    ("gl", |c| { let (w, h) = (c.i(0), c.i(1)); let world = c.on.world; let id = c.on.w().id(); match GlCanvas::new(world, w, h) { Ok(g) => { c.on.w().gls.insert(id, g); c.on.gls.push(id); c.give_int(id) } Err(e) => { c.on.w().log(2, &e); c.give_int(0) } } }),
    ("glSize", |c| { let (id, w, h) = (c.i(0), c.i(1), c.i(2)); if let Some(g) = c.on.w().gls.get_mut(&id) { g.size(w, h) } }),
    ("glObject", |c| { let id = c.i(0); if let Some(g) = c.on.w().gls.get_mut(&id) { let o = g.object(c.scope); c.rv.set(o.into()) } }),
];
