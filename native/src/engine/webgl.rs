//! WebGL 1 und 2 für die Szenen: Die Aufrufe gehen fast unverändert an OpenGL ES 3 weiter.
use super::egl::{Context, Egl, Surface};
use super::gl::*;
use super::js::{Bound, Call, Fun, function};
use super::page::World;
use std::ffi::{CString, c_char, c_void};

/// Wohin eine WebGL-Fläche zeichnet: in ein eigenes Bild, gleich ins Fenster oder, weil sie ganz verdeckt ist, nirgendwohin
#[derive(Clone, Copy, PartialEq)]
pub enum Target { Own, Window, Hidden }

pub struct GlCanvas {
    pub world: *mut World, pub ctx: Context, pub w: i32, pub h: i32, pub tex: u32, fbo: u32, pub target: Target, pub drawn: bool,
    null_bound: (bool, bool), rebind: bool, flip: bool, premul: bool, align: i32, pack_bound: bool, unpack_bound: bool, bound: Vec<Box<Bound<GlCanvas>>>,
    /// Texturen, Puffer und Programme teilen sich alle Kontexte: Sie verschwinden nicht mit dem Kontext, also merken wir sie uns.
    owned: std::collections::HashSet<(Owned, u32)>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Owned { VertexArray, Framebuffer, Buffer, Texture, Renderbuffer, Program, Shader }

type C<'a, 's, 'i> = Call<'a, 's, 'i, GlCanvas>;

impl GlCanvas {
    pub fn new(world: *mut World, w: i32, h: i32) -> Result<Box<GlCanvas>, String> {
        let wd = unsafe { &mut *world }; let ctx = wd.egl.context(Some(wd.root))?;
        let mut c = Box::new(GlCanvas { world, ctx, w: 0, h: 0, tex: 0, fbo: 0, target: Target::Own, drawn: false, null_bound: (true, true), rebind: false, flip: false, premul: false, align: 4, pack_bound: false, unpack_bound: false, bound: vec![], owned: Default::default() });
        c.size(w, h); Ok(c)
    }
    fn egl(&self) -> &'static Egl { unsafe { (*self.world).egl } }
    fn gl(&self) -> &'static Gl { &self.egl().gl }
    pub fn current(&mut self) {
        let w = unsafe { &mut *self.world };
        let s: Surface = if self.target == Target::Window { w.window.unwrap_or(w.dummy) } else { w.dummy };
        w.make_current(s, self.ctx);
        if self.rebind { self.rebind = false; let f = self.default_fb(); let gl = self.gl(); unsafe { if self.null_bound.0 { (gl.BindFramebuffer)(0x8CA9, f); } if self.null_bound.1 { (gl.BindFramebuffer)(0x8CA8, f); } } }
    }
    fn default_fb(&self) -> u32 { if self.target == Target::Own { self.fbo } else { 0 } }
    pub fn aim(&mut self, t: Target) { if self.target != t { self.target = t; self.rebind = true; } }
    pub fn size(&mut self, w: i32, h: i32) {
        self.target = Target::Own; self.current(); let gl = self.gl(); let (w, h) = (w.max(1), h.max(1));
        unsafe {
            if self.fbo == 0 { (gl.GenFramebuffers)(1, &mut self.fbo); (gl.GenTextures)(1, &mut self.tex); }
            let (mut t, mut u) = (0, 0); (gl.GetIntegerv)(0x8069, &mut t); (gl.GetIntegerv)(0x88EF, &mut u);
            (gl.BindBuffer)(0x88EC, 0); (gl.BindTexture)(TEXTURE_2D, self.tex);
            if (w, h) != (self.w, self.h) { (gl.TexImage2D)(TEXTURE_2D, 0, RGBA as i32, w, h, 0, RGBA, UNSIGNED_BYTE, std::ptr::null()); }
            for (k, v) in [(MIN_FILTER, LINEAR), (MAG_FILTER, LINEAR), (WRAP_S, CLAMP), (WRAP_T, CLAMP)] { (gl.TexParameteri)(TEXTURE_2D, k, v); }
            (gl.BindTexture)(TEXTURE_2D, t as u32); (gl.BindBuffer)(0x88EC, u as u32);
            (gl.BindFramebuffer)(FRAMEBUFFER, self.fbo); (gl.FramebufferTexture2D)(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, self.tex, 0);
            if self.w == 0 { (gl.Viewport)(0, 0, w, h); }
        }
        self.w = w; self.h = h; self.null_bound = (true, true); self.rebind = false;
    }
    pub fn object<'s>(&mut self, scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Object> {
        let me: *mut GlCanvas = self; let o = v8::Object::new(scope);
        for (n, v) in super::glconst::CONSTANTS { let k = v8::String::new(scope, n).unwrap(); let v = v8::Number::new(scope, *v); o.set(scope, k.into(), v.into()); }
        for (n, f) in FUNCTIONS { self.bound.push(Box::new(Bound { on: me, f: *f, before: GlCanvas::current })); let k = v8::String::new(scope, n).unwrap(); let v = function(scope, self.bound.last().unwrap()); o.set(scope, k.into(), v.into()); }
        for (n, v) in [("drawingBufferWidth", self.w), ("drawingBufferHeight", self.h)] { let k = v8::String::new(scope, n).unwrap(); let v = v8::Integer::new(scope, v); o.set(scope, k.into(), v.into()); }
        o
    }
}
impl Drop for GlCanvas { fn drop(&mut self) {
    self.target = Target::Own; self.rebind = false; self.current(); let gl = self.gl();
    unsafe {
        (gl.UseProgram)(0); (gl.BindVertexArray)(0); let mut l: Vec<_> = self.owned.drain().collect(); l.sort(); // erst, was andere festhält
        for (k, v) in l { match k { Owned::VertexArray => (gl.DeleteVertexArrays)(1, &v), Owned::Framebuffer => (gl.DeleteFramebuffers)(1, &v), Owned::Buffer => (gl.DeleteBuffers)(1, &v), Owned::Texture => (gl.DeleteTextures)(1, &v), Owned::Renderbuffer => (gl.DeleteRenderbuffers)(1, &v), Owned::Program => (gl.DeleteProgram)(v), Owned::Shader => (gl.DeleteShader)(v) } }
        (gl.DeleteFramebuffers)(1, &self.fbo); (gl.DeleteTextures)(1, &self.tex); (gl.Flush)();
    }
    let w = unsafe { &mut *self.world }; w.make_current(w.dummy, w.root); self.egl().destroy_context(self.ctx);
} }

