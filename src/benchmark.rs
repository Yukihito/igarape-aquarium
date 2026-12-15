//! Fixed offscreen workload. Render one case per renderer so a previous
//! close-up or SSAO run cannot leave cached textures in the next measurement.
use crate::{Action, Scene, Session, abi::Benchmark, aquarium_run};
use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

const WARMUP: usize = 5;
const START: f64 = 12.;
const HEADER: &str =
    "case,cpu_median_ms,cpu_p95_ms,gpu_median_ms,gpu_p95_ms,metal_median_mib,metal_p95_mib";

#[derive(Clone, Copy)]
struct Case {
    width: u32,
    height: u32,
    shrimp: bool,
    samples: u32,
    lightweight: bool,
    ssao: bool,
}

impl Case {
    fn name(self) -> String {
        let view = if self.shrimp { "shrimp" } else { "tank" };
        let ao = if self.ssao { "on" } else { "off" };
        let scale = if self.lightweight { "-85pct" } else { "" };
        format!(
            "{}x{}-{view}-{}x{scale}-ssao-{ao}",
            self.width, self.height, self.samples
        )
    }
}

fn cases() -> impl Iterator<Item = Case> {
    suite(false)
}

fn suite(compare_modes: bool) -> impl Iterator<Item = Case> {
    // Keep the original 12-case suite compatible with saved reports.
    // In a quality comparison, both modes include the same size output.
    let sizes: &[(u32, u32)] = if compare_modes {
        &[(1600, 1000), (2240, 1410), (3200, 2000)]
    } else {
        &[(1600, 1000), (3200, 2000)]
    };
    let settings: &[(u32, bool, bool)] = if compare_modes {
        &[(4, true, false), (2, true, true)]
    } else {
        &[(4, true, false), (4, false, false), (1, true, false)]
    };
    sizes.iter().flat_map(move |&(width, height)| {
        [false, true].into_iter().flat_map(move |shrimp| {
            settings
                .iter()
                .map(move |&(samples, ssao, lightweight)| Case {
                    width,
                    height,
                    shrimp,
                    samples,
                    ssao,
                    lightweight,
                })
        })
    })
}

