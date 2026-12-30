//! Legt die Ebenen einer Seite übereinander: Szene, Leuchten, Effekte, Uhr. Was verdeckt ist, wird gar nicht erst gezeichnet,
//! und wenn die Szene die ganze Fläche füllt, zeichnet sie ohne Umweg direkt ins Fenster.
use super::canvas::{Canvas, Paint2, Style};
use super::gl::*;
use super::page::World;
use super::webgl::Target;
use std::collections::HashMap;
use std::ffi::CString;

/// 2D-Zeichenfläche mit ihrer Kopie auf der Grafikkarte
pub struct Slot { pub c: Canvas, pub tex: u32, size: (u32, u32) }
impl Slot { pub fn new(c: Canvas) -> Slot { Slot { c, tex: 0, size: (0, 0) } } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer { kind: i32, id: i32, x: f32, y: f32, w: f32, h: f32, op: f32, screen: bool, blur: f32, bright: f32, opaque: bool, color: u32 }
impl Layer { pub fn read(v: &[f64]) -> Layer { Layer { kind: v[0] as i32, id: if v[0] == 2.0 { 0 } else { v[1] as i32 }, color: v[1] as i64 as u32, x: v[2] as f32, y: v[3] as f32, w: v[4] as f32, h: v[5] as f32, op: v[6] as f32, screen: v[7] == 1.0, blur: v[8] as f32, bright: v[9] as f32, opaque: v[10] == 1.0 } } }

struct Prog { p: u32, rect: i32, uv: i32, col: i32, step: i32 }
/// Bild, in das gezeichnet wird, bevor es selbst eine Ebene ist (zweite Szene, weichgezeichnetes Leuchten)
struct Buffer { fbo: u32, tex: u32, w: i32, h: i32 }
#[derive(Default)]
pub struct Compositor { plain: Option<Prog>, blur: Option<Prog>, stamp: u32, stamp_vao: u32, stamp_buf: u32, vao: u32, buffers: HashMap<i32, Buffer> }

const VS: &str = "#version 300 es\nlayout(location=0) in vec2 p; uniform vec4 uRect, uUv; out vec2 q; void main(){ q = uUv.xy + p * uUv.zw; gl_Position = vec4(uRect.xy + p * uRect.zw, 0.0, 1.0); }";
const FS: &str = "#version 300 es\nprecision highp float; in vec2 q; out vec4 o; uniform sampler2D t; uniform vec4 uCol; uniform vec2 uStep; void main(){ vec4 c = uStep.x > 0.5 ? vec4(1.0) : texture(t, q); if (uStep.y > 0.5) c.a = 1.0; o = vec4(min(c.rgb * uCol.rgb, 1.0), c.a) * uCol.a; }";
// Gauß-Kurve in zwei Ringen; uStep = eine Standardabweichung in Texturkoordinaten
const BLUR: &str = "#version 300 es\nprecision highp float; in vec2 q; out vec4 o; uniform sampler2D t; uniform vec4 uCol; uniform vec2 uStep; void main(){ vec3 c = texture(t, q).rgb * 0.16; for (int i = 0; i < 6; i++) { float a = float(i) * 1.0471976; vec2 d = vec2(cos(a), sin(a)); c += texture(t, q + d * uStep * 0.95).rgb * 0.092; vec2 e = vec2(cos(a + 0.5236), sin(a + 0.5236)); c += texture(t, q + e * uStep * 1.95).rgb * 0.048; } o = vec4(min(c * uCol.rgb, 1.0), 1.0) * uCol.a; }";

const STAMP_VS: &str = "#version 300 es\nlayout(location=0) in vec4 v; layout(location=1) in float a; out vec2 q; out float k; void main(){ q = v.zw; k = a; gl_Position = vec4(v.xy, 0.0, 1.0); }";
const STAMP_FS: &str = "#version 300 es\nprecision highp float; in vec2 q; in float k; out vec4 o; uniform sampler2D t; void main(){ o = texture(t, q) * k; }";

impl Compositor {
    fn link(gl: &Gl, vs: &str, fs: &str) -> u32 { unsafe {
        let sh = |t, s: &str| { let o = (gl.CreateShader)(t); let (p, n) = (s.as_ptr() as *const _, s.len() as i32); (gl.ShaderSource)(o, 1, &p, &n); (gl.CompileShader)(o); o };
        let p = (gl.CreateProgram)(); (gl.AttachShader)(p, sh(VERTEX_SHADER, vs)); (gl.AttachShader)(p, sh(FRAGMENT_SHADER, fs)); (gl.LinkProgram)(p); p
    } }
    /// Alle Stempel einer Fläche auf einmal: nach Vorlage sortiert, ein Zeichenaufruf je Vorlage
    unsafe fn stamps(&mut self, gl: &Gl, w: &World, c: &Canvas, l: &Layer, view: (f32, f32), dpr: f32) { unsafe {
        if self.stamp == 0 {
            self.stamp = Self::link(gl, STAMP_VS, STAMP_FS); (gl.GenVertexArrays)(1, &mut self.stamp_vao); (gl.GenBuffers)(1, &mut self.stamp_buf); (gl.BindVertexArray)(self.stamp_vao); (gl.BindBuffer)(ARRAY_BUFFER, self.stamp_buf);
            (gl.EnableVertexAttribArray)(0); (gl.VertexAttribPointer)(0, 4, FLOAT, 0, 20, std::ptr::null()); (gl.EnableVertexAttribArray)(1); (gl.VertexAttribPointer)(1, 1, FLOAT, 0, 20, 16 as *const _);
        }
        let mut list = c.list.clone().unwrap_or_default(); if list.is_empty() { return; } list.sort_by_key(|s| s.src);
        let (kx, ky) = (l.w * dpr / c.w as f32, l.h * dpr / c.h as f32); let mut v: Vec<f32> = Vec::with_capacity(list.len() * 30); let mut runs: Vec<(i32, i32, i32)> = vec![];
        for s in &list {
            let Some(q) = w.canvases.get(&s.src) else { continue }; let (sw, sh) = (q.c.w as f32, q.c.h as f32); let n = (v.len() / 5) as i32;
            let mut p = |u: f32, z: f32| { let (x, y) = (u * sw, z * sh); let (a, b) = (s.t.sx * x + s.t.kx * y + s.t.tx, s.t.ky * x + s.t.sy * y + s.t.ty); v.extend_from_slice(&[(l.x * dpr + a * kx) / view.0 * 2.0 - 1.0, 1.0 - (l.y * dpr + b * ky) / view.1 * 2.0, u, z, s.alpha * l.op]); };
            for (u, z) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] { p(u, z); }
            match runs.last_mut() { Some(r) if r.0 == s.src => r.2 += 6, _ => runs.push((s.src, n, 6)) }
        }
        (gl.UseProgram)(self.stamp); (gl.BindVertexArray)(self.stamp_vao); (gl.BindBuffer)(ARRAY_BUFFER, self.stamp_buf); (gl.BufferData)(ARRAY_BUFFER, (v.len() * 4) as isize, v.as_ptr() as *const _, STREAM_DRAW);
        for (id, at, n) in runs { (gl.BindTexture)(TEXTURE_2D, w.canvases[&id].tex); (gl.DrawArrays)(TRIANGLES, at, n); }
    } }
    fn prog(gl: &Gl, fs: &str) -> Prog { unsafe {
        let p = Self::link(gl, VS, fs);
        let u = |n: &str| { let n = CString::new(n).unwrap(); (gl.GetUniformLocation)(p, n.as_ptr()) };
        Prog { p, rect: u("uRect"), uv: u("uUv"), col: u("uCol"), step: u("uStep") }
    } }
    fn setup(&mut self, gl: &Gl) { if self.plain.is_some() { return; } unsafe {
        self.plain = Some(Self::prog(gl, FS)); self.blur = Some(Self::prog(gl, BLUR));
        let mut b = 0; (gl.GenVertexArrays)(1, &mut self.vao); (gl.BindVertexArray)(self.vao); (gl.GenBuffers)(1, &mut b); (gl.BindBuffer)(ARRAY_BUFFER, b);
        let q: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0]; (gl.BufferData)(ARRAY_BUFFER, 48, q.as_ptr() as *const _, STATIC_DRAW); (gl.EnableVertexAttribArray)(0); (gl.VertexAttribPointer)(0, 2, FLOAT, 0, 0, std::ptr::null());
    } }
    fn params(gl: &Gl) { unsafe { for (k, v) in [(MIN_FILTER, LINEAR), (MAG_FILTER, LINEAR), (WRAP_S, CLAMP), (WRAP_T, CLAMP)] { (gl.TexParameteri)(TEXTURE_2D, k, v); } } }
    fn buffer(&mut self, gl: &Gl, id: i32, w: i32, h: i32) -> (u32, u32) { unsafe {
        let b = self.buffers.entry(id).or_insert(Buffer { fbo: 0, tex: 0, w: 0, h: 0 });
        if (b.w, b.h) != (w, h) {
            if b.fbo == 0 { (gl.GenFramebuffers)(1, &mut b.fbo); (gl.GenTextures)(1, &mut b.tex); }
            (gl.BindTexture)(TEXTURE_2D, b.tex); (gl.TexImage2D)(TEXTURE_2D, 0, RGBA8 as i32, w, h, 0, RGBA, UNSIGNED_BYTE, std::ptr::null()); Self::params(gl);
            (gl.BindFramebuffer)(FRAMEBUFFER, b.fbo); (gl.FramebufferTexture2D)(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, b.tex, 0); b.w = w; b.h = h;
        }
        (b.fbo, b.tex)
    } }
    /// Zwischenbilder freigeben, die eine Szene hinterlassen hat
    pub fn clear(&mut self, gl: &Gl) { for id in self.buffers.keys().copied().collect::<Vec<_>>() { self.drop_buffer(gl, id); } }
    pub fn drop_buffer(&mut self, gl: &Gl, id: i32) { if let Some(b) = self.buffers.remove(&id) { unsafe { (gl.DeleteFramebuffers)(1, &b.fbo); (gl.DeleteTextures)(1, &b.tex); } } }
}

