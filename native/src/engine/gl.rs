//! Direkter Zugriff auf OpenGL ES 3: nur die Funktionen, die die Szenen und der Compositor brauchen.
#![allow(non_snake_case, non_upper_case_globals)]
use std::ffi::{c_char, c_void};

macro_rules! gl_api {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? ; )*) => {
        pub struct Gl { $( pub $name: unsafe extern "system" fn($($ty),*) $(-> $ret)? ),* }
        impl Gl {
            /// Lädt alle Funktionen; `Err` nennt die erste, die fehlt.
            pub unsafe fn load(get: impl Fn(&str) -> *const c_void) -> Result<Gl, String> {
                Ok(Gl { $( $name: {
                    let p = get(concat!("gl", stringify!($name)));
                    if p.is_null() { return Err(concat!("gl", stringify!($name)).into()); }
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn($($ty),*) $(-> $ret)?>(p) }
                } ),* })
            }
        }
    };
}

gl_api! {
    ActiveTexture(unit: u32); AttachShader(p: u32, s: u32); BindAttribLocation(p: u32, i: u32, n: *const c_char); BindBuffer(t: u32, b: u32);
    BindFramebuffer(t: u32, f: u32); BindRenderbuffer(t: u32, r: u32); BindTexture(t: u32, x: u32); BindVertexArray(v: u32);
    BlendColor(r: f32, g: f32, b: f32, a: f32); BlendEquation(m: u32); BlendFunc(s: u32, d: u32); BlendFuncSeparate(a: u32, b: u32, c: u32, d: u32);
    BufferData(t: u32, n: isize, d: *const c_void, u: u32); BufferSubData(t: u32, o: isize, n: isize, d: *const c_void);
    BlitFramebuffer(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32, h: i32, m: u32, x: u32);
    CheckFramebufferStatus(t: u32) -> u32; Clear(m: u32); ClearColor(r: f32, g: f32, b: f32, a: f32); ClearDepthf(d: f32); ColorMask(r: u8, g: u8, b: u8, a: u8);
    CompileShader(s: u32); CreateProgram() -> u32; CreateShader(t: u32) -> u32; CullFace(m: u32);
    DeleteBuffers(n: i32, b: *const u32); DeleteFramebuffers(n: i32, b: *const u32); DeleteProgram(p: u32); DeleteRenderbuffers(n: i32, b: *const u32);
    DeleteShader(s: u32); DeleteTextures(n: i32, b: *const u32); DeleteVertexArrays(n: i32, b: *const u32);
    DepthFunc(f: u32); DepthMask(b: u8); Disable(c: u32); DisableVertexAttribArray(i: u32); DrawArrays(m: u32, f: i32, n: i32);
    DrawArraysInstanced(m: u32, f: i32, n: i32, i: i32); DrawElements(m: u32, n: i32, t: u32, o: *const c_void); DrawElementsInstanced(m: u32, n: i32, t: u32, o: *const c_void, i: i32);
    Enable(c: u32); EnableVertexAttribArray(i: u32); Finish(); Flush(); FramebufferRenderbuffer(t: u32, a: u32, r: u32, b: u32);
    FramebufferTexture2D(t: u32, a: u32, x: u32, tex: u32, l: i32); FrontFace(m: u32);
    GenBuffers(n: i32, b: *mut u32); GenFramebuffers(n: i32, b: *mut u32); GenRenderbuffers(n: i32, b: *mut u32); GenTextures(n: i32, b: *mut u32); GenVertexArrays(n: i32, b: *mut u32);
    GenerateMipmap(t: u32); GetActiveUniform(p: u32, i: u32, cap: i32, len: *mut i32, size: *mut i32, ty: *mut u32, name: *mut c_char);
    GetAttribLocation(p: u32, n: *const c_char) -> i32; GetError() -> u32; GetIntegerv(n: u32, v: *mut i32);
    GetProgramInfoLog(p: u32, cap: i32, len: *mut i32, s: *mut c_char); GetProgramiv(p: u32, n: u32, v: *mut i32);
    GetShaderInfoLog(p: u32, cap: i32, len: *mut i32, s: *mut c_char); GetShaderiv(p: u32, n: u32, v: *mut i32); GetString(n: u32) -> *const c_char;
    GetUniformLocation(p: u32, n: *const c_char) -> i32; LineWidth(w: f32); LinkProgram(p: u32);
    MapBufferRange(t: u32, o: isize, n: isize, a: u32) -> *mut c_void; UnmapBuffer(t: u32) -> u8;
    PixelStorei(n: u32, v: i32); ReadPixels(x: i32, y: i32, w: i32, h: i32, f: u32, t: u32, d: *mut c_void); RenderbufferStorage(t: u32, f: u32, w: i32, h: i32);
    Scissor(x: i32, y: i32, w: i32, h: i32); ShaderSource(s: u32, n: i32, src: *const *const c_char, len: *const i32);
    TexImage2D(t: u32, l: i32, i: i32, w: i32, h: i32, b: i32, f: u32, ty: u32, d: *const c_void); TexParameteri(t: u32, n: u32, v: i32); TexParameterf(t: u32, n: u32, v: f32);
    TexStorage2D(t: u32, l: i32, i: u32, w: i32, h: i32); TexSubImage2D(t: u32, l: i32, x: i32, y: i32, w: i32, h: i32, f: u32, ty: u32, d: *const c_void);
    Uniform1f(l: i32, a: f32); Uniform2f(l: i32, a: f32, b: f32); Uniform3f(l: i32, a: f32, b: f32, c: f32); Uniform4f(l: i32, a: f32, b: f32, c: f32, d: f32);
    Uniform1i(l: i32, a: i32); Uniform2i(l: i32, a: i32, b: i32); Uniform1fv(l: i32, n: i32, v: *const f32); Uniform2fv(l: i32, n: i32, v: *const f32); Uniform3fv(l: i32, n: i32, v: *const f32); Uniform4fv(l: i32, n: i32, v: *const f32);
    Uniform1iv(l: i32, n: i32, v: *const i32); UniformMatrix3fv(l: i32, n: i32, t: u8, v: *const f32); UniformMatrix4fv(l: i32, n: i32, t: u8, v: *const f32);
    UseProgram(p: u32); VertexAttribDivisor(i: u32, d: u32); VertexAttribPointer(i: u32, n: i32, t: u32, norm: u8, stride: i32, o: *const c_void); Viewport(x: i32, y: i32, w: i32, h: i32);
}