// Median of the two central observations for an even sample count.
// P95 is the nearest rank (29th of 30).
fn stats(values: impl Iterator<Item = f64>) -> [f64; 2] {
    let mut sorted: Vec<_> = values.collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let median = (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.;
    [median, sorted[(n * 95).div_ceil(100) - 1]]
}

fn summarize(b: &Benchmark) -> [f64; 6] {
    let samples = &b.frames[WARMUP..];
    let [cpu, cpu95] = stats(samples.iter().map(|m| m.cpu_ms));
    let [gpu, gpu95] = stats(samples.iter().map(|m| m.gpu_ms));
    let [memory, memory95] = stats(samples.iter().map(|m| m.allocated as f64 / 1048576.));
    [cpu, cpu95, gpu, gpu95, memory, memory95]
}

fn metadata(b: &Benchmark) -> String {
    let model = String::from_utf8_lossy(&b.model);
    let gpu = String::from_utf8_lossy(&b.gpu);
    let os = String::from_utf8_lossy(&b.os);
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    format!(
        "{} / {} / {} / {} / {profile}\nstart={START}s step=1/60s warmup={WARMUP} measured={}\n",
        model.trim_end_matches('\0'),
        gpu.trim_end_matches('\0'),
        os.trim_end_matches('\0'),
        std::env::consts::ARCH,
        b.frames.len() - WARMUP
    )
}

pub fn run(
    mut scene: Scene,
    session: &mut Session,
    dir: &Path,
    compare_modes: bool,
) -> io::Result<()> {
    fs::create_dir(dir)?;
    let mut raw = File::create_new(dir.join("frames.csv"))?;
    let mut summary = File::create_new(dir.join("summary.csv"))?;
    writeln!(raw, "case,frame,time_s,warmup,cpu_ms,gpu_ms,metal_bytes")?;
    writeln!(summary, "{HEADER}")?;
    let mut machine = None;
    for case in suite(compare_modes) {
        let name = case.name();
        let png = dir.join(format!("{name}.png"));
        let path = png_path(&png)?;
        session.seek(0.);
        session.seek(START);
        session.input(Action::Ssao(case.ssao));
        if case.shrimp {
            session.input(Action::Shrimp(None));
        }
        let mut result = Benchmark {
            width: case.width,
            height: case.height,
            model: [0; 128],
            gpu: [0; 128],
            os: [0; 128],
            frames: [Default::default(); 35],
        };
        // Synchronous call. Keep the scene storage, session and output alive
        // until the last command buffer has completed and the renderer exits.
        scene.state = (session as *mut Session).cast();
        let code = unsafe {
            aquarium_run(
                &scene,
                path.as_ptr(),
                false,
                case.samples,
                case.lightweight,
                &mut result,
            )
        };
        if code != 0 {
            return Err(io::Error::other(format!("計測に失敗しました {name}")));
        }
        let info = metadata(&result);
        if machine.is_none() {
            fs::write(dir.join("machine.txt"), &info)?;
            machine = Some(info.clone());
        }
        if machine.as_ref() != Some(&info) {
            return Err(io::Error::other("計測中にGPUが変わりました"));
        }
        for (i, m) in result.frames.iter().enumerate() {
            writeln!(
                raw,
                "{name},{i},{:.9},{},{:.6},{:.6},{}",
                START + i as f64 / 60.,
                i < WARMUP,
                m.cpu_ms,
                m.gpu_ms,
                m.allocated
            )?;
        }
        let [c, c95, g, g95, a, a95] = summarize(&result);
        writeln!(
            summary,
            "{name},{c:.6},{c95:.6},{g:.6},{g95:.6},{a:.6},{a95:.6}"
        )?;
        println!("{name:31} CPU {c:.3} ms   GPU {g:.2} ms (p95 {g95:.2})   Metal {a:.1} MiB");
    }
    Ok(())
}

fn png_path(path: &Path) -> io::Result<CString> {
    Ok(CString::new(path.to_str().ok_or_else(|| {
        io::Error::other("撮影先にはUTF-8のパスを指定してください")
    })?)?)
}

fn image_diff(before: &Path, after: &Path) -> io::Result<String> {
    use std::ffi::c_char;
    unsafe extern "C" {
        fn aqua_pixel_diff(
            before: *const c_char,
            after: *const c_char,
            pixels: *mut u64,
            max_delta: *mut u8,
        ) -> bool;
    }
    if fs::read(before)? == fs::read(after)? {
        return Ok("一致".into());
    }
    let (a, b) = (png_path(before)?, png_path(after)?);
    let (mut pixels, mut delta) = (0, 0);
    // The native call writes two scalars and borrows the paths only for this call.
    if !unsafe { aqua_pixel_diff(a.as_ptr(), b.as_ptr(), &mut pixels, &mut delta) } {
        return Err(io::Error::other("PNGの画素形式を比較できません"));
    }
    Ok(format!("{pixels}画素 / 最大差{delta}"))
}

fn rows(csv: &str) -> io::Result<Vec<[f64; 6]>> {
    let invalid = || io::Error::other("計測条件または集計データを確認してください");
    let mut lines = csv.lines();
    if lines.next() != Some(HEADER) {
        return Err(invalid());
    }
    let mut rows = Vec::new();
    for case in cases() {
        let mut fields = lines.next().ok_or_else(invalid)?.split(',');
        if fields.next() != Some(case.name().as_str()) {
            return Err(invalid());
        }
        let mut values = [0.; 6];
        for v in &mut values {
            *v = fields
                .next()
                .and_then(|x| x.parse::<f64>().ok())
                .filter(|x| x.is_finite() && *x >= 0.)
                .ok_or_else(invalid)?;
        }
        if fields.next().is_some() {
            return Err(invalid());
        }
        rows.push(values);
    }
    if lines.next().is_some() {
        return Err(invalid());
    }
    Ok(rows)
}

pub fn compare(before: &Path, after: &Path) -> io::Result<()> {
    use std::fmt::Write;
    let info = fs::read_to_string(after.join("machine.txt"))?;
    if info != fs::read_to_string(before.join("machine.txt"))? {
        return Err(io::Error::other("機種、OS、ビルド、計測条件が一致しません"));
    }
    let mut html = String::from(include_str!("../assets/benchmark.html"));
    let escaped = info
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    writeln!(html, "<p>{escaped}</p><div><table><thead><tr><th>解像度・視点<th>MSAA<th>SSAO<th>CPU 準備 (ms)<th>GPU (ms)<th>Metal (MiB)<th>増減 (MiB)<th>12秒の画像</tr></thead><tbody>").unwrap();
    let load = |dir: &Path| rows(&fs::read_to_string(dir.join("summary.csv"))?);
    for ((case, a), b) in cases().zip(load(before)?).zip(load(after)?) {
        let name = case.name();
        let png = format!("{name}.png");
        let diff = image_diff(&before.join(&png), &after.join(&png))?;
        let label = if diff == "一致" {
            diff.clone()
        } else {
            format!("<strong>{diff}</strong>")
        };
        let view = if case.shrimp {
            "エビ接写"
        } else {
            "全景"
        };
        let ao = if case.ssao { "オン" } else { "オフ" };
        write!(
            html,
            "<tr><td>{}×{}　{view}<td>×{}<td>{ao}",
            case.width, case.height, case.samples
        )
        .unwrap();
        for (i, digits) in [(0, 3), (2, 2), (4, 1)] {
            write!(
                html,
                "<td>{:.digits$} → {:.digits$}<small>{:.digits$} → {:.digits$}</small>",
                a[i],
                b[i],
                a[i + 1],
                b[i + 1]
            )
            .unwrap();
        }
        writeln!(
            html,
            "<td><b>{:+.1}</b><td><a href='{png}'>{label}</a></tr>",
            b[4] - a[4]
        )
        .unwrap();
        println!(
            "{name:31} GPU {:.2} → {:.2} ms   Metal {:.1} → {:.1} MiB   PNG {}",
            a[2], b[2], a[4], b[4], diff
        );
    }
    html.push_str("</tbody></table></div><p>画像のリンクから変更後のPNGを開けます。PNGのバイト列が異なる場合は、異なる画素数と各成分の最大差（0〜255）を表示します。</p></html>");
    let report = after.join("comparison.html");
    File::create_new(&report)?.write_all(html.as_bytes())?;
    println!("{}", report.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_warmup_and_computes_median_and_nearest_rank_separately() {
        let mut b = Benchmark {
            width: 0,
            height: 0,
            model: [0; 128],
            gpu: [0; 128],
            os: [0; 128],
            frames: [Default::default(); 35],
        };
        for (i, m) in b.frames.iter_mut().enumerate() {
            let n = if i < WARMUP { 100 } else { 35 - i };
            m.cpu_ms = n as f64;
            m.gpu_ms = (2 * n) as f64;
            m.allocated = n as u64 * 3 * 1048576;
        }
        assert_eq!(summarize(&b), [15.5, 29., 31., 58., 46.5, 87.]);
    }

    #[test]
    fn lightweight_comparison_pairs_the_same_view_and_output_size() {
        let views: Vec<_> = suite(true).collect();
        assert_eq!(views.len(), 12);
        for pair in views.chunks_exact(2) {
            let [normal, light] = [pair[0], pair[1]];
            assert_eq!(
                (normal.width, normal.height, normal.shrimp),
                (light.width, light.height, light.shrimp)
            );
            assert!(normal.ssao && light.ssao);
            assert!(!normal.lightweight && light.lightweight);
            assert_eq!((normal.samples, light.samples), (4, 2));
            assert!(light.name().contains("2x-85pct"));
        }
    }

    #[test]
    fn comparisons_require_all_matching_conditions_and_finite_values() {
        let mut csv = format!("{HEADER}\n");
        for case in cases() {
            csv.push_str(&format!("{},1,2,3,4,5,6\n", case.name()));
        }
        assert_eq!(rows(&csv).unwrap().len(), 12);
        assert!(rows(&csv.replacen("tank", "shrimp", 1)).is_err());
        assert!(rows(&csv.replacen(",2,", ",NaN,", 1)).is_err());
        assert!(rows(&csv[..csv.len() - 4]).is_err());
    }
}
