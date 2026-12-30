//! EGL: auf Windows über ANGLE (Direct3D 11), unter Linux über Mesa. Ein Display für das ganze Programm,
//! pro Szene eine Gruppe von Kontexten, die sich Texturen teilen.
use super::gl::Gl;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

type P = *mut c_void;
macro_rules! egl_api {
    ($( $name:ident ( $($ty:ty),* ) -> $ret:ty ; )*) => {
        #[allow(non_snake_case)]
        struct Fns { $( $name: unsafe extern "system" fn($($ty),*) -> $ret ),* }
        impl Fns { unsafe fn load(l: &libloading::Library) -> Result<Fns, String> { Ok(Fns { $( $name: unsafe { *l.get((if cfg!(windows) { concat!("EGL_", stringify!($name)) } else { concat!("egl", stringify!($name)) }).as_bytes()).map_err(|e| e.to_string())? } ),* }) } }
    };
}
egl_api! {
    GetProcAddress(*const c_char) -> *const c_void; GetDisplay(P) -> P; Initialize(P, *mut i32, *mut i32) -> u32;
    BindAPI(u32) -> u32; ChooseConfig(P, *const i32, *mut P, i32, *mut i32) -> u32; CreateContext(P, P, P, *const i32) -> P; DestroyContext(P, P) -> u32;
    CreateWindowSurface(P, P, P, *const i32) -> P; CreatePbufferSurface(P, P, *const i32) -> P; DestroySurface(P, P) -> u32;
    MakeCurrent(P, P, P, P) -> u32; SwapBuffers(P, P) -> u32; SwapInterval(P, i32) -> u32; GetError() -> i32; ReleaseThread() -> u32;
}

pub struct Egl { f: Fns, dpy: P, config: P, pub gl: Gl, pub info: String, _libs: Vec<libloading::Library> }
unsafe impl Send for Egl {}
unsafe impl Sync for Egl {}

static EGL: OnceLock<Result<Egl, String>> = OnceLock::new();
pub fn egl() -> Result<&'static Egl, String> { EGL.get_or_init(|| unsafe { Egl::open() }).as_ref().map_err(|e| e.clone()) }

#[derive(Clone, Copy, PartialEq)]
pub struct Context(pub P);
#[derive(Clone, Copy, PartialEq)]
pub struct Surface(pub P);

