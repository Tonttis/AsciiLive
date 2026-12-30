//! Fotos als eigene Wallpaper ablegen und Wallpaper aus der Community laden.
use super::sys;
use crate::library::parse;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn is_video(n: &str) -> bool { matches!(n.rsplit('.').next().unwrap_or("").to_lowercase().as_str(), "mp4" | "webm" | "mov" | "m4v" | "mkv" | "avi" | "wmv" | "gif") }
pub fn photo(file: &str, user: &Path, builtin: &Path) -> Result<String, String> {
    let e = |e: std::io::Error| e.to_string(); let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("bild"); let mut n = String::new(); for c in stem.to_lowercase().chars() { if c.is_alphanumeric() { n.push(c); } else if !n.is_empty() && !n.ends_with('-') { n.push('-'); } } let n: String = n.trim_matches('-').chars().take(40).collect(); let base = format!("foto-{}", if n.is_empty() { "bild" } else { &n });
    use image::ImageDecoder; let mut d = image::ImageReader::open(file).map_err(e)?.with_guessed_format().map_err(e)?.into_decoder().map_err(|e| e.to_string())?; let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms); let mut i = image::DynamicImage::from_decoder(d).map_err(|e| e.to_string())?; i.apply_orientation(turn); if i.width().max(i.height()) > 1600 { i = i.resize(1600, 1600, image::imageops::FilterType::CatmullRom); }
    let mut m = parse(&std::fs::read_to_string(builtin.join("_shared/photo-template.json")).map_err(e)?).ok_or("Vorlage")?; let o = m.as_object_mut().ok_or("Vorlage")?; o.remove("_info"); let nice = stem.replace(['_', '-'], " "); o.insert("name".into(), if nice.trim().is_empty() { "Foto".into() } else { nice.trim().into() }); o.insert("author".into(), std::env::var("USERNAME").unwrap_or_default().into());
    let mut dir = user.join(&base); let mut k = 2; while dir.exists() { dir = user.join(format!("{base}-{k}")); k += 1; } std::fs::create_dir_all(&dir).map_err(e)?;
    let go = || -> Result<(), String> { let mut out = std::fs::File::create(dir.join("photo.jpg")).map_err(e)?; image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&i.to_rgb8()).map_err(|e| e.to_string())?; std::fs::write(dir.join("wallpaper.json"), serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(e)?;
        std::fs::write(dir.join("index.html"), "<!doctype html>\n<html lang=\"de\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>Foto</title>\n</head>\n<body>\n  <script src=\"../_shared/ascii.js\"></script>\n  <script src=\"../_shared/photo.js\"></script>\n  <script src=\"main.js\"></script>\n</body>\n</html>\n").map_err(e)?;
        std::fs::write(dir.join("main.js"), "// Importiertes Foto. Effekte lassen sich in der Galerie einstellen oder hier genauer festlegen,\n// z. B. effects: [{ type: \"water\", rect: [0, 0.7, 1, 1] }] – siehe _shared/photo.js.\nAsciiPhoto({ image: \"photo.jpg\", effects: [] });\n").map_err(e) };
    if let Err(e) = go() { let _ = std::fs::remove_dir_all(&dir); return Err(e); } Ok(format!("user/{}", dir.file_name().and_then(|n| n.to_str()).unwrap_or(&base)))
}

const BASE: &str = "https://samet04.github.io/AsciiLive/community/";
const TYPES: &[&str] = &["html", "js", "json", "css", "png", "jpg", "jpeg", "webp", "gif", "svg", "txt", "md", "woff2", "mp4", "webm"];
fn path_ok(p: &str) -> bool { let l: Vec<&str> = p.split('/').collect(); l.len() <= 5 && l.iter().all(|s| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))) && TYPES.contains(&p.rsplit('.').next().unwrap_or("").to_lowercase().as_str()) }
/// Lädt genau die Dateien aus dem Verzeichnis der Projektseite und prüft Größe und Prüfsumme jeder einzelnen.
pub fn community(slug: &str, dir: &Path, progress: impl Fn(i64)) -> Result<String, String> {
    if slug.is_empty() || slug.len() > 51 || slug.starts_with('-') || !slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { return Err("id".into()); } let get = |u: String, n: usize| sys::http(&u, n, false).and_then(|(c, b)| if c == 200 { Ok(b) } else { Err(format!("HTTP {c}")) }); let e = |e: std::io::Error| e.to_string();
    let index: Value = serde_json::from_slice(&get(format!("{BASE}index.json"), 4 << 20)?).map_err(|e| e.to_string())?; let item = index["wallpapers"].as_array().and_then(|l| l.iter().find(|w| w["id"] == slug)).ok_or("unbekannt")?; let files: Vec<(String, usize, String)> = item["files"].as_array().ok_or("Dateien")?.iter().filter_map(|f| Some((f["path"].as_str()?.to_string(), f["size"].as_u64()? as usize, f["sha256"].as_str()?.to_lowercase()))).collect();
    let total: usize = files.iter().map(|f| f.1).sum(); if files.is_empty() || files.len() > 60 || total > 30 << 20 || !files.iter().all(|f| path_ok(&f.0)) || !files.iter().any(|f| f.0 == "wallpaper.json") { return Err("Dateien".into()); }
    std::fs::create_dir_all(dir).map_err(e)?; let tmp = dir.join(format!("_{slug}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&tmp);
    let go = || -> Result<(), String> { let mut done = 0; for (p, size, hash) in &files { let b = get(format!("{BASE}wallpapers/{slug}/{p}"), *size)?; if b.len() != *size || Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect::<String>() != *hash { return Err(format!("Prüfsumme: {p}")); } let f = tmp.join(p); std::fs::create_dir_all(f.parent().unwrap()).map_err(e)?; std::fs::write(f, b).map_err(e)?; done += size; progress((done * 100 / total.max(1)) as i64); }
        let mf = tmp.join("wallpaper.json"); let mut m = parse(&std::fs::read_to_string(&mf).map_err(e)?).filter(|m| m.is_object()).ok_or("wallpaper.json")?; let entry = m["entry"].as_str().unwrap_or("index.html"); if !path_ok(entry) || !tmp.join(entry).is_file() { return Err("entry".into()); } let o = m.as_object_mut().unwrap(); for k in ["systemTile", "mediaTile", "pomodoroTile", "audioTile", "editor", "editorType", "hidden"] { o.remove(k); } if let Some(p) = o.get_mut("properties").and_then(|p| p.as_object_mut()) { p.remove("autoPlace"); } std::fs::write(mf, serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(e)?; let to = dir.join(slug); if to.exists() { std::fs::remove_dir_all(&to).map_err(e)?; } std::fs::rename(&tmp, to).map_err(e) };
    let r = go(); if r.is_err() { let _ = std::fs::remove_dir_all(&tmp); } r.map(|_| format!("community/{slug}"))
}