pub const TEXTURE_2D: u32 = 0x0DE1; pub const TEXTURE0: u32 = 0x84C0; pub const RGBA: u32 = 0x1908; pub const RGBA8: u32 = 0x8058; pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const FRAMEBUFFER: u32 = 0x8D40; pub const COLOR_ATTACHMENT0: u32 = 0x8CE0; pub const LINEAR: i32 = 0x2601; pub const CLAMP: i32 = 0x812F;
pub const MIN_FILTER: u32 = 0x2801; pub const MAG_FILTER: u32 = 0x2800; pub const WRAP_S: u32 = 0x2802; pub const WRAP_T: u32 = 0x2803;
pub const BLEND: u32 = 0x0BE2; pub const ONE: u32 = 1; pub const ZERO: u32 = 0; pub const ONE_MINUS_SRC_COLOR: u32 = 0x0301; pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const ARRAY_BUFFER: u32 = 0x8892; pub const STATIC_DRAW: u32 = 0x88E4; pub const STREAM_DRAW: u32 = 0x88E0; pub const FLOAT: u32 = 0x1406; pub const TRIANGLES: u32 = 4;
pub const VERTEX_SHADER: u32 = 0x8B31; pub const FRAGMENT_SHADER: u32 = 0x8B30; pub const COMPILE_STATUS: u32 = 0x8B81; pub const LINK_STATUS: u32 = 0x8B82;
pub const COLOR_BUFFER_BIT: u32 = 0x4000; pub const UNPACK_ALIGNMENT: u32 = 0x0CF5;