impl Egl {
    unsafe fn open() -> Result<Egl, String> { unsafe {
        let mut libs = vec![];
        let lib = if cfg!(windows) {
            let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_owned())).unwrap_or_default();
            libloading::Library::new(dir.join("av_libglesv2.dll")).map_err(|e| format!("av_libglesv2.dll: {e}"))?
        } else { libloading::Library::new("libEGL.so.1").map_err(|e| e.to_string())? };
        let f = Fns::load(&lib)?;
        let proc = |n: &str| (f.GetProcAddress)(CString::new(n).unwrap().as_ptr());
        let platform = proc("eglGetPlatformDisplayEXT");
        let mut dpy: P = std::ptr::null_mut();
        if !platform.is_null() {
            let get: unsafe extern "system" fn(u32, P, *const i32) -> P = std::mem::transmute(platform);
            // ANGLE: Direct3D 11, sparsamer Grafikchip (EGL_POWER_PREFERENCE_ANGLE = EGL_LOW_POWER_ANGLE). Mesa: ohne Bildschirm.
            let tries: &[(u32, &[i32])] = if cfg!(windows) { &[(0x3202, &[0x3203, 0x3208, 0x3482, 0x0001, 0x3038]), (0x3202, &[0x3203, 0x3208, 0x3038]), (0x3202, &[0x3203, 0x3208, 0x3209, 0x320B, 0x3038])] } else { &[(0x31DD, &[0x3038])] };
            for (p, a) in tries {
                let d = get(*p, std::ptr::null_mut(), a.as_ptr());
                if !d.is_null() && (f.Initialize)(d, std::ptr::null_mut(), std::ptr::null_mut()) != 0 { dpy = d; break; }
            }
        }
        if dpy.is_null() {
            dpy = (f.GetDisplay)(std::ptr::null_mut());
            if (f.Initialize)(dpy, std::ptr::null_mut(), std::ptr::null_mut()) == 0 { return Err(format!("eglInitialize {:x}", (f.GetError)())); }
        }
        (f.BindAPI)(0x30A0);
        let kind = if cfg!(windows) { 0x0004 | 0x0001 } else { 0x0001 };
        let attr = [0x3033, kind, 0x3040, 0x0040, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3025, 0, 0x3038];
        let (mut config, mut n) = (std::ptr::null_mut(), 0);
        if (f.ChooseConfig)(dpy, attr.as_ptr(), &mut config, 1, &mut n) == 0 || n == 0 { return Err("eglChooseConfig".into()); }
        let gles = if cfg!(windows) { None } else { libloading::Library::new("libGLESv2.so.2").ok() };
        let gl = Gl::load(|n| {
            if let Ok(s) = gles.as_ref().unwrap_or(&lib).get::<*const c_void>(n.as_bytes()) { return *s; }
            proc(n)
        })?;
        libs.extend(gles); libs.push(lib);
        let mut e = Egl { f, dpy, config, gl, info: String::new(), _libs: libs };
        // einmal kurz nachsehen, womit gezeichnet wird
        let c = e.context(None)?; let s = e.offscreen(4, 4)?; e.make_current(s, c);
        let text = |n: u32| { let p = (e.gl.GetString)(n); if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } };
        let info = format!("{} | {}", text(0x1F01), text(0x1F02));
        e.release(); e.destroy_surface(s); e.destroy_context(c); e.info = info;
        Ok(e)
    } }
    pub fn context(&self, share: Option<Context>) -> Result<Context, String> {
        let a = [0x3098, 3, 0x3038];
        let c = unsafe { (self.f.CreateContext)(self.dpy, self.config, share.map_or(std::ptr::null_mut(), |c| c.0), a.as_ptr()) };
        if c.is_null() { Err(format!("eglCreateContext {:x}", unsafe { (self.f.GetError)() })) } else { Ok(Context(c)) }
    }
    pub fn offscreen(&self, w: i32, h: i32) -> Result<Surface, String> {
        let a = [0x3057, w, 0x3056, h, 0x3038];
        let s = unsafe { (self.f.CreatePbufferSurface)(self.dpy, self.config, a.as_ptr()) };
        if s.is_null() { Err("eglCreatePbufferSurface".into()) } else { Ok(Surface(s)) }
    }
    /// `composed`: über DirectComposition ausgeben (EGL_DIRECT_COMPOSITION_ANGLE), nötig hinter den Symbolen von Windows 11 24H2
    pub fn window(&self, hwnd: *mut c_void, composed: bool) -> Result<Surface, String> {
        let a = if composed { vec![0x33A5, 1, 0x3038] } else { vec![0x3038] };
        let s = unsafe { (self.f.CreateWindowSurface)(self.dpy, self.config, hwnd, a.as_ptr()) };
        if s.is_null() { Err(format!("eglCreateWindowSurface {:x}", unsafe { (self.f.GetError)() })) } else { Ok(Surface(s)) }
    }
    pub fn make_current(&self, s: Surface, c: Context) -> bool { unsafe { (self.f.MakeCurrent)(self.dpy, s.0, s.0, c.0) != 0 } }
    pub fn release(&self) { let n = std::ptr::null_mut(); unsafe { (self.f.MakeCurrent)(self.dpy, n, n, n); (self.f.ReleaseThread)(); } }
    pub fn swap(&self, s: Surface) -> bool { unsafe { (self.f.SwapBuffers)(self.dpy, s.0) != 0 } }
    pub fn no_vsync(&self) { unsafe { (self.f.SwapInterval)(self.dpy, 0); } }
    pub fn destroy_surface(&self, s: Surface) { unsafe { (self.f.DestroySurface)(self.dpy, s.0); } }
    pub fn destroy_context(&self, c: Context) { unsafe { (self.f.DestroyContext)(self.dpy, c.0); } }
}
