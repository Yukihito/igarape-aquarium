// Input PNGs are raw WIC captures. Keep all four channels of the diagnostic
// image, including RGB records with zero owner coverage (alpha).
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
};

const W: usize = 3840;
const H: usize = 2160;

fn read(path: &str, fmt: &str) -> Vec<u8> {
    let out = Command::new("ffmpeg")
        .args([
            "-nostdin", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", fmt, "-",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{path}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout.len(), W * H * if fmt == "rgba" { 4 } else { 3 });
    out.stdout
}
fn write(path: &str, pixels: &[u8]) {
    let mut cmd = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            "3840x2160",
            "-i",
            "-",
            "-frames:v",
            "1",
            path,
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(pixels).unwrap();
    assert!(cmd.wait().unwrap().success());
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let path = &args[1];
    let rgb = read(path, "rgb24");
    let stem = path.strip_suffix(".png").unwrap();
    let raw = read(&format!("{stem}-map.png"), "rgba");
    let mut reasons = rgb.clone();
    let mut ids = rgb.clone();
    let mut counts = [[0usize; 12]; 256];
    let mut total = [0usize; 6];
    for (i, px) in raw.chunks_exact(4).enumerate() {
        let [reason, class, k, weight] = <[u8; 4]>::try_from(px).unwrap();
        total[reason as usize] += 1;
        let same = class & 3;
        let other = class & 4 != 0;
        let eligible = class & 8 != 0;
        let c = &mut counts[k as usize];
        if reason > 0 && reason < 5 {
            assert!((1..=3).contains(&same) && class < 16);
            assert!(same != 1 || weight == 0);
            assert!(same != 3 || weight == 255);
            assert!(!eligible || (reason == 2 && same == 3 && !other));
            c[reason as usize - 1] += 1;
            if reason == 1 {
                c[3 + same as usize] += 1;
                c[7] += usize::from(same == 1 && other);
                c[8] += usize::from(same == 2 && other);
                c[9] += usize::from(same == 2 && weight < 128);
                c[10] += weight as usize;
            }
            c[11] += usize::from(eligible);
        }
        let j = 3 * i;
        let gray = ((rgb[j] as u16 + 2 * rgb[j + 1] as u16 + rgb[j + 2] as u16) / 12) as u8;
        let base = [gray, gray + 4, gray + 8];
        let color = match reason {
            1 => [55, 211, 151],
            2 => [72, 146, 246],
            3 => [255, 202, 70],
            4 => [255, 92, 80],
            5 => [193, 125, 251],
            _ => base,
        };
        let owner = match (reason, same, eligible) {
            (1, 1, _) => [255, 55, 147],
            (1, 2, _) => [255, 181, 58],
            (_, _, true) => [54, 216, 232],
            _ => base,
        };
        reasons[j..j + 3].copy_from_slice(&color);
        ids[j..j + 3].copy_from_slice(&owner);
    }
    assert!(total[1] > 0 && total[2] > 0);
    println!(
        "reasons,{},{},{},{},{},{}",
        total[0], total[1], total[2], total[3], total[4], total[5]
    );
    for (k, c) in counts
        .iter()
        .enumerate()
        .filter(|(_, c)| c.iter().sum::<usize>() > 0)
    {
        print!("mat,{k}");
        for n in c {
            print!(",{n}");
        }
        println!();
    }
    write(&format!("{path}.reason.png"), &reasons);
    write(&format!("{path}.owners.png"), &ids);
    for tag in ["miss", "mix", "safe", "ref"] {
        let file = if tag == "ref" {
            if args.len() < 3 {
                continue;
            }
            args[2].clone()
        } else {
            format!("{stem}-{tag}.png")
        };
        let candidate = read(&file, "rgb24");
        let mut hist = [0usize; 256];
        let mut peak = 0;
        let mut index = 0;
        let mut sum = 0usize;
        for (i, (a, b)) in rgb
            .chunks_exact(3)
            .zip(candidate.chunks_exact(3))
            .enumerate()
        {
            let d = (0..3).map(|j| a[j].abs_diff(b[j])).max().unwrap();
            hist[d as usize] += 1;
            if d > peak {
                peak = d;
                index = i;
            }
            sum += d as usize;
            let v = d.saturating_mul(8);
            reasons[3 * i..3 * i + 3].copy_from_slice(&[v, v, v]);
        }
        let ge = |n: usize| hist[n..].iter().sum::<usize>();
        println!(
            "diff,{tag},{},{},{},{},{},{},{}",
            ge(1),
            ge(3),
            ge(8),
            peak,
            index % W,
            index / W,
            sum
        );
        if tag != "ref" {
            write(&format!("{path}.{tag}.delta.png"), &reasons);
        }
    }
}
