//! WebView2: nur für die Galerie und für fremde Wallpaper, die in die Sandbox gehören. Ist beides zu, läuft auch kein Browser.
use super::{app, wide};
use crate::support::{debug, error as log};
use crate::library::{Dirs, encode, inside};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

pub const UI: &str = "ui.asciilive.example";
struct Inner { controller: RefCell<Option<ICoreWebView2Controller>>, web: RefCell<Option<ICoreWebView2>>, url: RefCell<String>, loaded: Cell<bool>, closed: Cell<bool> }
/// Eine Browser-Ansicht in einem Fenster. Beim Fallenlassen schließt sie sich.
pub struct Web(Rc<Inner>);
pub enum Kind { Gallery, Wallpaper }
type Ready = Box<dyn FnOnce(&ICoreWebView2Environment)>;
thread_local! { static ENV: RefCell<Option<ICoreWebView2Environment>> = const { RefCell::new(None) }; static WAIT: RefCell<Vec<Ready>> = const { RefCell::new(vec![]) }; static OPEN: Cell<i32> = const { Cell::new(0) }; }

/// Fremde Seiten sollen nicht ins Internet: Namen lassen sich nur für das Wetter und die Projektseite auflösen.
const LOCK: &str = "--host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE *.asciilive.example , EXCLUDE *.open-meteo.com , EXCLUDE samet04.github.io\" ";
const FLAGS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --force-webrtc-ip-handling-policy=disable_non_proxied_udp --autoplay-policy=no-user-gesture-required";
const NO_RTC: &str = "(()=>{for(const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCIceTransport','RTCDtlsTransport','WebTransport'])try{delete window[k];Object.defineProperty(window,k,{value:undefined,writable:false,configurable:false})}catch(e){}})()";

fn with_env(f: Ready) {
    if let Some(e) = ENV.with(|e| e.borrow().clone()) { f(&e); return; }
    let first = WAIT.with(|w| { let mut w = w.borrow_mut(); w.push(f); w.len() == 1 }); if !first { return; }
    let o = CoreWebView2EnvironmentOptions::default(); unsafe { o.set_additional_browser_arguments(format!("{}{FLAGS}", if app().s.b("userNetwork") || super::sys::has_proxy() { "" } else { LOCK })); }
    let o: ICoreWebView2EnvironmentOptions = o.into(); let dir = HSTRING::from(app().dirs.cache.join("WebView2").as_os_str());
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|r, e| {
        let l = WAIT.with(|w| std::mem::take(&mut *w.borrow_mut()));
        match (r, e) { (Ok(()), Some(e)) => { ENV.with(|c| *c.borrow_mut() = Some(e.clone())); for f in l { f(&e); } } (r, _) => { log(&format!("WebView2: {r:?}")); super::post(|a| a.no_webview()); } } Ok(())
    }));
    if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &o, &done) } { WAIT.with(|w| w.borrow_mut().clear()); log(&format!("WebView2: {e}")); super::post(|a| a.no_webview()); }
}
fn take(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String { let mut p = PWSTR::null(); if f(&mut p).is_err() || p.is_null() { return String::new(); } let s = unsafe { p.to_string() }.unwrap_or_default(); unsafe { CoTaskMemFree(Some(p.0 as *const _)); } s }
/// Fassung der WebView2-Laufzeit auf diesem Rechner
pub fn version() -> String { let v = take(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) }); if v.is_empty() { "fehlt".into() } else { v } }
fn host(u: &str) -> Option<&str> { u.strip_prefix("https://")?.split(['/', '?', '#']).next() }
fn page_ok(u: &str, gallery: bool, frame: bool) -> bool { if u == "about:blank" { return true; } match host(u) { Some(h) => if gallery && !frame { h == UI } else { h.ends_with(".asciilive.example") && h != "media.asciilive.example" }, None => frame && (u.starts_with("blob:") || u.starts_with("data:") || u.starts_with("about:")) } }

