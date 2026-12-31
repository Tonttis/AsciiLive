//! Video-Rahmen: Abtastung mit Schleife und Pause, Herunterrechnung aufs Zell-Raster.
use super::{glyph_for_luminance, Grid};

/// Ein dekodierter Rahmen als RGB8-Pixel.
pub struct Frame {
    pub rgb: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// Zeigt nacheinander die Rahmen eines Videos und schleift am Ende von vorn.
pub struct Sampler {
    pub frames: usize,
    pos: usize,
    paused: bool,
}

impl Sampler {
    pub fn new(frames: usize) -> Sampler {
        Sampler { frames, pos: 0, paused: false }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Liefert den gerade zu zeigenden Rahmenindex; ohne Pause rückt er weiter und schleift.
    pub fn next(&mut self) -> usize {
        let i = self.pos;
        if !self.paused && self.frames > 0 {
            self.pos = (self.pos + 1) % self.frames;
        }
        i
    }
}

/// Rechnet einen Rahmen mittelnweise auf das Zell-Raster um (Helligkeit -> Rampe, Farbe als Tönung).
pub fn frame_to_grid(f: &Frame, grid: &mut Grid, cell: u32) {
    let cell = cell.max(1) as usize;
    let cols = (f.w as usize / cell).max(1);
    let rows = (f.h as usize / cell).max(1);
    if grid.cols as usize != cols || grid.rows as usize != rows {
        grid.resize(cols as u32, rows as u32);
    }
    for ry in 0..rows {
        for rx in 0..cols {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut n = 0u32;
            for y in (ry * cell)..((ry + 1) * cell).min(f.h as usize) {
                for x in (rx * cell)..((rx + 1) * cell).min(f.w as usize) {
                    let i = (y * f.w as usize + x) * 3;
                    r += f.rgb[i] as u32;
                    g += f.rgb[i + 1] as u32;
                    b += f.rgb[i + 2] as u32;
                    n += 1;
                }
            }
            let r = (r / n) as u8;
            let g = (g / n) as u8;
            let b = (b / n) as u8;
            let lum = (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000;
            // wie die eigene Engine (cells.js): Gamma gegen Dunkelempfindung plus Gain,
            // sonst bleibt Mittelgrau auf spärlichen Zeichen und das Bild wirkt schwarz
            let lum = (((lum as f32) / 255.0).powf(0.6) * 1.25 * 255.0).clamp(0.0, 255.0) as u32;
            let c = ry * cols + rx;
            grid.chars[c] = glyph_for_luminance(lum as u8);
            grid.rgba[c] = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(v: u8) -> Frame {
        Frame { rgb: vec![v; 4 * 4 * 3], w: 4, h: 4 }
    }

    #[test]
    fn sampler_advances_and_loops() {
        let mut s = Sampler::new(3);
        assert_eq!(s.next(), 0);
        assert_eq!(s.next(), 1);
        assert_eq!(s.next(), 2);
        assert_eq!(s.next(), 0);
    }

    #[test]
    fn sampler_holds_while_paused() {
        let mut s = Sampler::new(3);
        assert_eq!(s.next(), 0);
        s.set_paused(true);
        assert_eq!(s.next(), 1);
        assert_eq!(s.next(), 1);
        s.set_paused(false);
        assert_eq!(s.next(), 1);
        assert_eq!(s.next(), 2);
    }

    #[test]
    fn grid_follows_luminance_and_tints_from_the_frame() {
        let mut f = gray(0);
        for y in 0..4 {
            for x in 2..4 {
                let i = (y * 4 + x) * 3;
                let v = if y < 2 { 128 } else { 255 };
                f.rgb[i] = v;
                f.rgb[i + 1] = v;
                f.rgb[i + 2] = v;
            }
        }
        let mut grid = Grid::new(2, 2);
        frame_to_grid(&f, &mut grid, 2);
        // dunkle Zelle links oben, helle rechts unten, mittlere daneben
        assert!(grid.chars[0] < grid.chars[1]);
        assert!(grid.chars[1] < grid.chars[3]);
        assert_eq!(grid.chars[0], 0);
        assert_eq!(grid.chars[3], 9);
    }

    #[test]
    fn tint_copies_frame_color_into_every_cell() {
        let mut f = gray(128);
        for i in 0..16 {
            f.rgb[i * 3] = 200;
            f.rgb[i * 3 + 1] = 100;
            f.rgb[i * 3 + 2] = 50;
        }
        let mut grid = Grid::new(2, 2);
        frame_to_grid(&f, &mut grid, 2);
        for c in 0..4 {
            assert_eq!(grid.rgba[c] >> 24, 200);
            assert_eq!((grid.rgba[c] >> 16) & 0xff, 100);
            assert_eq!((grid.rgba[c] >> 8) & 0xff, 50);
        }
        assert!(grid.chars.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn grid_resizes_to_the_frame_resolution() {
        let mut grid = Grid::new(4, 4);
        let f = gray(10);
        frame_to_grid(&f, &mut grid, 2);
        assert_eq!((grid.cols, grid.rows), (2, 2));
        assert_eq!(grid.chars.len(), 4);
    }
}