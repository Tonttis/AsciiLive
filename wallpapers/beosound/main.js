// BeoSound 9000 – ASCII-Nachbau des sechs-CD-Wechslers von Bang & Olufsen:
// sechs CDs in einer Reihe hinter schwarzem Glas, schlanker Laufwagen auf der Führung,
// gebürstetes Aluminium. Reagiert auf die Windows-Wiedergabe (Titel, Künstler, Album,
// Cover, Fortschritt, Play/Pause) und auf die Frequenzbänder der App (Equalizer).
// Die sechs Alben bleiben dauerhaft gespeichert (App-Speicher / localStorage).
//
// Die CD-Flächen entstehen mit der vorhandenen Bild-zu-ASCII-Umwsetzung der Engine
// (AsciiCells aus _shared/cells.js, dieselbe Kette wie beim Foto-Wallpaper): Das Cover
// wird einmal je Album in Zeichen umgesetzt, das Ergebnis wird danach in jedem Bild
// animiert (Drehglanz, wandernde Rillen, Abblenden, Auswahl).
(function () {
  "use strict";
  const AW = window.AsciiLive;
  const { sin, cos, atan2, hypot, min, max, abs, floor, ceil, round, pow, PI } = Math;
  const clamp01 = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const lerp = (a, b, t) => a + (b - a) * t;
  const hash = (x, y) => { const v = sin(x * 12.9898 + y * 78.233) * 43758.5453; return v - floor(v); };

  // ---- Palette: gebürstetes Aluminium, schwarzes Glas, warme Anzeige
  const ALU_HI = [190, 196, 202], ALU_MID = [138, 144, 150], ALU_LO = [92, 97, 103], ALU_DK = [54, 58, 63];
  const INK = [234, 230, 220], DIM = [116, 118, 122];
  let ACC = [217, 164, 65], accHex = "";
  const alu = (l) => [lerp(ALU_DK[0], ALU_HI[0], l), lerp(ALU_DK[1], ALU_HI[1], l), lerp(ALU_DK[2], ALU_HI[2], l)];

  function parseAccent(v) {
    if (v === accHex) return ACC;
    accHex = v;
    const m = /^#?([0-9a-f]{6})$/i.exec(String(v || ""));
    if (m) { const n = parseInt(m[1], 16); ACC = [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
    return ACC;
  }

  // ---- Base64 → Bytes (die native Szene kennt kein atob)
  function b64(t) {
    const T = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/", out = [];
    let a = 0, n = 0;
    for (let i = 0; i < t.length; i++) {
      const v = T.indexOf(t[i]); if (v < 0) continue;
      a = (a << 6) | v; n += 6;
      if (n >= 8) { n -= 8; out.push((a >> n) & 255); }
    }
    return out;
  }

  // ---- Cover: 24x24 RGB-Rohdaten, einmal je Titel dekodiert
  const artCache = new Map();
  function decodeArt(b) {
    if (!b) return null;
    let a = artCache.get(b);
    if (a) return a;
    const d = b64(b);
    if (d.length < 1728) return null;
    a = { r: new Float32Array(576), g: new Float32Array(576), b: new Float32Array(576), m: 1 };
    let m = 0;
    for (let i = 0; i < 576; i++) {
      const r = d[i * 3], g = d[i * 3 + 1], q = d[i * 3 + 2];
      a.r[i] = r; a.g[i] = g; a.b[i] = q;
      if (r > m) m = r; if (g > m) m = g; if (q > m) m = q;
    }
    a.m = m > 60 ? min(1.7, 236 / m) : 1.5;
    artCache.set(b, a);
    if (artCache.size > 14) artCache.delete(artCache.keys().next().value);
    return a;
  }

  // ---- Sammlung: sechs Alben, bleibt über Neuladen hinweg
  const STORE = "beosound9000";
  let discs = [], lru = 1, sel = -1, cur = null;
  const FX = [], SNAP = [], SNAP_OLD = [];
  for (let i = 0; i < 6; i++) { FX[i] = { rot: 0, gp: 0, vel: 0 }; SNAP[i] = null; SNAP_OLD[i] = null; }

  function save() {
    try {
      localStorage.setItem(STORE, JSON.stringify({
        discs: discs.filter((d) => !d.demo).map((d) => ({ key: d.key, title: d.title, artist: d.artist, album: d.album, art: d.art, lru: d.lru })),
        lru,
      }));
    } catch (e) { /* ohne Speicher geht es auch */ }
  }
  function load() {
    try {
      const v = JSON.parse(localStorage.getItem(STORE) || "null");
      if (v && Array.isArray(v.discs)) {
        discs = v.discs.filter((d) => d && d.key).slice(0, 6);
        lru = max(1, +v.lru || discs.length);
      }
    } catch (e) { discs = []; }
  }
  load();

  // ---- Laufwagen und Drehzustand
  const head = { x: null, from: 0, to: 0, t: 1, dur: 1 };
  let spinTarget = 0, glowK = 0;
  function startMove(to) {
    if (head.x == null) head.x = to;
    head.from = head.x; head.to = to; head.t = 0;
    head.dur = min(2.6, max(0.9, abs(to - head.from) * 0.045));
  }

  // ---- Wiedergabe von der App: {"type":"media", title, artist, album, playing, pos, dur, art}
  function handleMedia(d, demo) {
    if (!d || d.type !== "media") return;
    if (!d.title) { cur = null; return; }
    const album = d.album || d.title, dk = (d.artist || "") + "|" + album;
    if (cur && cur.dk === dk) {  // gleicher Titel: nur Fortschritt/Pause
      cur.playing = !!d.playing; cur.pos = +d.pos || 0; cur.dur = +d.dur || 0; cur.at = performance.now();
      return;
    }
    let i = -1;
    for (let q = 0; q < discs.length; q++) if (discs[q].key === dk) { i = q; break; }
    if (i >= 0) {
      // gleiches Album, neuer Titel: Information erneuern, Kopf bleibt stehen
      const w = discs[i];
      w.title = d.title; w.artist = d.artist || "";
      if (d.art && d.art !== w.art) { w.from = w.art; w.fade = w.art ? 0 : 1; w.art = d.art; }
      w.lru = ++lru;
    } else {
      // neues Album: den am längsten nicht gespielten Platz wiederverwenden
      const slot = discs.length < 6 ? discs.length : discs.reduce((m, w, q) => (w.lru < discs[m].lru ? q : m), 0);
      const prev = discs[slot] || null;
      discs[slot] = {
        key: dk, title: d.title, artist: d.artist || "", album,
        art: d.art || (prev && prev.art) || null,
        from: prev ? prev.art : null, fade: prev && prev.art ? 0 : 1,
        lru: ++lru, demo: !!demo,
      };
      i = slot;
    }
    save();
    sel = i;
    cur = { dk, title: d.title, artist: d.artist || "", album, playing: !!d.playing, pos: +d.pos || 0, dur: +d.dur || 0, at: performance.now(), demo: !!demo };
  }
  if (window.chrome && window.chrome.webview) window.chrome.webview.addEventListener("message", (e) => handleMedia(e.data));

  // ---- Geometrie (x in Spalten, y in Reihen; Kreise über das Zeichen-Seitenverhältnis)
  let G = null, geoId = 0, CS = null;
  function makeGeo(s) {
    const A = s.cw / s.ch, Wu = s.cols * A, Hu = s.rows;
    let d = min(Wu * 0.058, (Hu * 0.72 - 9.4) / 2);
    d = max(2.1, d);
    const strip = max(1.4, d * 0.24);
    const mh = 2 * d + 2 * strip + 9.4;
    const mw = min(Wu * 0.93, d * 15.5);
    const cxm = s.cols / 2, my = Hu / 2 + mh * 0.02;
    const hw = mw / 2 / A;
    const MT = my - mh / 2, MB = my + mh / 2;
    const GT = MT + strip, GB = MB - strip;
    const GL = cxm - hw + (strip * 0.9) / A, GR = cxm + hw - (strip * 0.9) / A;
    const railY = MT + strip + 0.9;
    const discY = MT + strip + 2.0 + d;
    const textY = MB - strip - 1.6;
    const progY = textY - 1.4;
    const eqBase = progY - 1.0;
    const eqH = max(1.1, min(3, discY - d - eqBase - 0.4));
    const eqN = max(8, floor((GR - GL) * 0.52 / 2));
    const pitch = (GR - GL - 2 * (d * 0.35) / A) / 6;
    return {
      A, d, strip, mh, cxm, my, hw, mw, MT, MB, GT, GB, GL, GR, railY, discY, textY, progY, eqBase, eqH, eqN,
      eqX: (GL + GR) / 2 - eqN, pitch,
      slotX: (i) => GL + (d * 0.35) / A + pitch * (i + 0.5),
      park: GL + (d * 0.5) / A, cr: strip * 1.1,
      cols: s.cols, rows: s.rows,
    };
  }

  // ---- Zeichen setzen (Echtfarben: jede Zelle hat eigenes RGB in s.rgba)
  function put(s, x, y, cp, c, a) {
    x |= 0; y |= 0;
    if (x < 0 || y < 0 || x >= s.cols || y >= s.rows) return;
    const i = y * s.cols + x, o = i * 4;
    s.chars[i] = cp; s.alpha[i] = a > 1 ? 1 : a;
    s.rgba[o] = c[0]; s.rgba[o + 1] = c[1]; s.rgba[o + 2] = c[2]; s.rgba[o + 3] = 255;
  }
  function txt(s, x, y, str, c, a) {
    let i = 0;
    for (const ch of str) {
      if (ch !== " ") put(s, x + i, y, ch.codePointAt(0), c, a);
      i++;
    }
  }

  // ---- CD-Fläche: Pixel malen, dann die bestehende Umsetzung (AsciiCells) laufen lassen.
  // Läuft nur, wenn ein neues Album kommt oder sich die Geometrie ändert.
  function paintDisc(s, i) {
    const g = G, A = g.A, cx = g.slotX(i), cy = g.discY, r = g.d;
    const d = discs[i] || null;
    const art = decodeArt(d && d.art);
    const rr = r * 0.93, ringF = 10;
    const x0 = max(0, floor(cx - r / A - 1)), x1 = min(s.cols - 1, ceil(cx + r / A + 1));
    const y0 = max(0, floor(cy - r - 1)), y1 = min(s.rows - 1, ceil(cy + r + 1));
    const W2 = CS.W, px = CS.px;
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        for (let j = 0; j < 4; j++) {
          const o0 = ((y * 4 + j) * W2 + x * 2) * 4;
          for (let k = 0; k < 2; k++) {
            const dxu = (x + (k + 0.5) / 2 - cx) * A, dyu = y + (j + 0.5) / 4 - cy;
            const dist = hypot(dxu, dyu);
            const o = o0 + k * 4;
            if (dist > r) { px[o] = px[o + 1] = px[o + 2] = 0; continue; }
            const aa = clamp01((r - dist) / 0.5);
            let R = 0, Gc = 0, B = 0;
            if (dist < r * 0.17) {                       // Nabe mit Spindel
              if (dist >= r * 0.065) {
                const c = alu(min(1, 0.5 + 0.12 * sin(dist * 30)));
                R = c[0]; Gc = c[1]; B = c[2];
              }
            } else if (dist > rr) {                      // Silverrim
              const c = alu(min(1, 0.36 + 0.42 * max(0, -dyu / r)));
              R = c[0]; Gc = c[1]; B = c[2];
            } else if (art) {                            // Coverdruck
              const u = clamp01(0.5 + 0.5 * dxu / rr), v = clamp01(0.5 + 0.5 * dyu / rr);
              const q = ((v * 23.99) | 0) * 24 + ((u * 23.99) | 0);
              const gr = 1 - 0.05 * (0.5 + 0.5 * sin(dist * ringF));
              R = min(255, art.r[q] * art.m) * gr;
              Gc = min(255, art.g[q] * art.m) * gr;
              B = min(255, art.b[q] * art.m) * gr;
            } else {                                     // unbespielte CD
              const band = max(0, 1 - abs(dist / r - 0.55) * 1.8);
              const l = clamp01(0.42 + 0.26 * band + 0.06 * sin(dist * ringF) + 0.06 * max(0, -dyu / r));
              const c = alu(l);
              R = c[0]; Gc = c[1]; B = c[2];
            }
            px[o] = R * aa; px[o + 1] = Gc * aa; px[o + 2] = B * aa;
          }
        }
      }
    }
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) CS.drawCell(x, y);
    // Momentaufnahme des Umsetzungsergebnisses für die Animation je Bild
    const w = x1 - x0 + 1, h = y1 - y0 + 1, n = w * h;
    const rec = { geo: geoId, art: d ? d.art : null, x0, y0, w, h, ch: new Uint32Array(n), rg: new Float32Array(n * 3), al: new Float32Array(n) };
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
      const si = y * s.cols + x, di = (y - y0) * w + (x - x0), o = si * 4;
      rec.ch[di] = s.chars[si];
      rec.rg[di * 3] = s.rgba[o]; rec.rg[di * 3 + 1] = s.rgba[o + 1]; rec.rg[di * 3 + 2] = s.rgba[o + 2];
      rec.al[di] = s.alpha[si];
    }
    SNAP[i] = rec;
  }
  function ensureSnaps(s) {
    for (let i = 0; i < 6; i++) {
      const d = discs[i] || null, rec = SNAP[i];
      if (rec && rec.geo === geoId && rec.art === (d && d.art)) continue;
      SNAP_OLD[i] = rec && rec.geo === geoId && d && d.fade < 1 ? rec : null;
      paintDisc(s, i);
    }
  }

  // ---- CD je Bild: Momentaufnahme mit Drehglanz, wandernden Rillen und Auswahl beleuchten
  function drawDisc(s, i) {
    const g = G, rec = SNAP[i];
    if (!rec) return;
    const old = SNAP_OLD[i], d = discs[i], f = FX[i];
    const fa = d && old && d.fade < 1 ? d.fade : 1;
    if (fa >= 1) SNAP_OLD[i] = null;
    const selD = i === sel && !!cur;
    const A = g.A, r = g.d, cx = g.slotX(i), cy = g.discY, ringF = 88 / r, rot = f.rot;
    for (let y = 0; y < rec.h; y++) {
      const sy = rec.y0 + y;
      for (let x = 0; x < rec.w; x++) {
        const n = y * rec.w + x;
        let ch = rec.ch[n];
        if (!ch || ch === 32) continue;
        let R = rec.rg[n * 3], Gc = rec.rg[n * 3 + 1], B = rec.rg[n * 3 + 2], a = rec.al[n];
        if (old) {                                   // weicher Albumwechsel
          const oc = old.ch[n];
          if (oc && oc !== 32) {
            ch = fa < 0.5 ? oc : ch;
            R = lerp(old.rg[n * 3], R, fa); Gc = lerp(old.rg[n * 3 + 1], Gc, fa); B = lerp(old.rg[n * 3 + 2], B, fa);
            a = lerp(old.al[n], a, fa);
          }
        }
        const sx = rec.x0 + x, dxu = (sx - cx) * A, dyu = sy - cy;
        const dist = hypot(dxu, dyu), ang = atan2(dyu, dxu);
        const gr = 1 - 0.08 * (0.5 + 0.5 * sin(dist * ringF - f.gp));        // Rillen wandern
        const sheen = pow(max(0, cos(ang - rot + 2.3)), 20) * 0.6;           // Schleifglanz dreht
        const back = pow(max(0, cos(ang - rot - 0.9 + PI)), 14) * 0.32;      // Gegenlicht, dreht mit
        const spec = sheen + back + pow(max(0, cos(ang + 2.35)), 8) * 0.22 * (0.3 + 0.7 * sin(PI * min(1, dist / r)));
        R *= gr; Gc *= gr; B *= gr;
        R += (255 - R) * spec; Gc += (255 - Gc) * spec; B += (255 - B) * spec;
        a = min(1, a * gr + spec * 0.25);
        if (!selD) {                                 // nicht gewählt: ruhiger, entsättigt
          const gray = (R + Gc + B) / 3;
          R = (R + (gray - R) * 0.4) * 0.62; Gc = (Gc + (gray - Gc) * 0.4) * 0.62; B = (B + (gray - B) * 0.4) * 0.62;
          a *= 0.9;
        }
        put(s, sx, sy, ch, [R, Gc, B], a);
      }
    }
    if (selD && f.vel > 0.05) {                      // drehende Markierung auf der Spindel
      const hr = r * 0.12;
      put(s, cx + cos(rot) * hr / A, cy + sin(rot) * hr, 42, [235, 228, 214], 0.85 * f.vel);
    }
  }

  // ---- Gehäuse: gebürstete Aluminium-Fasen, schwarzes Glas, Bodenschein
  function drawMachine(s, t) {
    const g = G, A = g.A;
    const x0 = max(0, floor(g.cxm - g.hw - 2)), x1 = min(s.cols - 1, ceil(g.cxm + g.hw + 2));
    const y0 = max(0, floor(g.MT - 1)), y1 = min(s.rows - 1, ceil(g.MB + 2));
    const cr = g.cr, inX = g.mw / 2 - cr, inY = g.mh / 2 - cr;
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const dxu = max(abs(x - g.cxm) * A - inX, 0), dyu = max(abs(y - g.my) - inY, 0);
        if (dxu * dxu + dyu * dyu > cr * cr) {
          if (y > g.MB + 0.4 && y < g.MB + 2.2) {    // matter Bodenschein als "Reflexion"
            const k = 1 - (y - g.MB - 0.4) / 1.8;
            if (hash(x, y * 3) < 0.4) put(s, x, y, 46, ALU_DK, 0.10 * k * k);
          }
          continue;
        }
        const side = 1 - max(0, (abs(x - g.cxm) * A - (g.mw / 2 - 2.4)) / 2.4) * 0.22;
        if (y < g.GT) {                              // obere Fase
          const l = clamp01((0.86 - (y - g.MT) / max(0.5, g.strip) * 0.34 + (hash(x >> 3, y * 7) - 0.5) * 0.10) * side);
          put(s, x, y, l > 0.72 ? 61 : l > 0.42 ? 45 : 46, alu(l), 0.8);
        } else if (y > g.GB) {                       // untere Fase
          const l = clamp01((0.30 + (g.MB - y) / max(0.5, g.strip) * 0.30 + (hash(x >> 3, y * 7) - 0.5) * 0.08) * side);
          put(s, x, y, l > 0.5 ? 45 : 46, alu(l), 0.72);
        } else if (y < g.GT + 0.9) {                 // Glaskante
          put(s, x, y, 45, [150, 158, 168], 0.11);
        } else if (hash(x, y) < 0.05) {              // Glas: nahezu leer
          put(s, x, y, 46, [64, 72, 84], 0.10);
        }
      }
    }
    if (g.strip >= 1.6) {                            // geätzte Schrift
      const by = round(g.MT + g.strip / 2);
      if (13 < g.hw * 2 * 0.5) txt(s, round(g.cxm - 6.5), by, "BeoSound 9000", ALU_DK, 0.6);
    }
  }

  // ---- Sanfter Schein hinter der gewählten CD
  function drawGlow(s) {
    if (glowK < 0.03 || sel < 0) return;
    const g = G, A = g.A, cx = g.slotX(sel), cy = g.discY, r = g.d;
    const pulse = 0.85 + 0.15 * sin(performance.now() * 0.002);
    const x0 = max(0, floor(cx - r * 1.6 / A)), x1 = min(s.cols - 1, ceil(cx + r * 1.6 / A));
    const y0 = max(0, floor(cy - r * 1.6)), y1 = min(s.rows - 1, ceil(cy + r * 1.6));
    for (let y = y0; y <= y1; y++) {
      const dyu = y - cy;
      for (let x = x0; x <= x1; x++) {
        const dist = hypot((x - cx) * A, dyu);
        if (dist < r || dist > r * 1.55) continue;
        const k = glowK * 0.16 * pulse * max(0, 1 - (dist - r) / (0.55 * r));
        if (k < 0.015) continue;
        const i = y * s.cols + x;
        if (s.chars[i] === 32) put(s, x, y, 46, [214, 208, 196], k);
      }
    }
  }

  // ---- Führung und Laufwagen
  function drawRail(s) {
    const g = G, ry = round(g.railY), xa = round(g.GL + 1), xb = round(g.GR - 1);
    for (let x = xa; x <= xb; x++) put(s, x, ry, 45, ALU_LO, 0.42);
    put(s, xa - 1, ry, 43, ALU_MID, 0.7);
    put(s, xb + 1, ry, 43, ALU_MID, 0.7);
  }
  function drawHeadUnit(s, t) {
    const g = G, hx = round(head.x), ry = round(g.railY);
    const moving = head.t < 1;
    const pulse = 0.5 + 0.5 * sin(t * 5.1);
    const scanning = cur && cur.playing && head.t >= 1;
    put(s, hx - 1, ry, 91, ALU_HI, 1); put(s, hx, ry, 35, ALU_HI, 1); put(s, hx + 1, ry, 93, ALU_HI, 1);
    put(s, hx - 1, ry + 1, 124, ALU_MID, 0.85); put(s, hx + 1, ry + 1, 124, ALU_MID, 0.85);
    put(s, hx, ry + 1, 42, ACC, moving ? 0.55 : 0.55 + 0.45 * (scanning ? pulse : 0.25));
    if (scanning) put(s, hx, ry + 2, 46, ACC, 0.10 + 0.25 * pulse);
  }

  // ---- Equalizer: schmale Balken, dezent (Frequenzbänder der App)
  function drawEq(s) {
    const g = G, live = AW.hasAudio() && cur && cur.playing;
    const y = round(g.eqBase), hmax = g.eqH, b = live && AW.audio && AW.audio.length ? AW.audio : null;
    for (let i = 0; i < g.eqN; i++) {
      const x = round(g.eqX + i * 2);
      let v = 0;
      if (b) {
        const f = (i + 0.5) / g.eqN * (b.length - 1), q = floor(f);
        v = clamp01(pow(b[q] + (b[min(b.length - 1, q + 1)] - b[q]) * (f - q), 1.2) * 1.15);
      }
      const h = round(v * hmax), k = min(1, 0.25 + v * 0.75);
      const c = [lerp(DIM[0], ACC[0], k), lerp(DIM[1], ACC[1], k), lerp(DIM[2], ACC[2], k)];
      for (let q = 0; q < h; q++) put(s, x, y - q, q === h - 1 ? 43 : 58, c, 0.30 + 0.5 * v);
      if (!h && (i & 1) === 0) put(s, x, y, 46, DIM, 0.10);
    }
  }

  // ---- Anzeige: Titel, Künstler, Zeit, Fortschritt
  const fmt = (v) => { v = max(0, v | 0); return ((v / 60) | 0) + ":" + ("0" + (v % 60)).slice(-2); };
  function drawInfo(s) {
    const g = G, y = round(g.textY), xa = round(g.GL) + 1, xb = round(g.GR) - 1;
    if (cur) {
      const pos = cur.playing ? min(cur.dur, cur.pos + (performance.now() - cur.at) / 1000) : cur.pos;
      const right = (cur.playing ? "" : "II ") + fmt(pos) + " / " + fmt(cur.dur);
      let left = cur.title + " - " + cur.artist;
      const maxw = xb - xa - right.length - 3;
      if (left.length > maxw) left = left.slice(0, max(0, maxw - 2)).trimEnd() + "...";
      txt(s, xa, y, left, INK, cur.playing ? 0.9 : 0.5);
      txt(s, xb - right.length + 1, y, right, cur.playing ? INK : DIM, cur.playing ? 0.75 : 0.55);
      const py = round(g.progY), w = xb - xa, f = cur.dur > 0 ? clamp01(pos / cur.dur) : 0;
      for (let x = xa; x <= xb; x++) put(s, x, py, 45, (x - xa) <= f * w ? ACC : DIM, (x - xa) <= f * w ? 0.55 : 0.16);
      put(s, round(xa + f * w), py, 42, ACC, 0.95);
    } else {
      txt(s, xa, y, "BeoSound ASCII", DIM, 0.35);
      txt(s, xb - 3, y, "9000", DIM, 0.35);
    }
  }

  // ---- Spiegelnde Streifen im Glas (über allem, was dahinter liegt)
  function drawGlass(s) {
    const g = G;
    const x0 = round(g.GL), x1 = round(g.GR), y0 = round(g.GT) + 1, y1 = round(g.GB) - 1;
    const span = g.GR - g.GL, vspan = max(1, g.GB - g.GT);
    for (let y = y0; y <= y1; y++) {
      const vert = 1 - (y - g.GT) / vspan * 0.55;
      for (let x = x0; x <= x1; x++) {
        const u = (x - g.GL) + (g.GB - y) * 0.55;
        const k = (max(0, 1 - abs(u - span * 0.24) / 5) * 0.075 + max(0, 1 - abs(u - span * 0.6) / 13) * 0.035) * vert;
        if (k < 0.012) continue;
        const i = y * s.cols + x;
        if (s.chars[i] === 32) put(s, x, y, 46, [160, 168, 180], k);
        else {
          const o = i * 4;
          s.rgba[o] += (235 - s.rgba[o]) * k; s.rgba[o + 1] += (240 - s.rgba[o + 1]) * k; s.rgba[o + 2] += (248 - s.rgba[o + 2]) * k;
          s.alpha[i] = min(1, s.alpha[i] + k * 0.5);
        }
      }
    }
  }

  // ---- Physik je Bild: Laufwagen (Anfahren/Abbremsen), Drehzahl, Glühen
  function step(dt) {
    if (head.t < 1) {
      head.t = min(1, head.t + dt / max(0.2, head.dur));
      const u = head.t, e = u < 0.5 ? 4 * u * u * u : 1 - pow(-2 * u + 2, 3) / 2;
      head.x = lerp(head.from, head.to, e);
    }
    const arrived = head.t >= 1;
    const wantSpin = !!(cur && cur.playing && arrived && sel >= 0 && sel < 6);
    for (let i = 0; i < 6; i++) {
      const f = FX[i], on = i === sel && wantSpin;
      f.vel += ((on ? 1 : 0) - f.vel) * min(1, dt * (on ? 1.2 : 0.5));  // Anwerfen, langsam auslaufen
      f.rot += f.vel * 2.4 * dt;
      f.gp += (f.vel * 15 + 0.6) * dt;
    }
    const d = sel >= 0 && discs[sel];
    if (d && d.fade < 1) d.fade = min(1, d.fade + dt * 0.9);
    glowK += ((wantSpin ? 1 : 0) - glowK) * min(1, dt * 1.5);
    const want = cur && sel >= 0 ? G.slotX(sel) : G.park;
    if (head.t >= 1 && abs(head.to - want) > 0.5) startMove(want);
  }

  // ---- Demo (Eigenschaft "demo"): simuliert die Wiedergabe, wenn nichts läuft.
  // Erzeugt sechs Muster-Cover als 24x24-RGB und füttert denselben Weg wie die App.
  function enc64(d) {
    const T = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let out = "";
    for (let i = 0; i < d.length; i += 3) {
      const v = (d[i] << 16) | (d[i + 1] << 8) | d[i + 2];
      out += T[(v >> 18) & 63] + T[(v >> 12) & 63] + T[(v >> 6) & 63] + T[v & 63];
    }
    return out;
  }
  const demoArts = [], demoNames = ["Nordlicht", "Morgenrot", "Tiefsee", "Schachbrett", "Wellen", "Wüstenwind"], demoTracks = ["Erstes Licht", "Horizont", "Stille Wasser", "Weißes Rauschen", "Flut", "Passat", "Zweites Licht", "Rückkehr"];
  function demoArt(k) {
    if (demoArts[k]) return demoArts[k];
    const b = new Uint8Array(1728);
    for (let y = 0; y < 24; y++) for (let x = 0; x < 24; x++) {
      const u = x / 23, v = y / 23;
      let r, g, q;
      if (k === 0) { r = 40 + 200 * v; g = 60 + 120 * v; q = 90; }
      else if (k === 1) { const s = ((x + y) >> 2) & 1; r = s ? 230 : 40; g = s ? 150 : 60; q = s ? 60 : 160; }
      else if (k === 2) { const dd = hypot(u - 0.5, v - 0.5); r = 250 - 180 * dd; g = 140; q = 60 + 200 * dd; }
      else if (k === 3) { const s = (x >> 2) & 1, t2 = (y >> 2) & 1; r = s === t2 ? 30 : 200; g = s === t2 ? 180 : 70; q = s === t2 ? 150 : 40; }
      else if (k === 4) { r = 30; g = 90 + 150 * sin(x * 0.6); q = 120 + 100 * cos(y * 0.5); }
      else { r = 220 - 8 * x; g = 60 + 8 * y; q = 40 + 4 * x; }
      const o = (y * 24 + x) * 3;
      b[o] = r; b[o + 1] = g; b[o + 2] = q;
    }
    return (demoArts[k] = enc64(b));
  }
  let demoPhase = -1;

  AW.run({
    colorMode: "rgb",
    props: { fontSize: 12, glow: 0.15, fps: 30, background: "#04060a", accent: "#d9a441", eq: true, demo: false },
    init(s) {
      G = makeGeo(s); geoId++;
      CS = window.AsciiCells ? AsciiCells(s) : null;
      if (head.x == null) { head.x = G.park; head.from = G.park; head.to = G.park; head.t = 1; }
    },
    frame(s, t, dt) {
      if (!CS || !G || G.cols !== s.cols || G.rows !== s.rows) { G = makeGeo(s); geoId++; CS = AsciiCells(s); }
      // Demo-Wiedergabe, solange keine echte läuft: wechselt Alben und Titel
      if (s.props.demo && (!cur || cur.demo)) {
        const ph = floor(t / 12) % 8, idx = ph < 6 ? ph : ph - 6, title = demoTracks[ph], on = ph !== 7;
        if (ph !== demoPhase) {
          demoPhase = ph;
          handleMedia({ type: "media", title, artist: "Ascii Demo", album: demoNames[idx], playing: on, pos: t % 37, dur: 37, art: demoArt(idx) }, true);
        } else if (cur) { cur.playing = on; cur.pos = t % 37; cur.at = performance.now(); }
      }
      ensureSnaps(s);        // Bild-zu-ASCII nur bei neuem Cover / neuer Geometrie
      s.clear();
      parseAccent(s.props.accent);
      step(dt);
      drawMachine(s, t);
      drawGlow(s);
      for (let i = 0; i < 6; i++) drawDisc(s, i);
      drawRail(s);
      drawHeadUnit(s, t);
      if (s.props.eq !== false) drawEq(s);
      drawInfo(s);
      drawGlass(s);
    },
  });
})();
