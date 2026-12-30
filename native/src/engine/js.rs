//! Hilfen für Funktionen, die JavaScript aufruft.
use std::ffi::c_void;

/// Ein Aufruf aus JavaScript
pub struct Call<'a, 's, 'i, T> { pub on: &'a mut T, pub scope: &'a mut v8::PinScope<'s, 'i>, pub args: v8::FunctionCallbackArguments<'s>, pub rv: v8::ReturnValue<'s, v8::Value> }
pub type Fun<T> = for<'a, 's, 'i> fn(&mut Call<'a, 's, 'i, T>);
/// Gehört zu einer JavaScript-Funktion: worauf sie wirkt und was sie tut. Lebt so lange wie die Seite.
pub struct Bound<T> { pub on: *mut T, pub f: Fun<T>, pub before: fn(&mut T) }

fn enter<'s, 'i, T: 'static>(scope: &mut v8::PinScope<'s, 'i>, args: v8::FunctionCallbackArguments<'s>, rv: v8::ReturnValue<'s, v8::Value>) {
    let Ok(e) = v8::Local::<v8::External>::try_from(args.data()) else { return };
    let b = unsafe { &*(e.value() as *const Bound<T>) };
    let on = unsafe { &mut *b.on };
    (b.before)(on);
    (b.f)(&mut Call { on, scope, args, rv });
}
pub fn function<'s, T: 'static>(scope: &mut v8::PinScope<'s, '_>, b: &Bound<T>) -> v8::Local<'s, v8::Function> {
    let d = v8::External::new(scope, b as *const Bound<T> as *mut c_void);
    v8::Function::builder(enter::<T>).data(d.into()).build(scope).unwrap()
}

impl<T> Call<'_, '_, '_, T> {
    pub fn len(&self) -> i32 { self.args.length() }
    pub fn num(&mut self, n: i32) -> f64 { let v = self.args.get(n); if let Ok(x) = v8::Local::<v8::Number>::try_from(v) { x.value() } else if v.is_true() { 1.0 } else { 0.0 } }
    pub fn i(&mut self, n: i32) -> i32 { self.num(n) as i64 as i32 }
    pub fn u(&mut self, n: i32) -> u32 { self.num(n) as i64 as u32 }
    pub fn f(&mut self, n: i32) -> f32 { self.num(n) as f32 }
    pub fn text(&mut self, n: i32) -> String { self.args.get(n).to_rust_string_lossy(self.scope) }
    /// Bytes eines ArrayBuffer oder einer Sicht darauf
    pub fn bytes(&mut self, n: i32) -> Option<&'static mut [u8]> {
        let v = self.args.get(n);
        if let Ok(x) = v8::Local::<v8::ArrayBufferView>::try_from(v) { let (p, l) = (x.data() as *mut u8, x.byte_length()); return Some(if l == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, l) } }); }
        if let Ok(x) = v8::Local::<v8::ArrayBuffer>::try_from(v) { let l = x.byte_length(); return Some(match x.data() { Some(p) if l > 0 => unsafe { std::slice::from_raw_parts_mut(p.as_ptr() as *mut u8, l) }, _ => &mut [] }); }
        None
    }
    /// Zahlen aus einem Float32Array oder einer gewöhnlichen Liste
    pub fn floats(&mut self, n: i32) -> Vec<f32> {
        let v = self.args.get(n);
        if v.is_float32_array() { let b = self.bytes(n).unwrap(); return b.chunks_exact(4).map(|c| f32::from_ne_bytes(c.try_into().unwrap())).collect(); }
        let Ok(o) = v8::Local::<v8::Object>::try_from(v) else { return vec![] };
        let key = v8::String::new(self.scope, "length").unwrap(); let len = o.get(self.scope, key.into()).and_then(|l| l.uint32_value(self.scope)).unwrap_or(0);
        (0..len).map(|i| o.get_index(self.scope, i).and_then(|x| x.number_value(self.scope)).unwrap_or(0.0) as f32).collect()
    }
    pub fn give(&mut self, v: f64) { self.rv.set_double(v); }
    pub fn give_int(&mut self, v: i32) { self.rv.set_int32(v); }
    pub fn give_text(&mut self, s: &str) { let v = v8::String::new(self.scope, s).unwrap(); self.rv.set(v.into()); }
    pub fn give_buffer(&mut self, data: Vec<u8>) { let v = buffer(self.scope, data); self.rv.set(v.into()); }
}
pub fn buffer<'s>(scope: &mut v8::PinScope<'s, '_>, data: Vec<u8>) -> v8::Local<'s, v8::ArrayBuffer> {
    if data.is_empty() { return v8::ArrayBuffer::new(scope, 0); }
    let s = v8::ArrayBuffer::new_backing_store_from_vec(data).make_shared(); v8::ArrayBuffer::with_backing_store(scope, &s)
}
