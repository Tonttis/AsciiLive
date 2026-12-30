//! Eine Szene in ihrem eigenen Thread: JavaScript, Zeitgeber, Bilder pro Sekunde, Nachrichten von der App.
use super::canvas::Gradient;
use super::compositor::{Compositor, Layer, Slot};
use super::egl::{Context, Egl, Surface};
use super::js::{Bound, function};
use super::text::{Font, Fonts};
use super::webgl::GlCanvas;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

pub const POINTS: usize = 1 << 16;
const SHIM: &str = include_str!("shim.js");
/// Nur diese Server darf eine Szene ansprechen: Wetter und die Seite des Projekts
const HOSTS: &[&str] = &["api.open-meteo.com", "geocoding-api.open-meteo.com", "samet04.github.io"];

pub enum Msg { Host(String), Pause(bool), Size(i32, i32, f32), Go(String), Net(i32, i32, i32, Vec<u8>), Shot(Sender<(i32, i32, Vec<u8>)>), Eval(String, Sender<String>), Window(Sender<Vec<u8>>), Stats(Sender<Stats>), Quit(Sender<()>) }
#[derive(Default, Clone, Debug)]
pub struct Stats { pub frames: u64, pub busy_ms: f64, pub js_ms: f64, pub heap_mb: f64, pub first_ms: f64 }
pub enum Event { Loaded, Failed(String), Log(i32, String), Post(String) }
type Events = Box<dyn Fn(Event) + Send>;

/// Was eine Szene zum Start braucht. `root`: Ordner mit allen Wallpapern, `window`: HWND oder nichts (Bild im Speicher).
pub struct Options { pub root: PathBuf, pub url: String, pub size: (i32, i32), pub dpr: f32, pub window: Option<isize>, pub store: PathBuf, pub direct: bool, pub composed: bool }
/// Briefkasten einer Szene
#[derive(Clone)]
pub struct Tx { id: u64, to: Sender<Order> }
impl Tx { pub fn send(&self, m: Msg) -> bool { self.to.send(Order::To(self.id, m)).is_ok() } }
enum Order { Start(u64, Box<Options>, Tx, Events), To(u64, Msg) }

/// Alle Szenen laufen in einem einzigen Thread, auch auf mehreren Monitoren. ANGLE verträgt es nicht, wenn mehrere Threads
/// gleichzeitig mit demselben Grafikgerät zeichnen, und eine V8-Umgebung für alle spart Speicher.
fn studio() -> &'static Sender<Order> {
    static TO: OnceLock<Sender<Order>> = OnceLock::new();
    TO.get_or_init(|| { let (tx, rx) = channel(); std::thread::Builder::new().name("Szenen".into()).stack_size(8 << 20).spawn(move || work(rx)).expect("Thread"); tx })
}
pub struct Scene { pub tx: Tx }
impl Scene {
    pub fn start(o: Options, events: impl Fn(Event) + Send + 'static) -> Scene {
        static NEXT: AtomicU64 = AtomicU64::new(1); let to = studio().clone(); let tx = Tx { id: NEXT.fetch_add(1, Ordering::Relaxed), to };
        let _ = tx.to.send(Order::Start(tx.id, Box::new(o), tx.clone(), Box::new(events))); Scene { tx }
    }
    pub fn send(&self, m: Msg) { self.tx.send(m); }
    /// Beenden und warten, bis Fenster und Grafikspeicher frei sind
    pub fn stop(self) { let (a, b) = channel(); if self.tx.send(Msg::Quit(a)) { let _ = b.recv_timeout(Duration::from_secs(5)); } }
}
/// Einmal pro Programm: V8 starten. Ein Hilfsthread reicht, die Szenen sind klein.
pub fn init() {
    v8::V8::set_flags_from_string("--single-threaded-gc --stack-size=1900 --max-heap-size=512");
    let p = v8::new_default_platform(1, false).make_shared(); v8::V8::initialize_platform(p); v8::V8::initialize();
}
pub fn short(u: &str) -> &str { u.split('?').next().unwrap_or(u).trim_start_matches("https://app.asciilive.example/").trim_end_matches("/index.html") }

thread_local! { /// Was im Zeichen-Thread gerade aktiv ist, über alle Szenen hinweg
    static CURRENT: Cell<Option<(Surface, Context)>> = const { Cell::new(None) }; }