fn cstr(s: String) -> CString { CString::new(s.replace('\0', "")).unwrap() }
fn made(c: &mut C, k: Owned, f: unsafe extern "system" fn(i32, *mut u32)) { let mut v = 0; unsafe { f(1, &mut v) }; c.on.owned.insert((k, v)); c.give_int(v as i32); }
fn gone(c: &mut C, k: Owned, f: unsafe extern "system" fn(i32, *const u32)) { let v = c.u(0); c.on.owned.remove(&(k, v)); if v != 0 { unsafe { f(1, &v) } } }
fn log(c: &mut C, get: unsafe extern "system" fn(u32, i32, *mut i32, *mut c_char)) { let mut b = vec![0u8; 4096]; let mut n = 0; unsafe { get(c.u(0), 4096, &mut n, b.as_mut_ptr() as *mut c_char) }; let s = String::from_utf8_lossy(&b[..n.max(0) as usize]).into_owned(); c.give_text(&s); }

/// Bild, das an eine Textur geht: Größe und Daten
struct Source { w: i32, h: i32, data: Vec<u8> }
fn source(c: &mut C, n: i32) -> Option<Source> {
    let o = v8::Local::<v8::Object>::try_from(c.args.get(n)).ok()?;
    let k = v8::String::new(c.scope, "_src").unwrap();
    let (w, h, mut data, premultiplied);
    if let Some(f) = o.get(c.scope, k.into()).and_then(|f| v8::Local::<v8::Function>::try_from(f).ok()) {
        let id = f.call(c.scope, o.into(), &[])?.int32_value(c.scope)?;
        let world = unsafe { &mut *c.on.world }; world.flatten(id); let s = world.canvases.get(&id)?; w = s.c.w as i32; h = s.c.h as i32; data = s.c.data.clone(); premultiplied = true;
    } else {
        let dim = |n: &str| { let k = v8::String::new(c.scope, n).unwrap(); o.get(c.scope, k.into()) };
        w = dim("width")?.int32_value(c.scope)?; h = { let k = v8::String::new(c.scope, "height").unwrap(); o.get(c.scope, k.into())?.int32_value(c.scope)? };
        let k = v8::String::new(c.scope, "data").unwrap(); let v = v8::Local::<v8::ArrayBufferView>::try_from(o.get(c.scope, k.into())?).ok()?;
        data = unsafe { std::slice::from_raw_parts(v.data() as *const u8, v.byte_length()) }.to_vec(); premultiplied = false;
    }
    if premultiplied && !c.on.premul { for p in data.chunks_exact_mut(4) { if p[3] != 255 { super::canvas::unmul(p); } } }
    if c.on.flip { let r = w as usize * 4; let mut f = Vec::with_capacity(data.len()); for l in data.chunks_exact(r).rev() { f.extend_from_slice(l); } data = f; }
    Some(Source { w, h, data })
}
fn with_align(c: &mut C, a: i32, f: impl FnOnce(&Gl)) { let gl = c.on.gl(); unsafe { (gl.PixelStorei)(UNPACK_ALIGNMENT, a); f(gl); (gl.PixelStorei)(UNPACK_ALIGNMENT, c.on.align); } }
/// Daten aus Argument n: Feld (mit Versatz), Zahl als Versatz im Puffer oder nichts
fn data_ptr(c: &mut C, n: i32) -> *const c_void {
    if c.on.unpack_bound && c.args.get(n).is_number() { return c.num(n) as usize as *const c_void; }
    let off = if c.len() > n + 1 { c.num(n + 1) as usize } else { 0 };
    let size = v8::Local::<v8::TypedArray>::try_from(c.args.get(n)).map_or(1, |t| t.byte_length() / t.length().max(1));
    match c.bytes(n) { Some(b) if !b.is_empty() && off * size < b.len() => unsafe { b.as_ptr().add(off * size) as *const c_void }, _ => std::ptr::null() }
}
fn uniform(c: &mut C, n: usize, f: unsafe extern "system" fn(i32, i32, *const f32)) { let l = c.i(0) - 1; if l < 0 { return; } let v = c.floats(1); if v.len() >= n { unsafe { f(l, (v.len() / n) as i32, v.as_ptr()) } } }
fn matrix(c: &mut C, n: usize, f: unsafe extern "system" fn(i32, i32, u8, *const f32)) { let l = c.i(0) - 1; if l < 0 { return; } let v = c.floats(2); if v.len() >= n { unsafe { f(l, (v.len() / n) as i32, 0, v.as_ptr()) } } }

