#[cfg(target_os = "windows")]
mod win_icon {
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    /// Render the minimalist Tsukiyomi Moon + Subtitle Bars emblem as RGBA bytes.
    fn render_icon_rgba(size: u32) -> Vec<u8> {
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        let s = size as f32;

        for y in 0..size {
            for x in 0..size {
                let fx = (x as f32 + 0.5) / s;
                let fy = (y as f32 + 0.5) / s;

                let bx = (fx - 0.5).abs() - 0.34;
                let by = (fy - 0.5).abs() - 0.34;
                let d_bg = (bx.max(0.0).powi(2) + by.max(0.0).powi(2)).sqrt()
                    + bx.max(by).min(0.0)
                    - 0.14;
                let bg_a = (0.5 - d_bg * s).clamp(0.0, 1.0);
                if bg_a <= 0.0 {
                    continue;
                }

                let rim = (1.0 - ((d_bg.abs() * s) / 1.15)).clamp(0.0, 1.0) * 0.25;
                let mut r = 14.0 + rim * 70.0;
                let mut g = 15.0 + rim * 72.0;
                let mut b = 18.0 + rim * 82.0;

                let d_moon = ((fx - 0.50).powi(2) + (fy - 0.43).powi(2)).sqrt() - 0.26;
                let moon_a = (0.5 - d_moon * s).clamp(0.0, 1.0);
                if moon_a > 0.0 {
                    r = r * (1.0 - moon_a) + 229.0 * moon_a;
                    g = g * (1.0 - moon_a) + 77.0 * moon_a;
                    b = b * (1.0 - moon_a) + 46.0 * moon_a;
                }

                let bar1_cut_x = (fx - 0.50).abs() - 0.30;
                let bar1_cut_y = (fy - 0.62).abs() - 0.055;
                let cut1_a = (0.5 - bar1_cut_x.max(bar1_cut_y) * s).clamp(0.0, 1.0);
                if cut1_a > 0.0 {
                    r = r * (1.0 - cut1_a) + 14.0 * cut1_a;
                    g = g * (1.0 - cut1_a) + 15.0 * cut1_a;
                    b = b * (1.0 - cut1_a) + 18.0 * cut1_a;
                }

                let b1x = (fx - 0.50).abs() - 0.25;
                let b1y = (fy - 0.62).abs() - 0.028;
                let d_b1 = (b1x.max(0.0).powi(2) + b1y.max(0.0).powi(2)).sqrt()
                    + b1x.max(b1y).min(0.0)
                    - 0.014;
                let b1_a = (0.5 - d_b1 * s).clamp(0.0, 1.0);

                let b2x = (fx - 0.50).abs() - 0.16;
                let b2y = (fy - 0.74).abs() - 0.026;
                let d_b2 = (b2x.max(0.0).powi(2) + b2y.max(0.0).powi(2)).sqrt()
                    + b2x.max(b2y).min(0.0)
                    - 0.014;
                let b2_a = (0.5 - d_b2 * s).clamp(0.0, 1.0);

                let fg_a = b1_a.max(b2_a);
                if fg_a > 0.0 {
                    r = r * (1.0 - fg_a) + 240.0 * fg_a;
                    g = g * (1.0 - fg_a) + 242.0 * fg_a;
                    b = b * (1.0 - fg_a) + 245.0 * fg_a;
                }

                let idx = ((y * size + x) * 4) as usize;
                rgba[idx] = r.round() as u8;
                rgba[idx + 1] = g.round() as u8;
                rgba[idx + 2] = b.round() as u8;
                rgba[idx + 3] = (bg_a * 255.0).round() as u8;
            }
        }

        rgba
    }

    fn make_dib_entry(size: u32, rgba: &[u8]) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&(size as i32).to_le_bytes());
        dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&((size * size * 4) as u32).to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());

        for y in (0..size).rev() {
            for x in 0..size {
                let idx = ((y * size + x) * 4) as usize;
                dib.push(rgba[idx + 2]);
                dib.push(rgba[idx + 1]);
                dib.push(rgba[idx]);
                dib.push(rgba[idx + 3]);
            }
        }

        let row_bytes = ((size + 31) / 32 * 4) as usize;
        dib.extend(std::iter::repeat(0u8).take(row_bytes * size as usize));
        dib
    }

    fn write_ico(path: &PathBuf) {
        let sizes = [16u32, 32, 48, 64];
        let entries: Vec<(u32, Vec<u8>)> = sizes
            .iter()
            .map(|&sz| (sz, make_dib_entry(sz, &render_icon_rgba(sz))))
            .collect();

        let mut ico = Vec::new();
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&(entries.len() as u16).to_le_bytes());

        let mut offset = 6u32 + (entries.len() as u32) * 16;
        for (sz, data) in &entries {
            ico.push(*sz as u8);
            ico.push(*sz as u8);
            ico.push(0);
            ico.push(0);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += data.len() as u32;
        }

        for (_, data) in entries {
            ico.extend_from_slice(&data);
        }

        fs::write(path, ico).expect("Failed to write generated app.ico");
    }

    pub fn embed() {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let ico_path = out_dir.join("tsukiyomi.ico");
        write_ico(&ico_path);

        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "TSUKIYOMI");
        res.set("FileDescription", "TSUKIYOMI");
        res.compile().expect("Failed to compile Windows icon resource");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(target_os = "windows")]
    win_icon::embed();
}
