//! The application icon.

use std::sync::{Arc, OnceLock};

/// The app icon: the Ansuz rune (ᚨ) in gold on a bronze plaque, drawn with 4×4 supersampling.
pub fn app_icon() -> Arc<egui::IconData> {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        let n = 128usize;
        let nf = n as f32;
        let mut rgba = vec![0u8; n * n * 4];
        // Rounded square plaque.
        let (c, half, rad) = (nf * 0.5, nf * 0.5 - 3.0, nf * 0.2);
        let plaque = |x: f32, y: f32| -> f32 {
            let qx = ((x - c).abs() - (half - rad)).max(0.0);
            let qy = ((y - c).abs() - (half - rad)).max(0.0);
            (qx * qx + qy * qy).sqrt() - rad + ((x - c).abs() - (half - rad)).max((y - c).abs() - (half - rad)).min(0.0)
        };
        // Rune strokes, mapped from the unit square into the plaque.
        let (rx, ry, rw, rh) = (nf * 0.17, nf * 0.12, nf * 0.66, nf * 0.76);
        let segs: Vec<((f32, f32), (f32, f32))> = super::style::ansuz_segments()
            .iter()
            .map(|&((ax, ay), (bx, by))| ((rx + ax * rw, ry + ay * rh), (rx + bx * rw, ry + by * rh)))
            .collect();
        let stroke = nf * 0.062;
        let rune = |x: f32, y: f32| -> f32 {
            let mut d = f32::MAX;
            for &((ax, ay), (bx, by)) in &segs {
                let (px, py, vx, vy) = (x - ax, y - ay, bx - ax, by - ay);
                let t = ((px * vx + py * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                let (dx, dy) = (px - vx * t, py - vy * t);
                d = d.min((dx * dx + dy * dy).sqrt());
            }
            d - stroke
        };
        let ss = 4;
        for y in 0..n {
            for x in 0..n {
                let (mut cov_plaque, mut cov_border, mut cov_rune) = (0.0f32, 0.0f32, 0.0f32);
                for sy in 0..ss {
                    for sx in 0..ss {
                        let fx = x as f32 + (sx as f32 + 0.5) / ss as f32;
                        let fy = y as f32 + (sy as f32 + 0.5) / ss as f32;
                        let d = plaque(fx, fy);
                        if d <= 0.0 {
                            cov_plaque += 1.0;
                            if d > -nf * 0.03 {
                                cov_border += 1.0;
                            }
                            if rune(fx, fy) <= 0.0 {
                                cov_rune += 1.0;
                            }
                        }
                    }
                }
                let k = (ss * ss) as f32;
                let (cp, cb, cr) = (cov_plaque / k, cov_border / k, cov_rune / k);
                if cp <= 0.0 {
                    continue;
                }
                let t = y as f32 / nf;
                // Bronze gradient, gold rim, bright gold rune.
                let bg = [92.0 - 50.0 * t, 58.0 - 32.0 * t, 30.0 - 16.0 * t];
                let rim = [232.0, 168.0, 78.0];
                let gold = [255.0, 206.0 - 26.0 * t, 112.0 - 40.0 * t];
                let mut col = bg;
                let edge = (cb / cp.max(1e-3)).min(1.0);
                for i in 0..3 {
                    col[i] = col[i] * (1.0 - edge) + rim[i] * edge;
                    let r = (cr / cp.max(1e-3)).min(1.0);
                    col[i] = col[i] * (1.0 - r) + gold[i] * r;
                }
                let o = (y * n + x) * 4;
                rgba[o] = col[0].clamp(0.0, 255.0) as u8;
                rgba[o + 1] = col[1].clamp(0.0, 255.0) as u8;
                rgba[o + 2] = col[2].clamp(0.0, 255.0) as u8;
                rgba[o + 3] = (cp * 255.0) as u8;
            }
        }
        Arc::new(egui::IconData { rgba, width: n as u32, height: n as u32 })
    })
    .clone()
}