pub struct World {
    pub egl: &'static Egl, pub root: Context, pub dummy: Surface, pub window: Option<Surface>, pub direct_ok: bool,
    pub canvases: HashMap<i32, Slot>, pub gls: HashMap<i32, Box<GlCanvas>>, pub grads: HashMap<i32, Rc<Gradient>>, pub fonts: Fonts, pub font_list: Vec<Font>, pub comp: Compositor,
    pub tx: Tx, pub events: Events, pub closing: Vec<i32>, pub mail: Vec<(i32, String)>, opening: Vec<(i32, String)>, next: i32, t0: Instant, files: PathBuf, store: BTreeMap<String, String>, store_file: PathBuf,
}
impl World {
    pub fn now(&self) -> f64 { self.t0.elapsed().as_secs_f64() * 1000.0 }
    pub fn id(&mut self) -> i32 { self.next += 1; self.next }
    pub fn log(&self, k: i32, t: &str) { (self.events)(Event::Log(k, t.into())) }
    pub fn make_current(&mut self, s: Surface, c: Context) { CURRENT.with(|k| if k.get() != Some((s, c)) { self.egl.make_current(s, c); k.set(Some((s, c))); }) }
    pub fn drop_canvas(&mut self, id: i32) { if let Some(s) = self.canvases.remove(&id) { if s.tex != 0 { self.make_current(self.dummy, self.root); unsafe { (self.egl.gl.DeleteTextures)(1, &s.tex) } } } }
    /// Datei aus dem Ordner der Wallpaper, nie von woanders
    pub fn read(&self, p: &str) -> Option<Vec<u8>> {
        let rel = Path::new(p.trim_start_matches('/')); if rel.components().any(|c| !matches!(c, Component::Normal(_))) { return None; }
        let full = self.files.join(rel).canonicalize().ok()?; if !full.starts_with(self.files.canonicalize().ok()?) { return None; } std::fs::read(full).ok()
    }
    pub fn fetch(&self, page: i32, id: i32, url: String) {
        let ok = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).is_some_and(|h| HOSTS.contains(&h)); let tx = self.tx.clone();
        if !ok { self.log(1, &format!("Adresse nicht erlaubt: {url}")); let _ = tx.send(Msg::Net(page, id, 0, vec![])); return; }
        std::thread::spawn(move || { let (s, b) = crate::net::get(&url).unwrap_or((0, vec![])); let _ = tx.send(Msg::Net(page, id, s, b)); });
    }
    pub fn open_frame(&mut self, url: String) -> i32 { let id = self.id(); self.opening.push((id, url)); id }
    pub fn store_set(&mut self, k: String, v: String) { self.store.insert(k, v); if let Ok(t) = serde_json::to_string(&self.store) { let _ = std::fs::write(&self.store_file, t); } }
}

/// Eine Seite: das Wallpaper selbst (Nummer 0) oder die zweite Szene, die darüberliegt
pub struct Page { pub world: *mut World, pub id: i32, pub url: String, pub args: *mut f64, pub points: *const f32, layers: *const f64, pub rate: f64, pub gls: Vec<i32>, ctx: Option<v8::Global<v8::Context>>, bound: Vec<Box<Bound<Page>>>, last: Vec<Layer>, frames_at: f64, waiting: bool, timer: f64, errors: u32 }