/// Welche Ebene liegt ganz unten sichtbar? Alles darunter ist verdeckt.
fn base(l: &[Layer], w: f32, h: f32) -> Option<usize> { l.iter().rposition(|q| q.kind == 1 && q.opaque && !q.screen && q.op > 0.997 && q.blur == 0.0 && q.bright == 1.0 && q.x <= 0.5 && q.y <= 0.5 && q.x + q.w >= w - 0.5 && q.y + q.h >= h - 0.5) }

impl World {
    /// Vorgemerkte Stempel doch selbst zeichnen, weil etwas anderes mit der Fläche passieren soll
    pub fn flatten(&mut self, id: i32) {
        let Some(l) = self.canvases.get_mut(&id).and_then(|s| s.c.list.take()) else { return }; let Some(mut s) = self.canvases.remove(&id) else { return };
        for q in l { if let Some(v) = self.canvases.get(&q.src) { let r = [0.0, 0.0, v.c.w as f32, v.c.h as f32]; s.c.image(&v.c, r, r, &Paint2 { style: Style::Color([0; 4]), alpha: q.alpha, blend: super::canvas::blend(0), clip: 0, m: [q.t.sx, q.t.ky, q.t.kx, q.t.sy, q.t.tx, q.t.ty], blur: 0.0, shadow: [0; 4], smooth: true }); } }
        self.canvases.insert(id, s);
    }
    /// Hat sich etwas geändert, das auf den Schirm muss?
    pub fn dirty(&self, l: &[Layer]) -> bool { l.iter().any(|q| match q.kind { 0 => self.canvases.get(&q.id).is_some_and(|c| c.c.changed), 1 => self.gls.get(&q.id).is_some_and(|c| c.drawn), _ => false }) }

