use std::{env, fs, path::PathBuf, process::Command};
fn pixel(x: f32, y: f32) -> [u8; 4] {
    let inside = (x.abs() - 0.69).max(0.).hypot((y.abs() - 0.69).max(0.)) <= 0.29;
    if !inside {
        return [0; 4];
    }
    let x = x + 0.11 * y;
    let outer = x.abs() < 0.61 && y.abs() < 0.61 && x.abs() + y.abs() < 1.01;
    let inner = x.abs() < 0.35 && y.abs() < 0.35 && x.abs() + y.abs() < 0.60;
    let gap = x > 0. && y < -0.085 && y > -0.315;
    let bar = x > -0.04 && x < 0.6 && (-0.085..0.14).contains(&y);
    if outer && !inner && !gap || bar {
        [14, 22, 26, 255]
    } else {
        [178, (243. - y * 10.) as u8, 85, 255]
    }
}
fn raster(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0u32; 4];
            for i in 0..4 {
                for j in 0..4 {
                    let coord = |v: usize, t: usize| {
                        (v as f32 + (t as f32 + 0.5) / 4.) * 2. / n as f32 - 1.
                    };
                    let p = pixel(coord(x, i), coord(y, j));
                    for k in 0..4 {
                        sum[k] += p[k] as u32;
                    }
                }
            }
            for v in sum {
                out.push((v / 16) as u8);
            }
        }
    }
    out
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("play.rgba"), raster(64)).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows"
        || env::var_os("CARGO_FEATURE_DESKTOP").is_none()
    {
        return;
    }
    let sizes = [16usize, 20, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let mut bmp = Vec::new();
        for v in [40, n as u32, 2 * n as u32, 0x200001, 0, 0, 0, 0, 0, 0] {
            bmp.extend(v.to_le_bytes());
        }
        for row in raster(n).chunks(4 * n).rev() {
            for p in row.chunks(4) {
                bmp.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        bmp.resize(bmp.len() + n * n.div_ceil(32) * 4, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bmp.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + data.len()) as u32).to_le_bytes());
        data.extend(bmp);
    }
    ico.extend(data);
    fs::write(out.join("play.ico"), ico).unwrap();
    fs::write(out.join("play.rc"), "1 ICON \"play.ico\"\n").unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let file = if msvc { "play.res" } else { "play.o" };
    let mut compile = if msvc {
        let mut c = Command::new("rc.exe");
        c.args(["/fo", "play.res", "play.rc"]);
        c
    } else {
        let mut c = Command::new("windres");
        c.args(["play.rc", "-O", "coff", "-o", "play.o"]);
        c
    };
    assert!(compile.current_dir(&out).status().unwrap().success());
    println!(
        "cargo:rustc-link-arg-bin=g15-play={}",
        out.join(file).display()
    );
}