impl Web {
    /// `message`: JSON von der Seite und Pfade hineingezogener Dateien; `ready`: Seite geladen
    pub fn open(parent: HWND, kind: Kind, url: &str, message: impl Fn(String, Vec<String>) + 'static, ready: impl Fn() + 'static) -> Web {
        let i = Rc::new(Inner { controller: RefCell::new(None), web: RefCell::new(None), url: RefCell::new(url.into()), loaded: Cell::new(false), closed: Cell::new(false) }); let me = i.clone(); OPEN.with(|o| o.set(o.get() + 1));
        with_env(Box::new(move |env| {
            let e2 = env.clone(); let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
                let Some(c) = c else { log(&format!("WebView2-Fenster: {r:?}")); return Ok(()) }; if me.closed.get() { return unsafe { c.Close() }; }
                let web = unsafe { c.CoreWebView2()? }; *me.controller.borrow_mut() = Some(c.clone()); *me.web.borrow_mut() = Some(web.clone());
                let mut r = RECT::default(); unsafe { GetClientRect(parent, &mut r)?; c.SetBounds(r)?; if let Ok(c2) = c.cast::<ICoreWebView2Controller2>() { c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 15, G: 15, B: 16 })?; } }
                configure(&web, &e2, matches!(kind, Kind::Gallery), message, me.clone(), ready)?; let u = HSTRING::from(me.url.borrow().as_str()); unsafe { web.Navigate(&u) }
            }));
            if let Err(e) = unsafe { env.CreateCoreWebView2Controller(parent, &done) } { log(&format!("WebView2-Fenster: {e}")); }
        }));
        Web(i)
    }
    pub fn navigate(&self, u: &str) { *self.0.url.borrow_mut() = u.into(); self.0.loaded.set(false); if let Some(w) = &*self.0.web.borrow() { let _ = unsafe { w.Navigate(&HSTRING::from(u)) }; } }
    pub fn reload(&self) { if let Some(w) = &*self.0.web.borrow() { let _ = unsafe { w.Reload() }; } }
    pub fn post(&self, json: &str) { if let Some(w) = &*self.0.web.borrow() { let _ = unsafe { w.PostWebMessageAsJson(&HSTRING::from(json)) }; } }
    pub fn run(&self, js: &str) { if let Some(w) = &*self.0.web.borrow() { let h = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))); let _ = unsafe { w.ExecuteScript(&HSTRING::from(js), &h) }; } }
    pub fn eval(&self, js: &str, f: impl FnOnce(String) + 'static) { if let Some(w) = &*self.0.web.borrow() { let h = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| { f(r); Ok(()) })); let _ = unsafe { w.ExecuteScript(&HSTRING::from(js), &h) }; } }
    pub fn resize(&self, w: i32, h: i32) { if let Some(c) = &*self.0.controller.borrow() { let _ = unsafe { c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h }) }; } }
    pub fn show(&self, on: bool) { if let Some(c) = &*self.0.controller.borrow() { let _ = unsafe { c.SetIsVisible(on) }; } }
}
impl Drop for Web { fn drop(&mut self) {
    self.0.closed.set(true); if let Some(c) = self.0.controller.borrow_mut().take() { let _ = unsafe { c.Close() }; } *self.0.web.borrow_mut() = None;
    if OPEN.with(|o| { o.set(o.get() - 1); o.get() }) == 0 { ENV.with(|e| *e.borrow_mut() = None); } // letzter Nutzer weg: Browser beenden
} }