    /// Seite zusammensetzen. `into`: Nummer der zweiten Szene, 0 = Fenster. `dpr`: Bildpunkte pro CSS-Punkt. Rückgabe: Das Fenster hat ein neues Bild.
    pub fn compose(&mut self, layers: &[Layer], bg: u32, css: (f32, f32), size: (i32, i32), dpr: f32, into: i32, own: &[i32]) -> bool {
        let gl = &self.egl.gl; let start = base(layers, css.0, css.1);
        let hidden: Vec<i32> = layers[..start.unwrap_or(0)].iter().filter(|q| q.kind == 1).map(|q| q.id).collect();
        // Die Szene hat direkt ins Fenster gezeichnet: Ohne neues Bild von ihr gibt es nichts, worauf man die anderen Ebenen legen könnte.
        let direct = start.and_then(|i| self.gls.get(&layers[i].id)).is_some_and(|c| c.target == Target::Window);
        let mut wait = false;
        if direct && into == 0 { let c = self.gls.get_mut(&layers[start.unwrap()].id).unwrap(); if !c.drawn { c.aim(Target::Own); wait = true; } }
        for (id, c) in self.gls.iter_mut().filter(|g| own.contains(g.0)) { if c.target == Target::Window && !start.is_some_and(|i| layers[i].id == *id) { c.aim(Target::Own); wait |= c.drawn; } else if c.target == Target::Hidden && layers.iter().any(|q| q.kind == 1 && q.id == *id) && !hidden.contains(id) { c.aim(Target::Own); } }
        if wait { return false; }
        unsafe { (gl.Flush)(); }
        let surface = if into == 0 { self.window.unwrap_or(self.dummy) } else { self.dummy };
        self.make_current(surface, self.root);
        let mut cp = std::mem::take(&mut self.comp); cp.setup(gl);
        let (w, h) = size;
        unsafe {
            let mut stamped: Vec<i32> = vec![];
            for l in &layers[start.unwrap_or(0)..] { if l.kind == 0 { if let Some(s) = self.canvases.get_mut(&l.id) { match &s.c.list { Some(q) => stamped.extend(q.iter().map(|p| p.src)), None => upload(gl, s) } } } }
            stamped.sort(); stamped.dedup(); for id in stamped { if let Some(s) = self.canvases.get_mut(&id) { upload(gl, s); s.c.changed = false; } }
            // Leuchten: das kleine Bild einmal in Viertelgröße weichzeichnen, danach ist das Hochskalieren fast umsonst
            for l in &layers[start.unwrap_or(0)..] { if l.kind == 0 && l.blur > 0.0 { if let Some(s) = self.canvases.get(&l.id) {
                let (bw, bh) = ((w / 4).max(1), (h / 4).max(1)); let (fbo, _) = cp.buffer(gl, 1_000_000 + l.id, bw, bh); let p = cp.blur.as_ref().unwrap();
                (gl.BindFramebuffer)(FRAMEBUFFER, fbo); (gl.Viewport)(0, 0, bw, bh); (gl.Disable)(BLEND); (gl.UseProgram)(p.p); (gl.BindVertexArray)(cp.vao); (gl.ActiveTexture)(TEXTURE0); (gl.BindTexture)(TEXTURE_2D, s.tex);
                (gl.Uniform4f)(p.rect, -1.0, -1.0, 2.0, 2.0); (gl.Uniform4f)(p.uv, 0.0, 0.0, 1.0, 1.0); (gl.Uniform4f)(p.col, l.bright, l.bright, l.bright, 1.0); (gl.Uniform2f)(p.step, l.blur / l.w.max(1.0), l.blur / l.h.max(1.0)); (gl.DrawArrays)(TRIANGLES, 0, 6);
            } } }
            let fbo = if into == 0 { 0 } else { cp.buffer(gl, into, w, h).0 };
            (gl.BindFramebuffer)(FRAMEBUFFER, fbo); (gl.Viewport)(0, 0, w, h);
            if start.is_none() { let c = bg.to_be_bytes().map(|v| v as f32 / 255.0); (gl.ClearColor)(c[0], c[1], c[2], 1.0); (gl.Clear)(COLOR_BUFFER_BIT); }
            (gl.ActiveTexture)(TEXTURE0);
            for (n, l) in layers[start.unwrap_or(0)..].iter().enumerate() {
                let first = n == 0 && start.is_some(); if first && direct && into == 0 { continue; }
                if l.kind == 0 { if let Some(s) = self.canvases.get(&l.id) { if s.c.list.is_some() { (gl.Enable)(BLEND); (gl.BlendFuncSeparate)(ONE, ONE_MINUS_SRC_ALPHA, ZERO, ONE); cp.stamps(gl, self, &s.c, l, (w as f32, h as f32), dpr); continue; } } }
                let p = cp.plain.as_ref().unwrap(); (gl.UseProgram)(p.p); (gl.BindVertexArray)(cp.vao);
                // flip: Bild liegt mit der obersten Zeile zuerst im Speicher
                let (tex, flip, solid) = match l.kind { 0 => { let Some(s) = self.canvases.get(&l.id) else { continue }; if l.blur > 0.0 { (cp.buffers[&(1_000_000 + l.id)].tex, true, false) } else { (s.tex, true, false) } } 1 => { let Some(c) = self.gls.get(&l.id) else { continue }; (c.tex, false, false) } 3 => { let Some(b) = cp.buffers.get(&l.id) else { continue }; (b.tex, false, false) } _ => (0, false, true) };
                let k = dpr; let (x, y, bw, bh) = (l.x * k, l.y * k, l.w * k, l.h * k);
                (gl.Uniform4f)(p.rect, x / w as f32 * 2.0 - 1.0, 1.0 - (y + bh) / h as f32 * 2.0, bw / w as f32 * 2.0, bh / h as f32 * 2.0);
                if flip { (gl.Uniform4f)(p.uv, 0.0, 1.0, 1.0, -1.0) } else { (gl.Uniform4f)(p.uv, 0.0, 0.0, 1.0, 1.0) }
                let c = if solid { l.color.to_be_bytes().map(|v| v as f32 / 255.0) } else { [1.0; 4] }; let b = if l.blur > 0.0 { 1.0 } else { l.bright };
                (gl.Uniform4f)(p.col, c[0] * b, c[1] * b, c[2] * b, l.op * c[3]); (gl.Uniform2f)(p.step, solid as i32 as f32, (l.opaque || l.kind == 3 || l.blur > 0.0) as i32 as f32);
                if first { (gl.Disable)(BLEND); } else { (gl.Enable)(BLEND); (gl.BlendFuncSeparate)(ONE, if l.screen { ONE_MINUS_SRC_COLOR } else { ONE_MINUS_SRC_ALPHA }, ZERO, ONE); }
                (gl.BindTexture)(TEXTURE_2D, tex); (gl.DrawArrays)(TRIANGLES, 0, 6);
            }
            (gl.Disable)(BLEND);
        }
        self.comp = cp;
        for l in layers { match l.kind { 0 => { if let Some(c) = self.canvases.get_mut(&l.id) { c.c.changed = false; } } 1 => { if let Some(c) = self.gls.get_mut(&l.id) { c.drawn = false; } } _ => {} } }
        for id in hidden { if let Some(c) = self.gls.get_mut(&id) { c.aim(Target::Hidden); } }
        if into == 0 && self.direct_ok { if let Some(c) = start.and_then(|i| self.gls.get_mut(&layers[i].id)) { if (c.w, c.h) == size { c.aim(Target::Window); } } }
        true
    }
}

unsafe fn upload(gl: &Gl, s: &mut Slot) { unsafe {
    if s.tex != 0 && !s.c.changed { return; }
    if s.tex == 0 { (gl.GenTextures)(1, &mut s.tex); (gl.BindTexture)(TEXTURE_2D, s.tex); Compositor::params(gl); } else { (gl.BindTexture)(TEXTURE_2D, s.tex); }
    let (w, h, d) = (s.c.w as i32, s.c.h as i32, s.c.data.as_ptr() as *const _);
    if s.size != (s.c.w, s.c.h) { (gl.TexImage2D)(TEXTURE_2D, 0, RGBA8 as i32, w, h, 0, RGBA, UNSIGNED_BYTE, d); s.size = (s.c.w, s.c.h); } else { (gl.TexSubImage2D)(TEXTURE_2D, 0, 0, 0, w, h, RGBA, UNSIGNED_BYTE, d); }
} }