type Iso = v8::OwnedIsolate;
impl Page {
    fn new(iso: &mut Iso, world: *mut World, id: i32, url: String, size: (i32, i32), dpr: f32) -> Box<Page> {
        let mut p = Box::new(Page { world, id, url, args: std::ptr::null_mut(), points: std::ptr::null(), layers: std::ptr::null(), rate: 60.0, gls: vec![], ctx: None, bound: vec![], last: vec![], frames_at: 0.0, waiting: false, timer: 0.0, errors: 0 });
        let me: *mut Page = &mut *p;
        {
            v8::scope!(let hs, iso); let ctx = v8::Context::new(hs, Default::default()); p.ctx = Some(v8::Global::new(hs, ctx)); let scope = &mut v8::ContextScope::new(hs, ctx);
            let n = v8::Object::new(scope);
            for (name, f) in super::natives::FUNCTIONS { p.bound.push(Box::new(Bound { on: me, f: *f, before: |_| {} })); let k = v8::String::new(scope, name).unwrap(); let v = function(scope, p.bound.last().unwrap()); n.set(scope, k.into(), v.into()); }
            let field = |bytes: usize| { let b = v8::ArrayBuffer::new(scope, bytes); (b.data().unwrap().as_ptr(), b) };
            let (a, ab) = field(32 * 8); let (q, pb) = field(POINTS * 4); let (l, lb) = field(16 * 16 * 8); p.args = a as *mut f64; p.points = q as *const f32; p.layers = l as *const f64;
            let av = v8::Float64Array::new(scope, ab, 0, 32).unwrap(); let pv = v8::Float32Array::new(scope, pb, 0, POINTS).unwrap(); let lv = v8::Float64Array::new(scope, lb, 0, 256).unwrap();
            let w = unsafe { &*world }; let lang = p.url.split(['?', '&']).find_map(|q| q.strip_prefix("lang=")).unwrap_or("en").to_string();
            let cfg = serde_json::json!({ "url": p.url, "w": size.0 as f32 / dpr, "h": size.1 as f32 / dpr, "dpr": dpr, "lang": lang, "child": id != 0, "store": serde_json::to_string(&w.store).unwrap_or_default() }).to_string();
            let cfg = v8::String::new(scope, &cfg).unwrap(); let cfg = v8::json::parse(scope, cfg).unwrap();
            let code = v8::String::new(scope, SHIM).unwrap(); let f = v8::Script::compile(scope, code, None).unwrap().run(scope).unwrap(); let f = v8::Local::<v8::Function>::try_from(f).unwrap(); let g = ctx.global(scope);
            if f.call(scope, g.into(), &[n.into(), av.into(), pv.into(), lv.into(), cfg]).is_none() { w.log(2, "shim.js"); }
            // Seite lesen und ihre Skripte der Reihe nach ausführen
            let path = p.url.trim_start_matches("https://app.asciilive.example").split('?').next().unwrap().to_string(); let dir = path.rsplit_once('/').map_or("", |d| d.0).to_string();
            match w.read(&path) { None => w.log(2, &format!("{path} fehlt")), Some(html) => { let html = String::from_utf8_lossy(&html).into_owned(); for s in html.split("<script").skip(1) { if let Some(src) = s.split('>').next().and_then(|t| t.split("src=\"").nth(1)).and_then(|t| t.split('"').next()) { let f = join(&dir, src); if !p.run_file(scope, &f) { w.log(2, &format!("{f} nicht ausgeführt")); } } } } }
        }
        iso.perform_microtask_checkpoint(); p
    }
    pub fn run_file(&mut self, scope: &mut v8::PinScope, path: &str) -> bool {
        let w = unsafe { &*self.world }; let Some(src) = w.read(path) else { return false }; let src = String::from_utf8_lossy(&src);
        v8::tc_scope!(let tc, scope); let (Some(code), Some(name)) = (v8::String::new(tc, src.trim_start_matches('\u{feff}')), v8::String::new(tc, path)) else { return false };
        let origin = v8::ScriptOrigin::new(tc, name.into(), 0, 0, false, 0, None, false, false, false, None);
        if v8::Script::compile(tc, code, Some(&origin)).and_then(|s| s.run(tc)).is_some() { return true; }
        let t = tc.stack_trace().or(tc.exception()).map(|e| e.to_rust_string_lossy(tc)).unwrap_or_default(); w.log(2, &t); false
    }
    /// Ruft eine der Funktionen auf, die shim.js bereitstellt.
    fn call(&mut self, iso: &mut Iso, name: &str, arg: &[Arg]) -> f64 {
        let Some(ctx) = &self.ctx else { return 0.0 }; let r;
        {
            v8::scope!(let hs, iso); let ctx = v8::Local::new(hs, ctx); let scope = &mut v8::ContextScope::new(hs, ctx); v8::tc_scope!(let tc, scope);
            let k = v8::String::new(tc, name).unwrap(); let g = ctx.global(tc); let Some(Ok(f)) = g.get(tc, k.into()).map(v8::Local::<v8::Function>::try_from) else { return 0.0 };
            let args: Vec<v8::Local<v8::Value>> = arg.iter().map(|a| match a { Arg::N(n) => v8::Number::new(tc, *n).into(), Arg::S(s) => v8::String::new(tc, s).unwrap().into(), Arg::B(b) => super::js::buffer(tc, b.clone()).into() }).collect();
            r = match f.call(tc, g.into(), &args) { Some(v) => v.number_value(tc).unwrap_or(0.0), None => { let t = tc.stack_trace().or(tc.exception()).map(|e| e.to_rust_string_lossy(tc)).unwrap_or_default(); self.errors += 1; if self.errors < 20 { unsafe { &*self.world }.log(2, &t); } 0.0 } };
        }
        iso.perform_microtask_checkpoint(); r
    }
    fn eval(&mut self, iso: &mut Iso, code: &str) -> String {
        let r; { v8::scope!(let hs, iso); let ctx = v8::Local::new(hs, self.ctx.as_ref().unwrap()); let scope = &mut v8::ContextScope::new(hs, ctx); v8::tc_scope!(let tc, scope); let c = v8::String::new(tc, code).unwrap();
        r = match v8::Script::compile(tc, c, None).and_then(|s| s.run(tc)) { Some(v) => v.to_rust_string_lossy(tc), None => format!("Fehler: {}", tc.exception().map(|e| e.to_rust_string_lossy(tc)).unwrap_or_default()) }; }
        iso.perform_microtask_checkpoint(); r
    }
    fn layers(&mut self, iso: &mut Iso) -> Vec<Layer> { let n = (self.call(iso, "__layers", &[]) as usize).min(16); let v = unsafe { std::slice::from_raw_parts(self.layers, 256) }; (0..n).map(|i| Layer::read(&v[i * 16..])).collect() }
}
enum Arg { N(f64), S(String), B(Vec<u8>) }
fn join(dir: &str, src: &str) -> String { let mut p: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect(); for s in src.split('/') { match s { ".." => { p.pop(); } "." | "" => {} s => p.push(s) } } format!("/{}", p.join("/")) }