macro_rules! table { ($( $name:literal => |$c:ident, $g:ident| $body:expr ; )*) => { &[ $( ($name, { fn f($c: &mut C) { #[allow(unused_variables)] let $g = $c.on.gl(); #[allow(unused_unsafe)] unsafe { $body; } } f }) ),* ] } }

const FUNCTIONS: &[(&str, Fun<GlCanvas>)] = table! {
    "activeTexture" => |c, g| (g.ActiveTexture)(c.u(0)); "attachShader" => |c, g| (g.AttachShader)(c.u(0), c.u(1));
    "bindAttribLocation" => |c, g| { let s = cstr(c.text(2)); (g.BindAttribLocation)(c.u(0), c.u(1), s.as_ptr()) };
    "bindBuffer" => |c, g| { let (t, b) = (c.u(0), c.u(1)); if t == 0x88EB { c.on.pack_bound = b != 0; } if t == 0x88EC { c.on.unpack_bound = b != 0; } (g.BindBuffer)(t, b) };
    "bindFramebuffer" => |c, g| { let (t, f) = (c.u(0), c.u(1)); if t != 0x8CA8 { c.on.null_bound.0 = f == 0; } if t != 0x8CA9 { c.on.null_bound.1 = f == 0; } let f = if f == 0 { c.on.default_fb() } else { f }; (g.BindFramebuffer)(t, f) };
    "bindRenderbuffer" => |c, g| (g.BindRenderbuffer)(c.u(0), c.u(1)); "bindTexture" => |c, g| (g.BindTexture)(c.u(0), c.u(1)); "bindVertexArray" => |c, g| (g.BindVertexArray)(c.u(0));
    "blendColor" => |c, g| (g.BlendColor)(c.f(0), c.f(1), c.f(2), c.f(3)); "blendEquation" => |c, g| (g.BlendEquation)(c.u(0)); "blendFunc" => |c, g| (g.BlendFunc)(c.u(0), c.u(1)); "blendFuncSeparate" => |c, g| (g.BlendFuncSeparate)(c.u(0), c.u(1), c.u(2), c.u(3));
    "blitFramebuffer" => |c, g| (g.BlitFramebuffer)(c.i(0), c.i(1), c.i(2), c.i(3), c.i(4), c.i(5), c.i(6), c.i(7), c.u(8), c.u(9));
    "bufferData" => |c, g| { let (t, u) = (c.u(0), c.u(2)); if c.args.get(1).is_number() { let n = c.num(1) as usize; let zero = vec![0u8; n]; (g.BufferData)(t, n as isize, zero.as_ptr() as *const c_void, u) } else if let Some(b) = c.bytes(1) { (g.BufferData)(t, b.len() as isize, b.as_ptr() as *const c_void, u) } };
    "bufferSubData" => |c, g| { let (t, o) = (c.u(0), c.num(1) as isize); if let Some(b) = c.bytes(2) { if !b.is_empty() { (g.BufferSubData)(t, o, b.len() as isize, b.as_ptr() as *const c_void) } } };
    "checkFramebufferStatus" => |c, g| { let v = (g.CheckFramebufferStatus)(c.u(0)); c.give(v as f64) }; "clear" => |c, g| { if c.on.null_bound.0 { c.on.drawn = true; } (g.Clear)(c.u(0)) }; "clearColor" => |c, g| (g.ClearColor)(c.f(0), c.f(1), c.f(2), c.f(3)); "clearDepth" => |c, g| (g.ClearDepthf)(c.f(0));
    "colorMask" => |c, g| (g.ColorMask)(c.i(0) as u8, c.i(1) as u8, c.i(2) as u8, c.i(3) as u8); "compileShader" => |c, g| (g.CompileShader)(c.u(0)); "createBuffer" => |c, g| made(c, Owned::Buffer, g.GenBuffers); "createFramebuffer" => |c, g| made(c, Owned::Framebuffer, g.GenFramebuffers);
    "createProgram" => |c, g| { let v = (g.CreateProgram)(); c.on.owned.insert((Owned::Program, v)); c.give_int(v as i32) }; "createRenderbuffer" => |c, g| made(c, Owned::Renderbuffer, g.GenRenderbuffers); "createShader" => |c, g| { let v = (g.CreateShader)(c.u(0)); c.on.owned.insert((Owned::Shader, v)); c.give_int(v as i32) }; "createTexture" => |c, g| made(c, Owned::Texture, g.GenTextures); "createVertexArray" => |c, g| made(c, Owned::VertexArray, g.GenVertexArrays);
    "cullFace" => |c, g| (g.CullFace)(c.u(0)); "deleteBuffer" => |c, g| gone(c, Owned::Buffer, g.DeleteBuffers); "deleteFramebuffer" => |c, g| gone(c, Owned::Framebuffer, g.DeleteFramebuffers); "deleteProgram" => |c, g| { let v = c.u(0); c.on.owned.remove(&(Owned::Program, v)); (g.DeleteProgram)(v) }; "deleteRenderbuffer" => |c, g| gone(c, Owned::Renderbuffer, g.DeleteRenderbuffers); "deleteShader" => |c, g| { let v = c.u(0); c.on.owned.remove(&(Owned::Shader, v)); (g.DeleteShader)(v) }; "deleteTexture" => |c, g| gone(c, Owned::Texture, g.DeleteTextures); "deleteVertexArray" => |c, g| gone(c, Owned::VertexArray, g.DeleteVertexArrays);
    "depthFunc" => |c, g| (g.DepthFunc)(c.u(0)); "depthMask" => |c, g| (g.DepthMask)(c.i(0) as u8); "disable" => |c, g| (g.Disable)(c.u(0)); "disableVertexAttribArray" => |c, g| (g.DisableVertexAttribArray)(c.u(0));
    "drawArrays" => |c, g| { if c.on.skip() { return; } (g.DrawArrays)(c.u(0), c.i(1), c.i(2)) }; "drawArraysInstanced" => |c, g| { if c.on.skip() { return; } (g.DrawArraysInstanced)(c.u(0), c.i(1), c.i(2), c.i(3)) };
    "drawElements" => |c, g| { if c.on.skip() { return; } (g.DrawElements)(c.u(0), c.i(1), c.u(2), c.num(3) as usize as *const c_void) }; "drawElementsInstanced" => |c, g| { if c.on.skip() { return; } (g.DrawElementsInstanced)(c.u(0), c.i(1), c.u(2), c.num(3) as usize as *const c_void, c.i(4)) };
    "enable" => |c, g| (g.Enable)(c.u(0)); "enableVertexAttribArray" => |c, g| (g.EnableVertexAttribArray)(c.u(0)); "finish" => |c, g| (g.Finish)(); "flush" => |c, g| (g.Flush)();
    "framebufferRenderbuffer" => |c, g| (g.FramebufferRenderbuffer)(c.u(0), c.u(1), c.u(2), c.u(3)); "framebufferTexture2D" => |c, g| (g.FramebufferTexture2D)(c.u(0), c.u(1), c.u(2), c.u(3), c.i(4)); "frontFace" => |c, g| (g.FrontFace)(c.u(0)); "generateMipmap" => |c, g| (g.GenerateMipmap)(c.u(0));
    "getActiveUniform" => |c, g| { let mut b = [0u8; 256]; let (mut n, mut size, mut ty) = (0, 0, 0); (g.GetActiveUniform)(c.u(0), c.u(1), 256, &mut n, &mut size, &mut ty, b.as_mut_ptr() as *mut c_char);
        let o = v8::Object::new(c.scope); let name = v8::String::new(c.scope, &String::from_utf8_lossy(&b[..n as usize])).unwrap(); let k = v8::String::new(c.scope, "name").unwrap(); o.set(c.scope, k.into(), name.into());
        for (k, v) in [("size", size), ("type", ty as i32)] { let k = v8::String::new(c.scope, k).unwrap(); let v = v8::Integer::new(c.scope, v); o.set(c.scope, k.into(), v.into()); } c.rv.set(o.into()) };
    "getAttribLocation" => |c, g| { let s = cstr(c.text(1)); let v = (g.GetAttribLocation)(c.u(0), s.as_ptr()); c.give_int(v) };
    "getBufferSubData" => |c, g| { let (t, o) = (c.u(0), c.num(1) as isize); if let Some(b) = c.bytes(2) { let p = (g.MapBufferRange)(t, o, b.len() as isize, 1); if !p.is_null() { std::ptr::copy_nonoverlapping(p as *const u8, b.as_mut_ptr(), b.len()); (g.UnmapBuffer)(t); } } };
    "getError" => |c, g| { let v = (g.GetError)(); c.give_int(v as i32) }; "getContextAttributes" => |c, g| { let o = v8::Object::new(c.scope); c.rv.set(o.into()) };
    "getExtension" => |c, g| { let n = c.text(0); if matches!(n.as_str(), "EXT_color_buffer_float" | "EXT_color_buffer_half_float" | "OES_texture_float_linear" | "OES_texture_half_float_linear") { let o = v8::Object::new(c.scope); c.rv.set(o.into()) } else { c.rv.set_null() } };
    "getParameter" => |c, g| { let p = c.u(0); if (0x1F00..=0x1F02).contains(&p) || p == 0x8B8C { let s = (g.GetString)(p); if !s.is_null() { let s = std::ffi::CStr::from_ptr(s).to_string_lossy().into_owned(); c.give_text(&s) } } else { let mut v = [0; 4]; (g.GetIntegerv)(p, v.as_mut_ptr()); c.give_int(v[0]) } };
    "getProgramInfoLog" => |c, g| log(c, g.GetProgramInfoLog); "getShaderInfoLog" => |c, g| log(c, g.GetShaderInfoLog); "getSupportedExtensions" => |c, g| { let a = v8::Array::new(c.scope, 0); c.rv.set(a.into()) };
    "getProgramParameter" => |c, g| { let (p, n) = (c.u(0), c.u(1)); let mut v = 0; (g.GetProgramiv)(p, n, &mut v); if n == LINK_STATUS || n == 0x8B83 { c.rv.set_bool(v != 0) } else { c.give_int(v) } };
    "getShaderParameter" => |c, g| { let (p, n) = (c.u(0), c.u(1)); let mut v = 0; (g.GetShaderiv)(p, n, &mut v); if n == COMPILE_STATUS { c.rv.set_bool(v != 0) } else { c.give_int(v) } };
    "getUniformLocation" => |c, g| { let s = cstr(c.text(1)); let v = (g.GetUniformLocation)(c.u(0), s.as_ptr()); if v < 0 { c.rv.set_null() } else { c.give_int(v + 1) } };
    "isContextLost" => |c, g| c.rv.set_bool(false); "lineWidth" => |c, g| (g.LineWidth)(c.f(0)); "linkProgram" => |c, g| (g.LinkProgram)(c.u(0));
    "pixelStorei" => |c, g| { let (n, v) = (c.u(0), c.i(1)); match n { 0x9240 => c.on.flip = v != 0, 0x9241 => c.on.premul = v != 0, 0x9243 => {} _ => { if n == UNPACK_ALIGNMENT { c.on.align = v; } (g.PixelStorei)(n, v) } } };
    "readPixels" => |c, g| { let (x, y, w, h, f, t) = (c.i(0), c.i(1), c.i(2), c.i(3), c.u(4), c.u(5)); if c.on.pack_bound { let o = c.num(6) as usize; (g.ReadPixels)(x, y, w, h, f, t, o as *mut c_void) } else if let Some(b) = c.bytes(6) { if b.len() >= (w.max(0) as usize) * (h.max(0) as usize) * 4 || t != UNSIGNED_BYTE { (g.ReadPixels)(x, y, w, h, f, t, b.as_mut_ptr() as *mut c_void) } } };
    "renderbufferStorage" => |c, g| (g.RenderbufferStorage)(c.u(0), c.u(1), c.i(2), c.i(3)); "scissor" => |c, g| (g.Scissor)(c.i(0), c.i(1), c.i(2), c.i(3));
    "shaderSource" => |c, g| { let s = c.text(1); let (p, n) = (s.as_ptr() as *const c_char, s.len() as i32); (g.ShaderSource)(c.u(0), 1, &p, &n) };
    "texImage2D" => |c, g| { let (t, l, i) = (c.u(0), c.i(1), c.i(2)); if c.len() <= 6 { let (f, ty) = (c.u(3), c.u(4)); if let Some(s) = source(c, 5) { with_align(c, 4, |g| (g.TexImage2D)(t, l, i, s.w, s.h, 0, f, ty, s.data.as_ptr() as *const c_void)) } }
        else { let (w, h, b, f, ty) = (c.i(3), c.i(4), c.i(5), c.u(6), c.u(7)); let p = data_ptr(c, 8); if p.is_null() && !c.on.unpack_bound && ty == UNSIGNED_BYTE { let z = vec![0u8; (w.max(0) as usize) * (h.max(0) as usize) * 4]; (g.TexImage2D)(t, l, i, w, h, b, f, ty, z.as_ptr() as *const c_void) } else { (g.TexImage2D)(t, l, i, w, h, b, f, ty, p) } } };
    "texSubImage2D" => |c, g| { let (t, l, x, y) = (c.u(0), c.i(1), c.i(2), c.i(3)); if c.len() <= 7 { let (f, ty) = (c.u(4), c.u(5)); if let Some(s) = source(c, 6) { with_align(c, 4, |g| (g.TexSubImage2D)(t, l, x, y, s.w, s.h, f, ty, s.data.as_ptr() as *const c_void)) } }
        else { let (w, h, f, ty) = (c.i(4), c.i(5), c.u(6), c.u(7)); let p = data_ptr(c, 8); if !p.is_null() || c.on.unpack_bound { (g.TexSubImage2D)(t, l, x, y, w, h, f, ty, p) } } };
    "texParameteri" => |c, g| (g.TexParameteri)(c.u(0), c.u(1), c.i(2)); "texParameterf" => |c, g| (g.TexParameterf)(c.u(0), c.u(1), c.f(2)); "texStorage2D" => |c, g| (g.TexStorage2D)(c.u(0), c.i(1), c.u(2), c.i(3), c.i(4));
    "uniform1f" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform1f)(l, c.f(1)) } }; "uniform2f" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform2f)(l, c.f(1), c.f(2)) } }; "uniform3f" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform3f)(l, c.f(1), c.f(2), c.f(3)) } }; "uniform4f" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform4f)(l, c.f(1), c.f(2), c.f(3), c.f(4)) } };
    "uniform1i" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform1i)(l, c.i(1)) } }; "uniform2i" => |c, g| { let l = c.i(0) - 1; if l >= 0 { (g.Uniform2i)(l, c.i(1), c.i(2)) } };
    "uniform1fv" => |c, g| uniform(c, 1, g.Uniform1fv); "uniform2fv" => |c, g| uniform(c, 2, g.Uniform2fv); "uniform3fv" => |c, g| uniform(c, 3, g.Uniform3fv); "uniform4fv" => |c, g| uniform(c, 4, g.Uniform4fv);
    "uniform1iv" => |c, g| { let l = c.i(0) - 1; let v: Vec<i32> = c.floats(1).iter().map(|x| *x as i32).collect(); if l >= 0 { (g.Uniform1iv)(l, v.len() as i32, v.as_ptr()) } };
    "uniformMatrix3fv" => |c, g| matrix(c, 9, g.UniformMatrix3fv); "uniformMatrix4fv" => |c, g| matrix(c, 16, g.UniformMatrix4fv); "useProgram" => |c, g| (g.UseProgram)(c.u(0));
    "vertexAttribDivisor" => |c, g| (g.VertexAttribDivisor)(c.u(0), c.u(1)); "vertexAttribPointer" => |c, g| (g.VertexAttribPointer)(c.u(0), c.i(1), c.u(2), c.i(3) as u8, c.i(4), c.num(5) as usize as *const c_void); "viewport" => |c, g| (g.Viewport)(c.i(0), c.i(1), c.i(2), c.i(3));
};
impl GlCanvas { /// Zeichnet dieser Aufruf auf die sichtbare Fläche? Verdeckte Flächen sparen sich die Arbeit.
    fn skip(&mut self) -> bool { if self.null_bound.0 { self.drawn = true; return self.target == Target::Hidden; } false } }
