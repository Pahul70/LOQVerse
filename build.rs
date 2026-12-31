use std::{env, fs, path::PathBuf, process::Command};

// Render the dashboard's three arcs analytically, including at Windows small-icon sizes.
fn pixels(n: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let mut coverage = 0;
            let mut white = 0;
            for j in 0..4 {
                for i in 0..4 {
                    let scale = |v: usize| (v as f32 + 0.5) / (n * 2) as f32 - 1.;
                    let (x, y) = (scale(x * 4 + i), scale(y * 4 + j));
                    if (x.abs() - 0.61).max(0.).hypot((y.abs() - 0.61).max(0.)) > 0.39 {
                        continue;
                    }
                    coverage += 1;
                    let phase = (y.atan2(x) - std::f32::consts::FRAC_PI_2)
                        .rem_euclid(std::f32::consts::TAU / 3.);
                    let gap = if n <= 24 { 0.135 } else { 0.09 };
                    if (0.48..0.79).contains(&x.hypot(y))
                        && phase > gap
                        && phase < std::f32::consts::TAU / 3. - gap
                    {
                        white += 1;
                    }
                }
            }
            let c = (255 * white / coverage.max(1)) as u8;
            rgba.extend([c, c, c, (255 * coverage / 16) as u8]);
        }
    }
    rgba
}
fn main() {
    println!("cargo:rerun-if-changed=assets/loq-15irx9-front.png");
    let mut laptop = image::open("assets/loq-15irx9-front.png")
        .expect("front photo")
        .to_rgba8();
    for y in 333..1075 {
        for x in 347..1652 {
            laptop.get_pixel_mut(x, y).0 = [0; 4];
        }
    }
    let crop = image::imageops::crop_imm(&laptop, 150, 285, 1700, 1450).to_image();
    let small = image::imageops::resize(&crop, 680, 580, image::imageops::FilterType::Triangle);
    small
        .save(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("laptop.png"))
        .unwrap();
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("ring.rgba"), pixels(64)).unwrap();
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let rgba = pixels(n);
        let mask = n.div_ceil(32) * 4 * n;
        let len = 40 + rgba.len() + mask;
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((len as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + images.len()) as u32).to_le_bytes());
        for v in [
            40,
            n as u32,
            2 * n as u32,
            0x200001,
            0,
            rgba.len() as u32,
            0,
            0,
            0,
            0,
        ] {
            images.extend(v.to_le_bytes());
        }
        for row in rgba.chunks_exact(n * 4).rev() {
            images.extend(row);
        }
        images.resize(images.len() + mask, 0);
    }
    ico.extend(images);
    fs::write(out.join("ring.ico"), ico).unwrap();
    fs::write(out.join("icon.rc"), "1 ICON \"ring.ico\"\r\n").unwrap();
    let mut rc = PathBuf::from("rc.exe");
    if let Some(pf) = env::var_os("ProgramFiles(x86)") {
        let sdk = PathBuf::from(pf).join("Windows Kits/10/bin");
        if let Ok(entries) = fs::read_dir(sdk) {
            if let Some(path) = entries
                .flatten()
                .map(|d| d.path().join("x64/rc.exe"))
                .filter(|p| p.exists())
                .max()
            {
                rc = path;
            }
        }
    }
    assert!(Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "icon.rc"])
        .status()
        .expect("Windows SDK resource compiler")
        .success());
    println!(
        "cargo:rustc-link-arg-bin=loq-verse={}",
        out.join("icon.res").display()
    );
}
