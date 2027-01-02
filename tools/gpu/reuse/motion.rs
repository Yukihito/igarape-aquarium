// Difference between two final colour sequences. Temporal differences are
// evaluated at the same screen pixel, not after compensating camera motion.
use std::{env, fs::File, io::Read};

const N: usize = 512 * 288;
fn main() {
    let mut clips: Vec<_> = env::args()
        .skip(1)
        .map(|p| File::open(p).unwrap())
        .collect();
    assert_eq!(clips.len(), 2);
    let mut rgb = [vec![0u8; N * 4], vec![0u8; N * 4]];
    let mut last = vec![[0i16; 3]; N];
    println!("tick,ge1,ge3,ge8,max,change8,jump");
    for t in 0..240 {
        for (clip, dst) in clips.iter_mut().zip(&mut rgb) {
            clip.read_exact(dst).unwrap();
        }
        let (mut a, mut b, mut c, mut peak, mut d, mut jump) = (0, 0, 0, 0, 0, 0);
        for (i, prev) in last.iter_mut().enumerate() {
            let (mut x, mut y) = (0, 0);
            for (k, v) in prev.iter_mut().enumerate() {
                let delta = rgb[1][4 * i + k] as i16 - rgb[0][4 * i + k] as i16;
                x = x.max(delta.abs());
                if t > 0 {
                    y = y.max((delta - *v).abs());
                }
                *v = delta;
            }
            a += i32::from(x > 0);
            b += i32::from(x >= 3);
            c += i32::from(x >= 8);
            peak = peak.max(x);
            d += i32::from(y >= 8);
            jump = jump.max(y);
        }
        println!("{t},{a},{b},{c},{peak},{d},{jump}");
    }
    for mut f in clips {
        assert_eq!(f.read(&mut [0]).unwrap(), 0);
    }
}