fn configure(web: &ICoreWebView2, env: &ICoreWebView2Environment, gallery: bool, message: impl Fn(String, Vec<String>) + 'static, me: Rc<Inner>, ready: impl Fn() + 'static) -> windows::core::Result<()> { unsafe {
    let d = &app().dirs; let w3: ICoreWebView2_3 = web.cast()?; let mut t = 0i64;
    for (h, p) in [("builtin.asciilive.example", &d.builtin), ("media.asciilive.example", &d.user), (UI, &d.ui)] { w3.SetVirtualHostNameToFolderMapping(&HSTRING::from(h), &HSTRING::from(p.as_os_str()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW)?; }
    let s = web.Settings()?; let dev = std::env::args().any(|a| a == "--dev"); s.SetAreDefaultContextMenusEnabled(false)?; s.SetIsZoomControlEnabled(false)?; s.SetIsStatusBarEnabled(false)?; s.SetAreHostObjectsAllowed(false)?; s.SetAreDefaultScriptDialogsEnabled(false)?; s.SetAreDevToolsEnabled(dev)?;
    if let Ok(s) = s.cast::<ICoreWebView2Settings3>() { s.SetAreBrowserAcceleratorKeysEnabled(gallery && dev)?; } if let Ok(s) = s.cast::<ICoreWebView2Settings4>() { s.SetIsGeneralAutofillEnabled(false)?; s.SetIsPasswordAutosaveEnabled(false)?; } if let Ok(s) = s.cast::<ICoreWebView2Settings5>() { s.SetIsPinchZoomEnabled(false)?; } if let Ok(s) = s.cast::<ICoreWebView2Settings6>() { s.SetIsSwipeNavigationEnabled(false)?; }
    web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| { if let Some(a) = a { a.SetHandled(true)?; } Ok(()) })), &mut t)?;
    web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| { if let Some(a) = a { if !page_ok(&take(|p| a.Uri(p)), gallery, false) { a.SetCancel(true)?; } } Ok(()) })), &mut t)?;
    web.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| { if let Some(a) = a { if !page_ok(&take(|p| a.Uri(p)), gallery, true) { a.SetCancel(true)?; } } Ok(()) })), &mut t)?;
    web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, a| { if let Some(a) = a { let mut k = COREWEBVIEW2_PERMISSION_KIND::default(); a.PermissionKind(&mut k)?; a.SetState(if k == COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })?; } Ok(()) })), &mut t)?;
    if let Ok(w4) = web.cast::<ICoreWebView2_4>() {
        w4.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, a| { if let Some(a) = a { a.SetCancel(true)?; a.SetHandled(true)?; } Ok(()) })), &mut t)?;
        w4.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(|_, a| { if let Some(f) = a.and_then(|a| a.Frame().ok()).and_then(|f| f.cast::<ICoreWebView2Frame3>().ok()) { let mut t = 0i64; f.add_PermissionRequested(&FramePermissionRequestedEventHandler::create(Box::new(|_, a| { if let Some(a) = a { a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; a.SetHandled(true)?; } Ok(()) })), &mut t)?; } Ok(()) })), &mut t)?;
    }
    if let Ok(w18) = web.cast::<ICoreWebView2_18>() { w18.add_LaunchingExternalUriScheme(&LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, a| { if let Some(a) = a { a.SetCancel(true)?; } Ok(()) })), &mut t)?; }
    web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(NO_RTC), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
    // fremde Dateien laufen durch uns: nur der eigene Ordner, strenge Inhaltsregeln
    for h in ["user", "community"] { let f = HSTRING::from(format!("https://{h}.asciilive.example/*")); match web.cast::<ICoreWebView2_22>() { Ok(w) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(&f, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?, Err(_) => web.AddWebResourceRequestedFilter(&f, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)? } }
    let env = env.clone(); web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
        let a = a.ok_or(E_POINTER)?; let q = a.Request()?; let u = take(|p| q.Uri(p)); let range = q.Headers().ok().map(|h| take(|p| h.GetHeader(windows::core::w!("Range"), p))).unwrap_or_default();
        let r = serve(&app().dirs, &u, &range, app().s.b("userNetwork")); let body = r.0.as_deref().and_then(|b| SHCreateMemStream(Some(b))); let resp = env.CreateWebResourceResponse(body.as_ref(), r.1, PCWSTR(wide(r.2).as_ptr()), PCWSTR(wide(&r.3).as_ptr()))?; a.SetResponse(&resp)
    })), &mut t)?;
    web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
        let a = a.ok_or(E_POINTER)?; if gallery && host(&take(|p| a.Source(p))) != Some(UI) { return Ok(()); } // Befehle nimmt die App nur von der Galerie an
        let mut files = vec![]; if let Ok(l) = a.cast::<ICoreWebView2WebMessageReceivedEventArgs2>().and_then(|a| a.AdditionalObjects()) { let mut n = 0; l.Count(&mut n)?; for i in 0..n { if let Ok(f) = l.GetValueAtIndex(i).and_then(|v| v.cast::<ICoreWebView2File>()) { files.push(take(|p| f.Path(p))); } } }
        message(take(|p| a.WebMessageAsJson(p)), files); Ok(())
    })), &mut t)?;
    let m2 = me.clone(); web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, a| { let mut e = COREWEBVIEW2_WEB_ERROR_STATUS::default(); if let Some(a) = a { let _ = a.WebErrorStatus(&mut e); } if e.0 != 0 { log(&format!("WebView2: Seite nicht geladen ({e:?})")); } else { debug(|| "WebView2: Seite geladen".into()); } m2.loaded.set(true); ready(); Ok(()) })), &mut t)?;
    web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| { let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default(); if let Some(a) = a { a.ProcessFailedKind(&mut k)?; } log(&format!("WebView2-Prozess: {k:?}")); if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED { ENV.with(|e| *e.borrow_mut() = None); super::post(|a| a.browser_gone()); } else if k != COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED { if let Some(w) = &*me.web.borrow() { let _ = w.Reload(); } } Ok(()) })), &mut t)?;
    Ok(())
} }

