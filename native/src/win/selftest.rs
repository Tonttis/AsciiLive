//! `--selftest <Ordner>`: startet die App mit eigenen Daten, spielt sie einmal durch und legt Bilder und Messwerte ab.
use super::{app, desktop, log, post};
use crate::engine::{Msg, Stats};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

fn ask<R: Send + 'static>(f: impl FnOnce(&mut super::App) -> R + Send + 'static) -> Option<R> { let (a, b) = channel(); post(move |x| { let _ = a.send(f(x)); }); b.recv_timeout(Duration::from_secs(20)).ok() }
fn wait(s: f64) { std::thread::sleep(Duration::from_secs_f64(s)); }
fn shot(dir: &PathBuf, n: &str) { if let Some(m) = desktop::monitors().first() { let d = desktop::screenshot(&m.area); let _ = image::save_buffer(dir.join(format!("{n}.png")), &d, m.area.w as u32, m.area.h as u32, image::ColorType::Rgba8); } }
fn scene() -> Option<Stats> { let (a, b) = channel(); ask(move |x| { if let Some((_, s)) = x.scenes().next() { s.send(Msg::Stats(a)); } }); b.recv_timeout(Duration::from_secs(10)).ok() }
fn measure(what: &str, secs: f64) {
    let a = scene(); ask(|x| x.test_perf()); wait(secs); let p = ask(|x| x.test_perf()).unwrap_or_default(); let b = scene(); let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let s = match (a, b) { (Some(a), Some(b)) => { let n = (b.frames - a.frames).max(1) as f64; format!("{:.1} Bilder/s, Skript {:.2} ms, Bild {:.2} ms, JS {:.0} MB, erstes Bild {:.0} ms", n / secs, (b.js_ms - a.js_ms) / n, (b.busy_ms - a.busy_ms) / n, b.heap_mb, b.first_ms) } _ => "keine eigene Szene".into() };
    log(&format!("MESSUNG {what}: {:.1} % eines Kerns (wir {:.1}), {:.0} MB privat (wir {:.0}), {} Prozesse | {s}", p.0 * cores, p.1 * cores, p.2, p.3, p.4));
}
fn run(m: &str) { let m = m.to_string(); ask(move |x| x.test_command(&m)); }

pub fn start(dir: PathBuf) { let _ = std::fs::create_dir_all(&dir); std::thread::spawn(move || {
    // andere Fenster aus dem Weg räumen, sonst sieht man vom Desktop nichts
    let clear = || { let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", "(New-Object -ComObject Shell.Application).MinimizeAll()"]).output(); };
    if std::env::args().any(|a| a == "--kurz") { clear(); wait(8.0); for (i, id) in ["neonwolf", "matrix", "leuchtbaum", "lavalampe", "kacheln", "matrix"].iter().cycle().take(if desktop::monitors().len() > 1 { 18 } else { 0 }).enumerate() { let m = desktop::monitors(); let k = m[i % m.len()].key.clone(); run(&format!("{{\"cmd\":\"apply\",\"id\":\"builtin/{id}\",\"monitor\":\"{k}\"}}")); wait(0.7); } wait(3.0); log(&format!("KURZ {}", ask(|x| x.report()).unwrap_or_default())); shot(&dir, "desktop"); measure("kurz", 5.0); post(|x| x.exit()); wait(6.0); std::process::exit(3); }
    clear(); wait(2.0); ask(|x| { if let Some((h, _)) = &x.gallery { let h = *h; unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(h, windows::Win32::UI::WindowsAndMessaging::SW_RESTORE); } } });
    wait(7.0); log(&format!("TEST {}", ask(|x| x.report()).unwrap_or_default())); shot(&dir, "01-galerie");
    let (a, b) = channel(); ask(move |x| x.test_eval("JSON.stringify({text:document.body.innerText.slice(0,160),bilder:document.images.length,groesse:innerWidth+'x'+innerHeight,hilfe:(document.getElementById('supportSection')||{}).textContent})", move |r| { let _ = a.send(r); })); log(&format!("GALERIE {}", b.recv_timeout(Duration::from_secs(10)).unwrap_or("keine Antwort".into()))); measure("Galerie offen", 5.0);
    ask(|x| { if let Some((h, _)) = &x.gallery { let h = *h; unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(h); } } }); wait(4.0); shot(&dir, "02-kirschbluete"); measure("kirschbluete", 10.0);
    for (i, id) in ["matrix", "neonwolf", "lavalampe", "schwarzes-loch", "kacheln", "spiel-labyrinth"].iter().enumerate() { run(&format!("{{\"cmd\":\"apply\",\"id\":\"builtin/{id}\",\"monitor\":\"all\"}}")); wait(5.0); shot(&dir, &format!("{:02}-{id}", i + 3)); measure(id, 8.0); }
    run("{\"cmd\":\"apply\",\"id\":\"builtin/neonwolf\",\"monitor\":\"all\",\"values\":{\"layer\":\"snow\",\"mix\":\"neonqualle\"}}"); wait(6.0); shot(&dir, "10-gemischt"); measure("neonwolf + Schnee + Quallen", 8.0);
    run("{\"cmd\":\"pause\",\"value\":true}"); wait(2.0); measure("angehalten", 8.0); shot(&dir, "11-angehalten"); run("{\"cmd\":\"pause\",\"value\":false}"); wait(3.0); measure("wieder an", 4.0);
    let _ = std::process::Command::new("cmd").args(["/c", "start", "/max", "notepad"]).spawn(); wait(4.0); log(&format!("VERDECKT {}", ask(|x| x.report()).unwrap_or_default())); let _ = std::process::Command::new("taskkill").args(["/f", "/im", "notepad.exe"]).output(); wait(3.0); log(&format!("WIEDER FREI {}", ask(|x| x.report()).unwrap_or_default()));
    // eigenes Wallpaper: muss in der Sandbox von WebView2 laufen
    ask(|x| { let (f, t) = (x.dirs.builtin.join("matrix"), x.dirs.user.join("probe")); let _ = std::fs::create_dir_all(&t); for e in std::fs::read_dir(f).into_iter().flatten().flatten() { let _ = std::fs::copy(e.path(), t.join(e.file_name())); } x.test_command("{\"cmd\":\"rescan\"}"); x.test_command("{\"cmd\":\"apply\",\"id\":\"user/probe\",\"monitor\":\"all\"}"); }); wait(8.0); log(&format!("EIGENES {}", ask(|x| x.report()).unwrap_or_default())); shot(&dir, "12-eigenes-webview"); measure("eigenes (WebView2)", 8.0);
    run("{\"cmd\":\"stop\",\"monitor\":\"all\"}"); wait(3.0); shot(&dir, "13-aus"); measure("kein Wallpaper", 4.0); run("{\"cmd\":\"apply\",\"id\":\"builtin/leuchtbaum\",\"monitor\":\"all\"}"); wait(5.0); shot(&dir, "14-leuchtbaum"); log("TEST fertig"); if let Some(t) = ask(|x| x.support_text()) { let _ = crate::support::write_file(&dir.join("support.txt"), &t); } post(|x| x.exit()); wait(6.0); log("FEHLER nicht beendet"); std::process::exit(3);
}); let _ = app; }
