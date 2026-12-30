/* Das kleine Stück Browser, das die Szenen brauchen: Fenster, Zeichenflächen, Zeitgeber, fetch.
 * N sind die Funktionen aus Rust, A und P gemeinsame Zahlenfelder (Angaben zum Zeichnen, Punkte eines Pfads), L die Ebenen für den Compositor. */
(function (N, A, P, L, cfg) {
  "use strict";
  const G = globalThis, noop = () => {}, log = (k) => (...a) => N.log(k, a.map((x) => (x && x.stack) || (typeof x === "object" ? JSON.stringify(x) : String(x))).join(" "));
  G.window = G.self = G; G.console = { log: log(0), info: log(0), debug: noop, warn: log(1), error: log(2) };

  // ---------------------------------------------------------------- Ereignisse
  class Event { constructor(type, o) { this.type = type; Object.assign(this, o); this._stop = false; } preventDefault() {} stopPropagation() {} stopImmediatePropagation() { this._stop = true; } }
  class EventTarget {
    addEventListener(t, f, o) { if (!f) return; const m = this._ev || (this._ev = new Map()); if (!m.has(t)) m.set(t, []); m.get(t).push({ f, once: !!(o && o.once) }); }
    removeEventListener(t, f) { const l = this._ev && this._ev.get(t); if (l) this._ev.set(t, l.filter((e) => e.f !== f)); }
    dispatchEvent(e) { e.target = e.target || this; const h = this["on" + e.type]; if (typeof h === "function") h.call(this, e); for (const l of [...((this._ev && this._ev.get(e.type)) || [])]) { if (e._stop) break; if (l.once) this.removeEventListener(e.type, l.f); typeof l.f === "function" ? l.f.call(this, e) : l.f.handleEvent(e); } return true; }
  }
  const winEv = new EventTarget(); for (const k of ["addEventListener", "removeEventListener", "dispatchEvent"]) G[k] = (...a) => winEv[k](...a);
  G.Event = Event; G.EventTarget = EventTarget; G.CustomEvent = Event;

  // ---------------------------------------------------------------- Adressen
  const enc = (s) => encodeURIComponent(s).replace(/%20/g, "+"), dec = (s) => { try { return decodeURIComponent(s.replace(/\+/g, " ")); } catch (e) { return s; } };
  class URLSearchParams {
    constructor(i) { this.l = []; if (typeof i === "string") for (const q of i.replace(/^\?/, "").split("&")) { if (!q) continue; const k = q.indexOf("="); this.l.push(k < 0 ? [dec(q), ""] : [dec(q.slice(0, k)), dec(q.slice(k + 1))]); } else if (i) for (const [k, v] of i[Symbol.iterator] ? i : Object.entries(i)) this.l.push([String(k), String(v)]); }
    get(k) { const e = this.l.find((x) => x[0] === k); return e ? e[1] : null; } getAll(k) { return this.l.filter((x) => x[0] === k).map((x) => x[1]); } has(k) { return this.l.some((x) => x[0] === k); }
    set(k, v) { const e = this.l.find((x) => x[0] === k); if (e) e[1] = String(v); else this.l.push([k, String(v)]); } append(k, v) { this.l.push([k, String(v)]); } delete(k) { this.l = this.l.filter((x) => x[0] !== k); }
    toString() { return this.l.map((x) => enc(x[0]) + "=" + enc(x[1])).join("&"); } [Symbol.iterator]() { return this.l[Symbol.iterator](); } entries() { return this.l[Symbol.iterator](); } forEach(f) { this.l.forEach((x) => f(x[1], x[0])); }
  }
  class URL {
    constructor(u, base) {
      u = String(u); let m = /^([a-z][a-z0-9+.-]*:)(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(u);
      if (!m) { if (!base) throw new TypeError("Invalid URL: " + u); const b = new URL(base), q = /^([^?#]*)(\?[^#]*)?(#.*)?$/.exec(u); let p = q[1]; if (!p) p = b.pathname; else if (p[0] !== "/") p = b.pathname.replace(/[^/]*$/, "") + p; m = [0, b.protocol, b.host, p, q[2] || (q[1] ? "" : b.search), q[3]]; }
      this.protocol = m[1].toLowerCase(); this.host = m[2] || ""; this.hostname = this.host.replace(/:\d+$/, ""); this.hash = m[5] || "";
      const out = []; for (const s of (m[3] || (m[2] != null ? "/" : "")).split("/")) { if (s === "..") { if (out.length > 1) out.pop(); } else if (s !== ".") out.push(s); } this.pathname = out.join("/"); this.searchParams = new URLSearchParams(m[4] || "");
    }
    get search() { const s = this.searchParams.toString(); return s ? "?" + s : ""; } get origin() { return this.protocol + "//" + this.host; } get href() { return this.protocol + (this.host || this.protocol !== "data:" ? "//" : "") + this.host + this.pathname + this.search + this.hash; } toString() { return this.href; }
  }
  URL.createObjectURL = () => ""; URL.revokeObjectURL = noop; G.URL = URL; G.URLSearchParams = URLSearchParams;
  const here = new URL(cfg.url), HOST = here.host;
  G.location = { get href() { return here.href; }, search: here.search, hostname: here.hostname, host: here.host, protocol: here.protocol, origin: here.origin, pathname: here.pathname, reload() { N.go(""); }, replace(u) { N.go(new URL(u, here.href).href); }, toString() { return here.href; } };
  G.navigator = { language: cfg.lang || "en", languages: [cfg.lang || "en"], userAgent: "AsciiLive", hardwareConcurrency: 1 };
  G.innerWidth = cfg.w; G.innerHeight = cfg.h; G.devicePixelRatio = cfg.dpr; G.screen = { width: cfg.w, height: cfg.h };
  G.performance = { now: () => N.now() };

  // ---------------------------------------------------------------- Zeit
  let nextId = 1; const timers = new Map(); let frames = [];
  const timer = (rep) => (f, ms, ...a) => { const id = nextId++; ms = Math.max(rep ? 4 : 0, +ms || 0); timers.set(id, { f, at: N.now() + ms, every: rep ? ms : -1, a }); return id; };
  G.setTimeout = timer(false); G.setInterval = timer(true); G.clearTimeout = G.clearInterval = (id) => { timers.delete(id); };
  G.requestAnimationFrame = (f) => { const id = nextId++; frames.push([id, f]); return id; }; G.cancelAnimationFrame = (id) => { frames = frames.filter((x) => x[0] !== id); };
  G.queueMicrotask = (f) => { Promise.resolve().then(f); }; const later = (f) => G.setTimeout(f, 0);
  const guard = (f, ...a) => { try { return f(...a); } catch (e) { console.error(e); } };

  // ---------------------------------------------------------------- Speicher (Bestwerte der Spiele, letztes Wetter)
  const kv = JSON.parse(cfg.store || "{}");
  const storage = (o, save) => ({ getItem: (k) => (k in o ? o[k] : null), setItem(k, v) { v = String(v); if (o[k] === v) return; o[k] = v; if (save) N.store(k, v); }, removeItem(k) { delete o[k]; }, clear() { for (const k in o) delete o[k]; } });
  G.localStorage = storage(kv, true); G.sessionStorage = storage({}, false);

  // ---------------------------------------------------------------- Dateien und Netz
  const bodies = new Map();
  class Blob { constructor(p, o) { this.parts = p || []; this.type = (o && o.type) || ""; } async arrayBuffer() { const b = this.parts[0]; return b instanceof ArrayBuffer ? b : b.buffer; } async text() { return N.utf8(await this.arrayBuffer()); } }
  G.Blob = Blob;
  const reply = (status, buf) => ({ ok: status >= 200 && status < 300, status, headers: { get: () => null }, async text() { return N.utf8(buf); }, async json() { return JSON.parse(N.utf8(buf)); }, async arrayBuffer() { return buf; }, async blob() { return new Blob([buf]); } });
  const local = (u) => { const a = new URL(u, here.href); return a.host === HOST ? dec(a.pathname) : null; };
  G.fetch = async (u) => { const p = local(u); if (p != null) { const b = N.read(p); return b ? reply(200, b) : reply(404, new ArrayBuffer(0)); } const id = nextId++; return new Promise((ok, no) => { bodies.set(id, [ok, no]); N.net(id, new URL(u, here.href).href); }); };
  G.__net = (id, status, buf) => { const e = bodies.get(id); if (!e) return; bodies.delete(id); if (status > 0) e[0](reply(status, buf)); else e[1](new TypeError("Failed to fetch")); };

  // ---------------------------------------------------------------- 2D zeichnen
  const BLEND = ["source-over", "multiply", "screen", "lighter", "destination-out", "destination-over", "source-atop", "source-in", "source-out", "destination-in", "xor", "copy", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"];
  const cols = new Map(), fonts = new Map(), { sin, cos, tan, PI, abs, min, max, hypot, ceil } = Math;
  const NAMES = { black: 0xff, white: 0xffffffff, transparent: 0, red: 0xff0000ff };
  function rgba(s) {
    let v = cols.get(s); if (v !== undefined) return v; v = 0xff; const t = String(s).trim().toLowerCase(); let m;
    if (t[0] === "#") { let h = t.slice(1); if (h.length < 6) h = [...h].map((c) => c + c).join(""); if (h.length === 6) h += "ff"; v = parseInt(h, 16) >>> 0; }
    else if ((m = /^rgba?\(([^)]*)\)/.exec(t))) { const q = m[1].split(/[\s,/]+/).filter(Boolean).map(parseFloat), c = (x) => max(0, min(255, Math.round(x))); v = ((c(q[0]) << 24) | (c(q[1]) << 16) | (c(q[2]) << 8) | c((q[3] == null || q[3] !== q[3] ? 1 : q[3]) * 255)) >>> 0; }
    else if ((m = /^hsla?\(([^)]*)\)/.exec(t))) { const q = m[1].split(/[\s,/]+/).filter(Boolean).map(parseFloat), sa = q[1] / 100, l = q[2] / 100, a = sa * min(l, 1 - l), f = (n) => { const k = (n + q[0] / 30) % 12; return Math.round(255 * (l - a * max(-1, min(k - 3, 9 - k, 1)))); }; v = ((f(0) << 24) | (f(8) << 16) | (f(4) << 8) | Math.round((q[3] == null ? 1 : q[3]) * 255)) >>> 0; }
    else if (t in NAMES) v = NAMES[t]; if (cols.size > 4000) cols.clear(); cols.set(s, v); return v;
  }
  class Gradient { constructor(k, p) { this.k = k; this.p = p; this.s = []; this.id = 0; } addColorStop(o, c) { this.s.push([o, rgba(c)]); this.id = 0; } get g() { return this.id || (this.id = N.grad(this.k, this.p, this.s.flat())); } }
  const style = (s) => (s instanceof Gradient ? -s.g : rgba(s)), reg = new FinalizationRegistry((id) => N.free(id));
  const START = { fillStyle: "#000000", strokeStyle: "#000000", globalAlpha: 1, globalCompositeOperation: "source-over", font: "10px sans-serif", textAlign: "start", textBaseline: "alphabetic", lineWidth: 1, lineCap: "butt", lineJoin: "miter", miterLimit: 10, shadowBlur: 0, shadowColor: "rgba(0,0,0,0)", shadowOffsetX: 0, shadowOffsetY: 0, imageSmoothingEnabled: true, imageSmoothingQuality: "low", filter: "none", a: 1, b: 0, c: 0, d: 1, e: 0, f: 0, clipId: 0 }, KEYS = Object.keys(START);
  const ALIGN = { left: 0, start: 0, center: 1, right: 2, end: 2 }, BASE = { alphabetic: 0, middle: 1, top: 2, hanging: 2, bottom: 3, ideographic: 3 };
  class CanvasRenderingContext2D {
    constructor(c) { this.canvas = c; this._reset(); }
    _reset() { Object.assign(this, START); this.stack = []; this.n = 0; this.x = this.y = 0; }
    _paint(st) { A[0] = st; A[1] = this.globalAlpha; const o = this.globalCompositeOperation; A[2] = o === "source-over" ? 0 : max(0, BLEND.indexOf(o)); A[3] = this.clipId; A[4] = this.a; A[5] = this.b; A[6] = this.c; A[7] = this.d; A[8] = this.e; A[9] = this.f; if ((A[10] = this.shadowBlur) > 0) A[11] = rgba(this.shadowColor); A[12] = this.imageSmoothingEnabled ? 1 : 0; }
    save() { const s = {}; for (const k of KEYS) s[k] = this[k]; this.stack.push(s); } restore() { const s = this.stack.pop(); if (s) { Object.assign(this, s); if (!s.clipId) N.unclip(this.canvas._id); } }
    setTransform(a, b, c, d, e, f) { if (typeof a === "object") ({ a, b, c, d, e, f } = a); this.a = a; this.b = b; this.c = c; this.d = d; this.e = e; this.f = f; } resetTransform() { this.setTransform(1, 0, 0, 1, 0, 0); }
    transform(a, b, c, d, e, f) { const t = this; t.setTransform(t.a * a + t.c * b, t.b * a + t.d * b, t.a * c + t.c * d, t.b * c + t.d * d, t.a * e + t.c * f + t.e, t.b * e + t.d * f + t.f); }
    translate(x, y) { this.e += this.a * x + this.c * y; this.f += this.b * x + this.d * y; } scale(x, y) { this.a *= x; this.b *= x; this.c *= y; this.d *= y; } rotate(r) { const c = cos(r), s = sin(r); this.transform(c, s, -s, c, 0, 0); }
    // Pfad: Punkte werden wie im Browser sofort umgerechnet
    beginPath() { this.n = 0; } _p(k, x, y) { if (k && !this.n) k = 0; if (this.n > P.length - 16) return; P2(this); const q = this.pts; q[this.n++] = k; q[this.n++] = this.a * x + this.c * y + this.e; q[this.n++] = this.b * x + this.d * y + this.f; this.x = x; this.y = y; }
    moveTo(x, y) { this._p(0, x, y); this.sx = x; this.sy = y; } lineTo(x, y) { this._p(1, x, y); } closePath() { if (this.n) { this.pts[this.n++] = 3; this.x = this.sx; this.y = this.sy; } }
    bezierCurveTo(a, b, c, d, x, y) { if (!this.n) this.moveTo(a, b); if (this.n > P.length - 16) return; const q = this.pts, t = this; q[t.n++] = 2; for (const [u, v] of [[a, b], [c, d], [x, y]]) { q[t.n++] = t.a * u + t.c * v + t.e; q[t.n++] = t.b * u + t.d * v + t.f; } t.x = x; t.y = y; }
    quadraticCurveTo(a, b, x, y) { const X = this.x, Y = this.y; this.bezierCurveTo(X + (a - X) * 2 / 3, Y + (b - Y) * 2 / 3, x + (a - x) * 2 / 3, y + (b - y) * 2 / 3, x, y); }
    rect(x, y, w, h) { this.moveTo(x, y); this.lineTo(x + w, y); this.lineTo(x + w, y + h); this.lineTo(x, y + h); this.closePath(); }
    roundRect(x, y, w, h, r) { r = Array.isArray(r) ? r[0] : r || 0; r = min(r, abs(w) / 2, abs(h) / 2); this.moveTo(x + r, y); this.arcTo2(x + w - r, y + r, r, -PI / 2, 0); this.arcTo2(x + w - r, y + h - r, r, 0, PI / 2); this.arcTo2(x + r, y + h - r, r, PI / 2, PI); this.arcTo2(x + r, y + r, r, PI, PI * 1.5); this.closePath(); } arcTo2(x, y, r, a, b) { this.ellipse(x, y, r, r, 0, a, b); }
    arc(x, y, r, a, b, cc) { this.ellipse(x, y, r, r, 0, a, b, cc); }
    ellipse(x, y, rx, ry, rot, a, b, cc) {
      let d = b - a; if (!cc) { if (d >= 2 * PI) d = 2 * PI; else if (d < 0) d = ((d % (2 * PI)) + 2 * PI) % (2 * PI); } else { if (d <= -2 * PI) d = -2 * PI; else if (d > 0) d = -(((-d % (2 * PI)) + 2 * PI) % (2 * PI)); }
      const n = max(1, ceil(abs(d) / (PI / 2) - 1e-6)), s = d / n, k = 4 / 3 * tan(s / 4), C = cos(rot || 0), S = sin(rot || 0), pt = (u, v) => [x + u * rx * C - v * ry * S, y + u * rx * S + v * ry * C]; let t = a, p = pt(cos(t), sin(t)); if (this.n && this.pts[this.n - 1] !== 3) this.lineTo(...p); else this.moveTo(...p);
      for (let i = 0; i < n; i++, t += s) { const c0 = cos(t), s0 = sin(t), c1 = cos(t + s), s1 = sin(t + s); this.bezierCurveTo(...pt(c0 - k * s0, s0 + k * c0), ...pt(c1 + k * s1, s1 - k * c1), ...pt(c1, s1)); }
    }
    _path() { P.set(this.pts.subarray(0, this.n)); return this.n; }
    fill() { if (!this.n) return; this._paint(style(this.fillStyle)); N.fill(this.canvas._id, this._path()); } clip() { this.clipId = N.clip(this.canvas._id, this.n ? this._path() : 0, this.clipId); }
    stroke() { if (!this.n) return; this._paint(style(this.strokeStyle)); A[13] = this.lineWidth * Math.sqrt(abs(this.a * this.d - this.b * this.c)); A[14] = this.lineCap === "round" ? 1 : this.lineCap === "square" ? 2 : 0; A[15] = this.lineJoin === "round" ? 1 : this.lineJoin === "bevel" ? 2 : 0; N.stroke(this.canvas._id, this._path()); }
    fillRect(x, y, w, h) { this._paint(style(this.fillStyle)); A[16] = x; A[17] = y; A[18] = w; A[19] = h; N.rect(this.canvas._id); } strokeRect(x, y, w, h) { const n = this.n, p = this.pts && this.pts.slice(0, n); this.n = 0; this.rect(x, y, w, h); this.stroke(); if (n) { this.pts.set(p); this.n = n; } }
    clearRect(x, y, w, h) { this._paint(0); A[16] = x; A[17] = y; A[18] = w; A[19] = h; N.clear(this.canvas._id); }
    _font() { let f = fonts.get(this.font); if (!f) { f = N.font(this.font); fonts.set(this.font, f); } return f; }
    _text(t, x, y, stroke) { this._paint(style(stroke ? this.strokeStyle : this.fillStyle)); A[13] = stroke ? this.lineWidth : 0; A[16] = x; A[17] = y; A[18] = ALIGN[this.textAlign] || 0; A[19] = BASE[this.textBaseline] || 0; A[20] = this._font(); N.text(this.canvas._id, String(t)); }
    fillText(t, x, y) { this._text(t, x, y, false); } strokeText(t, x, y) { this._text(t, x, y, true); }
    measureText(t) { let full = false; const f = this._font(), al = ALIGN[this.textAlign] || 0, w = N.measure(f, String(t), 0); const get = () => { if (!full) { N.measure(f, String(t), 1); full = [A[17], A[18], A[19], A[20], A[21], A[22]]; } return full; }; return { width: w, get actualBoundingBoxAscent() { return get()[0]; }, get actualBoundingBoxDescent() { return get()[1]; }, get actualBoundingBoxLeft() { return get()[2] + w * al / 2; }, get actualBoundingBoxRight() { return get()[3] - w * al / 2; }, get fontBoundingBoxAscent() { return get()[4]; }, get fontBoundingBoxDescent() { return get()[5]; } }; }
    drawImage(i, ...q) { const e = i && i._src ? i._src() : 0; if (!e) return; const W = i.naturalWidth || i.width, H = i.naturalHeight || i.height; if (!W || !H) return; this._paint(0); if (q.length < 8) { A[16] = A[17] = 0; A[18] = W; A[19] = H; A[20] = q[0]; A[21] = q[1]; A[22] = q.length > 2 ? q[2] : W; A[23] = q.length > 2 ? q[3] : H; } else for (let k = 0; k < 8; k++) A[16 + k] = q[k]; N.image(this.canvas._id, e); }
    createLinearGradient(a, b, c, d) { return new Gradient(0, [a, b, 0, c, d, 0]); } createRadialGradient(a, b, r, c, d, q) { return new Gradient(1, [a, b, r, c, d, q]); }
    createImageData(w, h) { if (typeof w === "object") ({ width: w, height: h } = w); return new ImageData(w, h); } getImageData(x, y, w, h) { return new ImageData(N.get(this.canvas._id, x | 0, y | 0, w | 0, h | 0), w | 0, h | 0); } putImageData(d, x, y) { N.put(this.canvas._id, d.data, d.width, d.height, x | 0, y | 0); }
    setLineDash() {} getLineDash() { return []; } isContextLost() { return false; } getContextAttributes() { return {}; }
  }
  const P2 = (c) => { if (!c.pts) c.pts = new Float32Array(1024); if (c.n > c.pts.length - 16) { const q = new Float32Array(c.pts.length * 2); q.set(c.pts); c.pts = q; } };
  { const b = CanvasRenderingContext2D.prototype.bezierCurveTo; CanvasRenderingContext2D.prototype.bezierCurveTo = function (...a) { P2(this); b.apply(this, a); }; const c = CanvasRenderingContext2D.prototype.closePath; CanvasRenderingContext2D.prototype.closePath = function () { P2(this); c.call(this); }; }
  class ImageData { constructor(a, w, h) { if (typeof a === "number") { this.width = a; this.height = w; this.data = new Uint8ClampedArray(a * w * 4); } else { this.data = a; this.width = w; this.height = h || a.length / 4 / w; } } }
  G.ImageData = ImageData; G.CanvasRenderingContext2D = CanvasRenderingContext2D;

  // ---------------------------------------------------------------- Elemente
  class Style { constructor() { this._css = ""; } get cssText() { return this._css; } set cssText(t) { this._css = t; for (const k in this) if (k !== "_css") delete this[k]; for (const q of String(t).split(";")) { const i = q.indexOf(":"); if (i > 0) this[q.slice(0, i).trim().replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = q.slice(i + 1).trim(); } } setProperty(k, v) { this[k.replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = v; } }
  class Element extends EventTarget {
    constructor(tag) { super(); this.tagName = tag.toUpperCase(); this.style = new Style(); this.children = []; this.parentNode = null; this.dataset = {}; this.classList = { add: noop, remove: noop, toggle: noop, contains: () => false }; }
    appendChild(e) { if (e.parentNode) e.remove(); e.parentNode = this; this.children.push(e); if (e._attached) e._attached(); return e; } append(...l) { l.forEach((e) => typeof e === "object" && this.appendChild(e)); } remove() { const p = this.parentNode; if (p) { p.children = p.children.filter((x) => x !== this); this.parentNode = null; } if (this._detached) this._detached(); } removeChild(e) { e.remove(); return e; }
    replaceWith(e) { const p = this.parentNode; if (!p) return; p.children[p.children.indexOf(this)] = e; e.parentNode = p; this.parentNode = null; } setAttribute(k, v) { this[k] = v; } getAttribute(k) { return this[k] == null ? null : this[k]; } removeAttribute(k) { delete this[k]; } querySelector() { return null; } querySelectorAll() { return []; } getBoundingClientRect() { return { left: 0, top: 0, width: innerWidth, height: innerHeight }; } focus() {} blur() {} get isConnected() { return !!this.parentNode; }
  }
  class HTMLCanvasElement extends Element {
    constructor() { super("canvas"); this._w = 300; this._h = 150; this._id = 0; this._ctx = null; this._gl = null; }
    get width() { return this._w; } set width(v) { this._w = max(0, v | 0); this._size(); } get height() { return this._h; } set height(v) { this._h = max(0, v | 0); this._size(); }
    _size() { if (this._gl) N.glSize(this._gl, this._w, this._h); else if (this._id) { N.size(this._id, this._w, this._h); this._ctx._reset(); } }
    getContext(k, o) { if (k === "2d") { if (this._gl) return null; if (!this._ctx) { this._id = N.canvas(this._w, this._h); reg.register(this, this._id); this._ctx = new CanvasRenderingContext2D(this); this._opaque = !!(o && o.alpha === false); } return this._ctx; }
      if (this._ctx) return null; if (!this._glx) { this._gl = N.gl(this._w, this._h, o && o.alpha === false ? 1 : 0); if (!this._gl) return null; this._opaque = !!(o && o.alpha === false); const x = (this._glx = N.glObject(this._gl)); x.canvas = this; } return this._glx; }
    _src() { return this._gl ? -this._gl : this._id; } toDataURL() { return "data:,"; }
  }
  class HTMLImageElement extends Element {
    constructor() { super("img"); this.width = this.height = this.naturalWidth = this.naturalHeight = 0; this._id = 0; this.complete = false; }
    set src(u) { this._u = u; this.complete = false; const done = (b) => { const r = b && N.decode(b); later(() => { this.complete = true; if (r) { if (this._id) N.free(this._id); this._id = r; reg.register(this, r); this.width = this.naturalWidth = A[0]; this.height = this.naturalHeight = A[1]; this.dispatchEvent(new Event("load")); } else this.dispatchEvent(new Event("error")); }); if (r) { this._ow = A[0]; this._oh = A[1]; } }; u = String(u); if (u.startsWith("data:")) done(N.base64(u.slice(u.indexOf(",") + 1))); else fetch(u).then((r) => (r.ok ? r.arrayBuffer() : null)).then(done, () => done(null)); }
    get src() { return this._u; } _src() { return this._id; } decode() { return this.complete ? Promise.resolve() : new Promise((ok, no) => { this.addEventListener("load", () => ok(), { once: true }); this.addEventListener("error", no, { once: true }); }); }
  }
  class HTMLScriptElement extends Element { constructor() { super("script"); } get src() { return this._u ? new URL(this._u, here.href).href : ""; } set src(u) { this._u = u; } _attached() { const p = local(this.src), ok = p != null && N.run(p); later(() => this.dispatchEvent(new Event(ok ? "load" : "error"))); } }
  class HTMLIFrameElement extends Element { constructor() { super("iframe"); this._page = 0; this.contentWindow = null; } _attached() { this._page = N.frame(new URL(this.src, here.href).href); if (!this._page) return; const id = this._page; this.contentWindow = { postMessage: (d) => N.say(id, JSON.stringify(d)) }; later(() => this.dispatchEvent(new Event("load"))); } _detached() { if (this._page) N.frameEnd(this._page); this._page = 0; this.contentWindow = null; } }
  G.HTMLCanvasElement = HTMLCanvasElement; G.Image = G.HTMLImageElement = HTMLImageElement; G.createImageBitmap = async (b) => { const i = new HTMLImageElement(), buf = b instanceof Blob ? await b.arrayBuffer() : null; if (!buf) return b; const r = N.decode(buf); if (!r) throw new Error("Bild nicht lesbar"); i._id = r; reg.register(i, r); i.width = i.naturalWidth = A[0]; i.height = i.naturalHeight = A[1]; return i; };
  const doc = (G.document = new EventTarget()); doc.documentElement = new Element("html"); doc.head = new Element("head"); doc.body = new Element("body"); doc.hidden = false; doc.visibilityState = "visible"; doc.readyState = "complete"; doc.title = "";
  doc.createElement = (t) => { switch (t) { case "canvas": return new HTMLCanvasElement(); case "script": return new HTMLScriptElement(); case "iframe": return new HTMLIFrameElement(); case "img": return new HTMLImageElement(); default: return new Element(t); } };
  doc.querySelector = (q) => (/_shared\/ascii\.js/.test(q) ? { src: new URL("../_shared/ascii.js", here.href).href } : null); doc.querySelectorAll = () => []; doc.getElementById = () => null; doc.elementFromPoint = () => null;
  G.getComputedStyle = (e) => e.style; G.matchMedia = () => ({ matches: false, addEventListener: noop }); G.postMessage = (d) => later(() => G.__say(d)); G.parent = G.top = cfg.child ? { postMessage: noop } : G;
  G.HTMLElement = Element; G.focus = noop;

  // ---------------------------------------------------------------- Verbindung zur App
  const port = new EventTarget(); port.postMessage = (d) => N.post(JSON.stringify(d)); G.chrome = { webview: port };
  G.__say = (d) => { guard(() => winEv.dispatchEvent(new Event("message", { data: d, source: null }))); }; G.__sayText = (t) => G.__say(JSON.parse(t));
  G.__host = (t) => { const d = JSON.parse(t); if (cfg.child) return; guard(() => port.dispatchEvent(new Event("message", { data: d }))); };
  G.__pause = (p) => { doc.hidden = !!p; if (G.AsciiLive) guard(() => G.AsciiLive.setPaused(!!p)); };
  G.__size = (w, h, dpr) => { G.innerWidth = w; G.innerHeight = h; G.devicePixelRatio = dpr; guard(() => winEv.dispatchEvent(new Event("resize"))); };
  /** fällige Zeitgeber ausführen; Rückgabe: wann der nächste dran ist */
  G.__timers = () => { const now = N.now(); for (const [id, t] of [...timers]) { if (t.at > now || !timers.has(id)) continue; if (t.every >= 0) t.at = now + max(1, t.every); else timers.delete(id); guard(t.f, ...t.a); } let next = 1e15; for (const t of timers.values()) if (t.at < next) next = t.at; return next; };
  G.__frame = (now) => { const l = frames; frames = []; for (const [, f] of l) guard(f, now); return frames.length; };
  G.__asciiRate = (n) => N.rate(n);
  G.__waiting = () => frames.length;

  // ---------------------------------------------------------------- Ebenen für den Compositor: 16 Zahlen je Ebene
  const num = (v, full, d) => { if (v == null || v === "" || v === "auto") return d; const n = parseFloat(v); return String(v).endsWith("%") ? n / 100 * full : n; };
  function fade(e, st, now) { const to = st.opacity == null || st.opacity === "" ? 1 : +st.opacity, m = /opacity ([\d.]+)s/.exec(st.transition || ""); if (!m) return to; if (e._o === undefined) { e._o = to; e._to = to; return to; } if (e._to !== to) { e._from = e._o; e._to = to; e._t = now; } if (e._o !== to) { const k = min(1, (now - e._t) / (m[1] * 1000)); e._o = e._from + (to - e._from) * k * k * (3 - 2 * k); } return e._o; }
  G.__layers = () => {
    let n = 0; const W = innerWidth, H = innerHeight, now = N.now(), list = [...doc.body.children].map((e, i) => [+e.style.zIndex || 0, i, e]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    for (const [, , e] of list) {
      const st = e.style; if (st.display === "none") continue; const canvas = e instanceof HTMLCanvasElement, frame = e instanceof HTMLIFrameElement; let kind, id;
      if (canvas) { if (e._gl) { kind = 1; id = e._gl; } else if (e._id) { kind = 0; id = e._id; } else continue; } else if (frame) { if (!e._page) continue; kind = 3; id = e._page; } else if (st.background && st.background !== "transparent") { kind = 2; id = rgba(st.background); } else continue;
      const op = fade(e, st, now); if (op <= 0.002) continue;
      const ins = st.inset != null ? num(st.inset, 0, 0) : null, l = num(st.left, W, ins), t = num(st.top, H, ins), r = num(st.right, W, ins), b = num(st.bottom, H, ins); let w = num(st.width, W, null), h = num(st.height, H, null);
      if (w == null) w = l != null && r != null ? W - l - r : canvas ? e._w : W; if (h == null) h = t != null && b != null ? H - t - b : canvas ? e._h : H; let x = l != null ? l : r != null ? W - r - w : 0, y = t != null ? t : b != null ? H - b - h : 0;
      const tr = st.transform || ""; if (tr) { const m = /translate(X)?\(([^)]*)\)/.exec(tr), s = /scale\(([\d.]+)\)/.exec(tr), k = s ? +s[1] : 1; if (m) { const q = m[2].split(","); x += num(q[0], w, 0) * k; if (!m[1] && q[1]) y += num(q[1], h, 0) * k; } if (k !== 1) { x -= w * (k - 1) / 2; y -= h * (k - 1) / 2; w *= k; h *= k; } }
      const fl = st.filter || "", bl = /blur\(([\d.]+)px\)/.exec(fl), br = /brightness\(([\d.]+)\)/.exec(fl), o = n * 16;
      L[o] = kind; L[o + 1] = id; L[o + 2] = x; L[o + 3] = y; L[o + 4] = w; L[o + 5] = h; L[o + 6] = op; L[o + 7] = st.mixBlendMode === "screen" ? 1 : 0; L[o + 8] = bl ? +bl[1] : 0; L[o + 9] = br ? +br[1] : 1; L[o + 10] = canvas && e._opaque ? 1 : 0; if (++n >= 16) break;
    }
    return n;
  };
  G.__bg = () => rgba(doc.body.style.background || "#000");
})