type Reply = (Option<Vec<u8>>, i32, &'static str, String);
fn unescape(s: &str) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { if b[i] == b'%' { if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue; } } o.push(b[i]); i += 1; } String::from_utf8_lossy(&o).into_owned() }
/// Datei eines eigenen oder geladenen Wallpapers ausliefern
pub fn serve(d: &Dirs, url: &str, range: &str, network: bool) -> Reply {
    let none = (None, 404, "Not Found", String::new()); let Some(h) = host(url) else { return none }; let user = h.starts_with("user."); let path = unescape(url[8 + h.len()..].split(['?', '#']).next().unwrap_or("")); let path = path.trim_start_matches('/').replace('\\', "/");
    let name = path.split('/').next().unwrap_or(""); let root = if name == "_shared" { &d.builtin } else if user { &d.user } else { &d.community };
    let Some(file) = inside(root, &path).filter(|f| f.is_file()) else { return none }; if name.is_empty() || !inside(root, name).is_some_and(|x| file.starts_with(x)) { return none; }
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() { "html" | "htm" => "text/html; charset=utf-8", "js" | "mjs" => "text/javascript; charset=utf-8", "json" => "application/json; charset=utf-8", "css" => "text/css; charset=utf-8", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", "avif" => "image/avif", "bmp" => "image/bmp", "gif" => "image/gif", "svg" => "image/svg+xml", "mp4" | "m4v" => "video/mp4", "webm" => "video/webm", "mov" => "video/quicktime", "mp3" => "audio/mpeg", "m4a" => "audio/mp4", "ogg" => "audio/ogg", "wav" => "audio/wav", "woff2" => "font/woff2", "woff" => "font/woff", "ttf" => "font/ttf", "wasm" => "application/wasm", "txt" | "md" | "csv" | "glsl" => "text/plain; charset=utf-8", _ => "application/octet-stream" };
    let folder = encode(name); let own = format!("https://{h}/{folder}/ https://{h}/_shared/"); let net = if user && network { " https:" } else { "" }; let media = if user { format!(" https://media.asciilive.example/{folder}/") } else { String::new() };
    let csp = format!("default-src {own} blob: data:{net}; script-src {own} blob: 'unsafe-inline' 'unsafe-eval'{net}; style-src {own} 'unsafe-inline'{net}; media-src {own}{media} blob: data:{net}; connect-src {own}{media} blob: data:{net}{}; worker-src {own} blob:; frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; sandbox allow-scripts allow-same-origin", if net.is_empty() { "" } else { " wss:" });
    let head = format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-DNS-Prefetch-Control: off\r\nAccept-Ranges: bytes\r\nContent-Security-Policy: {csp}");
    let size = std::fs::metadata(&file).map_or(0, |m| m.len());
    if let Some((a, b)) = range.trim().strip_prefix("bytes=").and_then(|r| r.split_once('-')).filter(|(a, b)| !(a.is_empty() && b.is_empty()) && a.chars().chain(b.chars()).all(|c| c.is_ascii_digit())) {
        let (from, mut to) = if a.is_empty() { (size.saturating_sub(b.parse().unwrap_or(u64::MAX)), size.saturating_sub(1)) } else { (a.parse().unwrap_or(u64::MAX), if b.is_empty() { size.saturating_sub(1) } else { b.parse::<u64>().unwrap_or(u64::MAX).min(size.saturating_sub(1)) }) };
        if from > to || size == 0 { return (None, 416, "Range Not Satisfiable", format!("Content-Range: bytes */{size}")); } to = to.min(from + (4 << 20) - 1);
        use std::io::{Read, Seek, SeekFrom}; let mut v = vec![0; (to - from + 1) as usize]; if std::fs::File::open(&file).and_then(|mut f| { f.seek(SeekFrom::Start(from))?; f.read_exact(&mut v) }).is_err() { return none; }
        return (Some(v), 206, "Partial Content", format!("{head}\r\nContent-Range: bytes {from}-{to}/{size}\r\nContent-Length: {}", to - from + 1));
    }
    match std::fs::read(&file) { Ok(v) => { let h = format!("{head}\r\nContent-Length: {}", v.len()); (Some(v), 200, "OK", h) } Err(_) => none }
}