struct Engine { iso: &'static mut Iso, world: Box<World>, pages: Vec<Box<Page>>, size: (i32, i32), dpr: f32, paused: bool, loaded: bool, stats: Stats, opened: f64 }

/// Der Zeichen-Thread: nimmt Aufträge an, lässt jede Szene rechnen, wenn sie dran ist, und schläft dazwischen.
fn work(rx: Receiver<Order>) {
    let iso: *mut Iso = Box::into_raw(Box::new(v8::Isolate::new(v8::CreateParams::default()))); let mut all: Vec<(u64, Engine)> = vec![];
    loop {
        // Schläft alles, wartet der Thread ohne Zeitgeber auf den nächsten Auftrag: keine Rechenzeit.
        let mut next = f64::MAX; for (_, e) in &mut all { if !e.paused { next = next.min(e.step()); } }
        let first = if next == f64::MAX { match rx.recv() { Ok(o) => Some(o), Err(_) => return } } else if next > 40.0 { match rx.recv_timeout(Duration::from_secs_f64((next - 16.0) / 1000.0)) { Ok(o) => Some(o), Err(RecvTimeoutError::Timeout) => None, Err(_) => return } } else { if next > 0.2 { std::thread::sleep(Duration::from_secs_f64(next / 1000.0)); } None };
        for o in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) { match o {
            Order::Start(id, o, tx, ev) => match Engine::new(unsafe { &mut *iso }, *o, tx, ev) { Ok(e) => all.push((id, e)), Err((e, ev)) => ev(Event::Failed(e)) },
            Order::To(id, m) => { let Some(i) = all.iter().position(|a| a.0 == id) else { if let Msg::Quit(t) = m { let _ = t.send(()); } continue }; if let Msg::Quit(t) = m { let (_, e) = all.remove(i); e.end(); let _ = t.send(()); } else { all[i].1.handle(m); } }
        } }
    }
}

