//! Video-Dekodierung ueber Media Foundation: Rahmen als RGB8-Blöcke in eine begrenzte Queue.
//! Liest mit IMFSourceReader, bittet RGB32-Ansicht, mittelt pro Zellblock herab und
//! schiebt Frames per try_send in die Queue (begrenzte Speicher, kein Volldecode).
use std::sync::mpsc::Receiver;
use super::video::Frame;
use windows::Win32::Media::MediaFoundation::*;

pub fn decode_stream(path: &str, cols: u32, rows: u32) -> Result<Receiver<Frame>, String> {
    if !std::path::Path::new(path).exists() {
        return Err(format!("video fehlt: {path}"));
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let owned = path.to_string();
    std::thread::spawn(move || {
        let _ = run(&owned, cols, rows, tx);
    });
    Ok(rx)
}

fn downsample(pixels: &[u8], stride: usize, w: u32, h: u32, cols: u32, rows: u32) -> Frame {
    let mut rgb = vec![0u8; cols as usize * rows as usize * 3];
    for ry in 0..rows as usize {
        for rx in 0..cols as usize {
            let y0 = (ry * h as usize) / rows as usize;
            let y1 = (((ry + 1) * h as usize) / rows as usize).max(y0 + 1);
            let x0 = (rx * w as usize) / cols as usize;
            let x1 = (((rx + 1) * w as usize) / cols as usize).max(x0 + 1);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in y0..y1.min(h as usize) {
                for x in x0..x1.min(w as usize) {
                    let p = y * stride + x * 4;
                    if p + 2 >= pixels.len() {
                        continue;
                    }
                    r += pixels[p] as u32;
                    g += pixels[p + 1] as u32;
                    b += pixels[p + 2] as u32;
                    n += 1;
                }
            }
            let c = ry * cols as usize + rx;
            if n == 0 {
                continue;
            }
            rgb[c * 3] = (r / n) as u8;
            rgb[c * 3 + 1] = (g / n) as u8;
            rgb[c * 3 + 2] = (b / n) as u8;
        }
    }
    Frame { rgb, w: cols, h: rows }
}

fn run(path: &str, cols: u32, rows: u32, tx: std::sync::mpsc::SyncSender<Frame>) -> Result<(), String> {
    unsafe {
        MFStartup(0x00020008, 0).map_err(|e| e.to_string())?;
        let url = format!("file:///{}", path.replace('\\', "/"));
        let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&windows::core::HSTRING::from(url), None)
            .map_err(|e| e.to_string())?;
        let mt = MFCreateMediaType().map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
        reader
            .SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &mt)
            .map_err(|e| e.to_string())?;
        loop {
            let mut actual = 0u32;
            let mut sflags = 0u32;
            let mut sample: Option<IMFSample> = None;
            let mut stamp = 0i64;
            reader
                .ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    Some(&mut actual),
                    Some(&mut sflags),
                    Some(&mut stamp),
                    Some(&mut sample),
                )
                .map_err(|e| e.to_string())?;
            let Some(sample) = sample else { break };
            let buf: IMFMediaBuffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut max = 0u32;
            let mut cur = 0u32;
            buf.Lock(&mut ptr, Some(&mut max), Some(&mut cur)).map_err(|e| e.to_string())?;
            let h = rows;
            let w = cols;
            let stride = if cur as usize >= h as usize * w as usize * 4 {
                w as usize * 4
            } else {
                (cur as usize / h as usize).max(w as usize * 4)
            };
            let f = downsample(std::slice::from_raw_parts(ptr, cur as usize), stride, w, h, cols, rows);
            buf.Unlock().map_err(|e| e.to_string())?;
            let _ = tx.send(f);
        }
        MFShutdown();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_an_error() {
        let e = decode_stream("irgendwas-gibt-es-nicht.mp4", 4, 4).unwrap_err();
        assert!(e.contains("video fehlt"), "{e}");
    }

    #[test]
    fn downsample_mittels_blockweise() {
        let w = 4u32;
        let h = 4u32;
        let mut px = vec![0u8; 4 * 4 * 4];
        for i in [0usize, 1, 4, 5] {
            px[i * 4] = 255;
            px[i * 4 + 1] = 255;
            px[i * 4 + 2] = 255;
        }
        let f = downsample(&px, 16, w, h, 2, 2);
        assert_eq!(f.w, 2);
        assert_eq!(f.h, 2);
        // links oben weiss, rest schwarz
        assert_eq!(&f.rgb[0..3], &[255, 255, 255]);
        assert_eq!(&f.rgb[3..6], &[0, 0, 0]);
    }
}