impl Engine {
    fn new(iso: &'static mut Iso, o: Options, tx: Tx, events: Events) -> Result<Engine, (String, Events)> {
        let made = (|| -> Result<_, String> { let egl = super::egl::egl()?; let root = egl.context(None)?; let dummy = egl.offscreen(1, 1)?; let window = match o.window { Some(h) => egl.window(h as *mut c_void, o.composed)?, None => egl.offscreen(o.size.0, o.size.1)? }; Ok((egl, root, dummy, window)) })();
        let (egl, root, dummy, window) = match made { Ok(m) => m, Err(e) => return Err((e, events)) }; let store = std::fs::read_to_string(&o.store).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut world = Box::new(World { egl, root, dummy, window: Some(window), direct_ok: o.direct, canvases: HashMap::new(), gls: HashMap::new(), grads: HashMap::new(), fonts: Fonts::new(), font_list: vec![], comp: Compositor::default(), tx, events, closing: vec![], mail: vec![], opening: vec![], next: 0, t0: Instant::now(), files: o.root, store, store_file: o.store });
        world.make_current(window, root); egl.no_vsync();
        let mut e = Engine { iso, world, pages: vec![], size: o.size, dpr: o.dpr, paused: false, loaded: false, stats: Stats::default(), opened: 0.0 }; e.open(o.url); Ok(e)
    }
    fn end(mut self) { self.close(); let w = &mut self.world; w.make_current(w.dummy, w.root); let none = std::ptr::null_mut(); w.egl.make_current(Surface(none), Context(none)); CURRENT.with(|c| c.set(None)); if let Some(s) = w.window { w.egl.destroy_surface(s); } w.egl.destroy_surface(w.dummy); w.egl.destroy_context(w.root); }
    fn open(&mut self, url: String) { self.opened = self.world.now(); self.close(); self.loaded = false; let w: *mut World = &mut *self.world; let p = Page::new(self.iso, w, 0, url, self.size, self.dpr); self.pages.push(p); if self.paused { self.each("__pause", |_| vec![Arg::N(1.0)]); } }
    fn close(&mut self) {
        for mut p in std::mem::take(&mut self.pages) { p.ctx = None; }
        self.world.gls.clear(); let ids: Vec<i32> = self.world.canvases.keys().copied().collect(); for i in ids { self.world.drop_canvas(i); }
        self.world.make_current(self.world.dummy, self.world.root); let gl = &self.world.egl.gl; self.world.comp.clear(gl); unsafe { (gl.Flush)(); } self.world.grads.clear(); self.world.font_list.clear(); self.world.opening.clear(); self.world.closing.clear(); self.world.mail.clear(); self.iso.low_memory_notification();
    }
    fn each(&mut self, name: &str, arg: impl Fn(&Page) -> Vec<Arg>) { for p in &mut self.pages { let a = arg(p); p.call(self.iso, name, &a); } }
    /// Aufträge, die während eines JavaScript-Aufrufs entstanden sind
    fn chores(&mut self) {
        let w: *mut World = &mut *self.world;
        for (id, url) in std::mem::take(&mut self.world.opening) { let p = Page::new(self.iso, w, id, url, self.size, self.dpr); self.pages.push(p); }
        for id in std::mem::take(&mut self.world.closing) { if let Some(i) = self.pages.iter().position(|p| p.id == id) { let p = self.pages.remove(i); for g in &p.gls { self.world.gls.remove(g); } self.world.make_current(self.world.dummy, self.world.root); let gl = &self.world.egl.gl; self.world.comp.drop_buffer(gl, id); } }
        for (id, t) in std::mem::take(&mut self.world.mail) { if let Some(p) = self.pages.iter_mut().find(|p| p.id == id) { p.call(self.iso, "__sayText", &[Arg::S(t)]); } }
    }
    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Quit(_) => {}
            Msg::Host(t) => { if let Some(p) = self.pages.first_mut() { p.call(self.iso, "__host", &[Arg::S(t)]); } }
            Msg::Pause(p) => { if p != self.paused { self.paused = p; self.each("__pause", |_| vec![Arg::N(p as i32 as f64)]); for q in &mut self.pages { q.frames_at = 0.0; q.waiting = true; q.timer = 0.0; } if p { self.iso.low_memory_notification(); } } }
            Msg::Size(w, h, d) => if (w, h) != self.size || d != self.dpr { self.size = (w, h); self.dpr = d; for g in self.world.gls.values_mut() { g.aim(super::webgl::Target::Own); } self.each("__size", |_| vec![Arg::N(w as f64 / d as f64), Arg::N(h as f64 / d as f64), Arg::N(d as f64)]); for p in &mut self.pages { p.last.clear(); } }
            Msg::Go(u) => self.open(u),
            Msg::Net(p, id, s, b) => { if let Some(p) = self.pages.iter_mut().find(|q| q.id == p) { p.call(self.iso, "__net", &[Arg::N(id as f64), Arg::N(s as f64), Arg::B(b)]); } }
            Msg::Shot(tx) => { let _ = tx.send(self.shot()); }
            Msg::Window(tx) => { let (w, h) = self.size; let (s, r) = (self.world.window.unwrap(), self.world.root); self.world.make_current(s, r); let gl = &self.world.egl.gl; let mut b = vec![0u8; (w * h * 4) as usize]; unsafe { (gl.BindFramebuffer)(super::gl::FRAMEBUFFER, 0); (gl.ReadPixels)(0, 0, w, h, super::gl::RGBA, super::gl::UNSIGNED_BYTE, b.as_mut_ptr() as *mut c_void); } let _ = tx.send(b.chunks_exact((w * 4) as usize).rev().flatten().copied().collect()); }
            Msg::Eval(c, tx) => { if let Some(p) = self.pages.first_mut() { let r = p.eval(self.iso, &c); self.chores(); let _ = tx.send(r); } }
            Msg::Stats(tx) => { self.stats.heap_mb = self.iso.get_heap_statistics().total_physical_size() as f64 / 1048576.0; let _ = tx.send(self.stats.clone()); }
        }
        self.chores();
    }
    /// Führt aus, was fällig ist. Rückgabe: Millisekunden bis zum nächsten Mal
    fn step(&mut self) -> f64 {
            let t0 = Instant::now(); let now = self.world.now(); let mut next = now + 1000.0; let mut drew = false;
            for i in 0..self.pages.len() {
                if self.pages[i].timer <= now { let p = &mut self.pages[i]; p.timer = p.call(self.iso, "__timers", &[]); p.waiting = p.call(self.iso, "__waiting", &[]) > 0.0; }
                let p = &mut self.pages[i];
                if p.waiting && now >= p.frames_at - 0.3 {
                    let step = 1000.0 / p.rate; if p.frames_at < now - step { p.frames_at = now; } let at = p.frames_at; p.frames_at += step;
                    p.waiting = p.call(self.iso, "__frame", &[Arg::N(at)]) > 0.0; drew = true; let t = p.timer; let q = p.call(self.iso, "__timers", &[]); p.timer = q.min(t.max(q));
                }
                if p.waiting { next = next.min(p.frames_at); } next = next.min(p.timer.max(now));
            }
            self.chores();
            if drew { self.stats.js_ms += t0.elapsed().as_secs_f64() * 1000.0; self.present(); self.stats.frames += 1; self.stats.busy_ms += t0.elapsed().as_secs_f64() * 1000.0; }
            (next - self.world.now()).max(0.0)
    }
    fn present(&mut self) -> bool {
        let css = (self.size.0 as f32 / self.dpr, self.size.1 as f32 / self.dpr); let mut child = false;
        for i in (0..self.pages.len()).rev() {
            let l = self.pages[i].layers(self.iso); if l.is_empty() { continue; } let bg = self.pages[i].call(self.iso, "__bg", &[]) as i64 as u32;
            let p = &mut self.pages[i]; if !(self.world.dirty(&l) || l != p.last || (p.id == 0 && child)) { continue; }
            let id = p.id; let ok = self.world.compose(&l, bg, css, self.size, self.dpr, id, &p.gls); self.pages[i].last = if ok { l } else { vec![] };
            if id != 0 { child = true; continue; }
            if ok { let s = self.world.window.unwrap(); if !self.world.egl.swap(s) { (self.world.events)(Event::Failed("Bild konnte nicht gezeigt werden".into())); }
                if !self.loaded { self.loaded = true; self.stats.first_ms = self.world.now() - self.opened; (self.world.events)(Event::Loaded); } return true; }
        }
        false
    }
    /// Bild des Fensters auslesen (Tests, Sperrbildschirm)
    fn shot(&mut self) -> (i32, i32, Vec<u8>) {
        let (w, h) = self.size; let d = self.world.direct_ok; self.world.direct_ok = false; for g in self.world.gls.values_mut() { g.aim(super::webgl::Target::Own); }
        let now = self.world.now(); for p in &mut self.pages { let at = now + 1000.0 / p.rate + 5.0; p.call(self.iso, "__frame", &[Arg::N(at)]); } self.present();
        for p in &mut self.pages { p.last.clear(); } let l = self.pages[0].layers(self.iso); let bg = self.pages[0].call(self.iso, "__bg", &[]) as i64 as u32; let css = (w as f32 / self.dpr, h as f32 / self.dpr);
        self.world.compose(&l, bg, css, (w, h), self.dpr, -1, &self.pages[0].gls); let gl = &self.world.egl.gl; let mut b = vec![0u8; (w * h * 4) as usize];
        unsafe { (gl.PixelStorei)(0x0D05, 1); (gl.ReadPixels)(0, 0, w, h, super::gl::RGBA, super::gl::UNSIGNED_BYTE, b.as_mut_ptr() as *mut c_void); }
        self.world.direct_ok = d; let r = (w * 4) as usize; (w, h, b.chunks_exact(r).rev().flatten().copied().collect())
    }
}
