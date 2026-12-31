//! Read saved traces without stepping the current version of the simulation.
use std::{
    ffi::{CString, c_char},
    fs,
    io::{self, Error},
    path::{Path, PathBuf},
    process::ExitCode,
};

unsafe extern "C" {
    fn aqua_pixel_diff(a: *const c_char, b: *const c_char, pixels: *mut u64, peak: *mut u8)
    -> bool;
}
fn pixels(a: &Path, b: &Path) -> io::Result<(u64, u8)> {
    let a = CString::new(a.as_os_str().as_encoded_bytes())?;
    let b = CString::new(b.as_os_str().as_encoded_bytes())?;
    let (mut count, mut peak) = (0, 0);
    // Both path buffers and out parameters live for the synchronous decode.
    if unsafe { aqua_pixel_diff(a.as_ptr(), b.as_ptr(), &mut count, &mut peak) } {
        Ok((count, peak))
    } else {
        Err(Error::other(format!("PNG を比較できません {b:?}")))
    }
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn read(base: &Path, file: &str) -> io::Result<String> {
    let path = base.join(file);
    fs::read_to_string(&path).map_err(|e| Error::other(format!("{} {e}", path.display())))
}
fn scenes(root: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for item in fs::read_dir(root)? {
        let item = item?;
        if !item.file_type()?.is_dir() {
            continue;
        }
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| Error::other("invalid scene name"))?;
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err(Error::other(name));
        }
        names.push(name);
    }
    if names.is_empty() {
        return Err(Error::other("観察記録がありません"));
    }
    names.sort();
    names.sort_by_key(|s| {
        ["entry", "walk", "escape", "tracks", "head", "crossing"]
            .iter()
            .position(|&n| n == s)
            .unwrap_or(6)
    });
    Ok(names)
}

#[derive(Default)]
struct Times {
    cpu: Vec<f64>,
    gpu: Vec<f64>,
}
fn percentiles(data: &mut [f64]) -> String {
    data.sort_unstable_by(f64::total_cmp);
    let p = |q: usize| data[(data.len() * q).div_ceil(100) - 1];
    format!("{:.2} / {:.2}", p(50), p(95))
}
fn timing(dir: &Path, label: &str, app: &str, warm: usize, total: usize) -> io::Result<String> {
    let mut groups = [Times::default(), Times::default()];
    let fail = || Error::other(format!("不完全な計測記録 {}", dir.display()));
    let frames = read(dir, "frames.csv")?;
    let mut rows = frames.lines().skip(1);
    let mut heat = [false; 4];
    for i in 0..total {
        let fields: Vec<_> = rows.next().ok_or_else(fail)?.split(',').collect();
        let &[tick, w, cpu, gpu, temp, cache] = fields.as_slice() else {
            return Err(fail());
        };
        if tick != i.to_string() || w != if i < warm { "1" } else { "0" } {
            return Err(fail());
        }
        let t = temp.parse::<usize>().map_err(|_| fail())?;
        *heat.get_mut(t).ok_or_else(fail)? = true;
        if i < warm {
            continue;
        }
        let group = match cache {
            "0" => &mut groups[0],
            "1" => &mut groups[1],
            _ => return Err(fail()),
        };
        let ms = |s: &str| {
            s.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or_else(fail)
        };
        group.cpu.push(ms(cpu)?);
        group.gpu.push(ms(gpu)?);
    }
    if rows.next().is_some() {
        return Err(fail());
    }
    let heat = ["通常", "軽度", "高温", "危険"]
        .into_iter()
        .zip(heat)
        .filter_map(|(s, seen)| seen.then_some(s))
        .collect::<Vec<_>>()
        .join("・");
    let device = html(&read(dir, "device.txt")?);
    let mut out = String::new();
    for (i, mut g) in groups.into_iter().enumerate() {
        let n = g.cpu.len();
        if n == 0 {
            continue;
        }
        let road = match (app, i) {
            ("specimen", _) => "対象外",
            (_, 0) => "更新",
            _ => "再利用",
        };
        let cpu = percentiles(&mut g.cpu);
        let gpu = percentiles(&mut g.gpu);
        println!("  {label} {road} n={n} CPU {cpu} GPU {gpu} ms  {heat}");
        out += &format!(
            "<tr><td>{label}　{road}</td><td>{n}</td><td>{cpu}</td><td>{gpu}</td><td>{heat}</td></tr>"
        );
    }
    Ok(format!(
        "{out}<tr><td colspan=5><small>{device}</small></td></tr>"
    ))
}

fn first_change<'a>(a: &'a str, b: &'a str) -> Option<&'a str> {
    let mut a = a.lines();
    let mut b = b.lines();
    loop {
        let (x, y) = (a.next(), b.next());
        if x != y {
            return y.or(x)?.split(',').next();
        }
        x?;
    }
}

// Repeated M2 captures varied by up to 193 pixels and 12 channel levels
// across repeated captures. Keep raw results visible even below these gates.
fn review_image(count: u64, peak: u8, strict: bool) -> bool {
    (strict && count > 0) || count > 256 || peak > 16
}

#[derive(Default)]
struct Report {
    strict: bool,
    flagged: usize,
    shots: usize,
    changed: usize,
    behavior: usize,
    body: String,
}

impl Report {
    fn traces(
        &mut self,
        name: &str,
        dir: &Path,
        old: Option<&Path>,
        source: &str,
        total: usize,
    ) -> io::Result<String> {
        let mut out = String::new();
        let mut diff = false;
        if let Some(old) = old {
            if read(old, "input.scene")? != source {
                return Err(Error::other(format!("{name} の入力が異なります")));
            }
            if read(old, "device.txt")? != read(dir, "device.txt")? {
                out += "<b>描画環境が異なります</b>"
            }
        }
        let present = dir.join("render.txt").try_exists()?;
        if present != dir.join("effects.csv").try_exists()? {
            return Err(Error::other(format!("{name} の描画条件が不完全です")));
        }
        if present {
            let settings = read(dir, "render.txt")?;
            let mut verdict = "";
            if let Some(old) = old {
                if !old.join("render.txt").try_exists()? {
                    verdict = "（比較元は未記録）";
                } else if read(old, "render.txt")? != settings {
                    verdict = " <b>起動条件に差あり</b>";
                    diff = true;
                }
            }
            out += &format!(
                "<details><summary>描画条件{verdict}</summary><pre>{}</pre></details>",
                html(&settings)
            );
        } else {
            out += " 描画条件は未記録 ";
        }
        for (kind, label) in [
            ("effects", "描画効果"),
            ("selection", "個体"),
            ("camera", "カメラ"),
            ("animals", "生物"),
            ("pose", "転送姿勢"),
            ("contact", "接触"),
        ] {
            let file = format!("{kind}.csv");
            if kind == "effects" && !present {
                continue;
            }
            if kind == "animals" && !dir.join(&file).try_exists()? {
                out += " 生物記録なし ";
                continue;
            }
            let current = read(dir, &file)?;
            if current
                .lines()
                .last()
                .and_then(|l| l.split(',').next()?.parse::<usize>().ok())
                != Some(total - 1)
            {
                return Err(Error::other(format!("{name}/{file} の末尾が不完全です")));
            }
            let mut status = String::new();
            if let Some(old) = old {
                if matches!(kind, "animals" | "effects") && !old.join(&file).try_exists()? {
                    status = " 比較元に記録なし".into();
                } else if let Some(tick) = first_change(&read(old, &file)?, &current) {
                    status = format!(" <b>差あり #{}</b>", html(tick));
                    println!("  {label} 最初の差 #{tick}");
                    diff = true;
                } else {
                    status = " 一致".into();
                }
            }
            out += &format!("<a href='{name}/{file}'>{label}{status}</a>");
        }
        self.behavior += usize::from(diff);
        Ok(out)
    }

    fn scene(&mut self, name: &str, root: &Path, base: Option<&Path>) -> io::Result<()> {
        let dir = root.join(name);
        let old = base.map(|d| d.join(name));
        let source = read(&dir, "input.scene")?;
        let header = source
            .lines()
            .map(|l| l.split('#').next().unwrap().trim())
            .find(|l| !l.is_empty())
            .unwrap_or_default();
        let fields: Vec<_> = header.split_whitespace().collect();
        let &[app, view, start, w, n] = fields.as_slice() else {
            return Err(Error::other("invalid scene"));
        };
        let warm = w.parse::<usize>().map_err(Error::other)?;
        let count = n.parse::<usize>().map_err(Error::other)?;
        if warm > 3600 || !(1..=3600).contains(&count) {
            return Err(Error::other("invalid frame count"));
        }
        let total = warm + count;
        let (app, view, start) = (html(app), html(view), html(start));
        let title = match name {
            "details" => "間接光と生物への照り返し",
            "entry" => "初期視点",
            "walk" => "水辺を歩く・追う・戻る",
            "escape" => "波紋と逃避",
            "tracks" => "砂底の足跡",
            "head" => "アノマロカリスの接写",
            "crossing" => "三葉虫の小石越え",
            _ => name,
        };
        println!("{name}  助走 {warm} f");
        let mut out = format!(
            "<section id='{name}'><small>{app}　/　{name}</small><h2>{title}</h2><details><summary>視点 {view}　開始 {start}　助走 {warm} f　計測 {count} f　入力を見る</summary><pre>{}</pre></details>",
            html(&source)
        );
        out += &self.traces(name, &dir, old.as_deref(), &source, total)?;
        out += "<div class=scroll><table><tr><th>路面</th><th>枚数</th><th>CPU 中央 / p95</th><th>GPU 中央 / p95</th><th>熱状態</th></tr>";
        if let Some(ref old) = old {
            out += &timing(old, "前", &app, warm, total)?
        }
        out += &timing(
            &dir,
            if old.is_some() { "後" } else { "記録" },
            &app,
            warm,
            total,
        )?;
        out += &format!(
            "</table></div><p><a href='{name}/frames.csv'>フレーム別の計測値</a></p><div class=grid>"
        );
        let selection = read(&dir, "selection.csv")?;
        let contact = read(&dir, "contact.csv")?;
        let camera = read(&dir, "camera.csv")?;
        let effects = if dir.join("effects.csv").try_exists()? {
            Some(read(&dir, "effects.csv")?)
        } else {
            None
        };
        let mut marks = 0;
        for line in source.lines() {
            let mut fields = line.split('#').next().unwrap().split_whitespace();
            let tick = fields.next();
            if fields.next() != Some("mark") {
                continue;
            }
            let i = tick.unwrap().parse::<usize>().map_err(Error::other)?;
            let png = format!("{name}/{i:04}.png");
            let path = root.join(&png);
            if !path.is_file() {
                return Err(Error::other(png));
            }
            let mut caption = format!("<a href='{png}'>#{i:04}　原寸</a>");
            out += &format!("<figure><div class=photo><img src='{png}' alt='{title} {i}'>");
            if let Some(base) = base {
                let (count, peak) = pixels(&base.join(&png), &path)?;
                self.changed += usize::from(count > 0);
                let review = review_image(count, peak, self.strict);
                self.flagged += usize::from(review);
                let url = file_url(&base.join(&png));
                out += &format!(
                    r#"<img class=old src="{url}" alt="変更前"><i></i><input type=range aria-label="前後の境界" oninput="this.previousElementSibling.style.left=this.value+'%';this.parentNode.querySelector('.old').style.clipPath='inset(0 '+(100-this.value)+'% 0 0)'">"#
                );
                caption += &format!("<a href='{url}'>前</a>");
                if count > 0 {
                    println!("  #{i} {count} px peak {peak}");
                    caption += if review {
                        "<b>要確認</b>　"
                    } else {
                        "微差　"
                    };
                    caption += &format!("{count} px　最大差 {peak}");
                } else {
                    caption += "全画素一致"
                }
            }
            if let Some(log) = &effects {
                caption += &format!("<br><small>{}</small>", effect_caption(log, i)?);
            }
            let state = caption_at(&selection, &contact, &camera, i)?;
            out += &format!("</div><figcaption>{caption}<br>{state}</figcaption></figure>");
            marks += 1;
        }
        if marks == 0 {
            return Err(Error::other("no marks"));
        }
        self.shots += marks;
        self.body += &out;
        self.body += "</div></section>";
        Ok(())
    }
}

fn effect_caption(log: &str, tick: usize) -> io::Result<String> {
    let mut lines = log.lines();
    let header = lines.next().unwrap_or_default().split(',');
    let mut values = lines.nth(tick).unwrap_or_default().split(',');
    if values.next() != Some(tick.to_string().as_str()) {
        return Err(Error::other("missing effect frame"));
    }
    let mut text = Vec::new();
    for field in header.skip(1) {
        let v = values
            .next()
            .ok_or_else(|| Error::other("missing effect column"))?;
        let name = match field {
            "grain" => "粒子",
            "spill" => "にじみ",
            "adaptation" => "明暗順応",
            "focus_drift" => "ピント変動",
            "dof" => "被写界深度",
            "maps" => "静物の光",
            "probes" => "照り返し",
            "micro" => "凹凸",
            "light" => {
                text.push(format!("照明 {}", html(v)));
                continue;
            }
            "ivory" => {
                text.push(if v == "1" { "白背景" } else { "暗背景" }.into());
                continue;
            }
            "probes_requested" if v == "0" => {
                text.push("L 切".into());
                continue;
            }
            _ => continue,
        };
        if v == "0" {
            text.push(format!("{name} 切"));
        }
    }
    Ok(if text.is_empty() {
        "全効果 入".into()
    } else {
        text.join("　")
    })
}

fn caption_at(selection: &str, contact: &str, camera: &str, i: usize) -> io::Result<String> {
    fn row(csv: &str, i: usize) -> io::Result<Vec<&str>> {
        let fields: Vec<_> = csv.lines().nth(i + 1).unwrap_or("").split(',').collect();
        if fields[0] != i.to_string() {
            return Err(Error::other("missing frame"));
        }
        Ok(fields)
    }
    let selection = row(selection, i)?;
    let contact = row(contact, i)?;
    let camera = row(camera, i)?;
    let [_, mode, subject] = selection.as_slice() else {
        return Err(Error::other("invalid selection"));
    };
    let [_, _, _, _, steps, escaping, prints, ..] = contact.as_slice() else {
        return Err(Error::other("invalid contact"));
    };
    let time = camera
        .get(1)
        .and_then(|v| v.parse::<f32>().ok())
        .ok_or_else(|| Error::other("invalid time"))?;
    let mut info = format!("{time:.2} s　{mode}　{subject}");
    if *steps != "0" {
        info += &format!("　足波 {steps}")
    }
    let mask = escaping.parse::<u32>().map_err(Error::other)?;
    for bit in 0..32 {
        if mask & (1 << bit) != 0 {
            info += &format!("　逃避 #{}", bit + 1)
        }
    }
    if subject.starts_with("crawler-") {
        info += &format!("　足跡の記録 {prints} 点（全体）")
    }
    Ok(html(&info))
}

fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/.-_".contains(&b) {
            url.push(b as char)
        } else {
            url += &format!("%{b:02X}")
        }
    }
    url
}
fn generate(root: &Path, base: Option<&Path>, strict: bool) -> io::Result<bool> {
    let names = scenes(root)?;
    let mut page = include_str!("report.html").to_owned();
    let version = |p: &Path| read(p, "revision.txt").map(|s| html(s.trim()));
    if let Some(old) = base {
        if scenes(old)? != names {
            return Err(Error::other("シーンの組み合わせが異なります"));
        }
        page += &format!(
            "<p>左　{}<br>右　{}<br>画像を左右にドラッグして比較できます。</p>",
            version(old)?,
            version(root)?
        );
    } else {
        page += &format!("<p>{}</p>", version(root)?)
    }
    let mut report = Report {
        strict,
        ..Report::default()
    };
    let mut nav = String::new();
    for name in &names {
        report.scene(name, root, base)?;
        nav += &format!("<a href='#{name}'>{name}</a>");
    }
    page += &format!("{} シーン　{} 枚", names.len(), report.shots);
    if base.is_some() {
        let summary = format!(
            "描画条件・挙動差 {} シーン　画像差 {} / {} 枚　うち要確認 {} 枚",
            report.behavior, report.changed, report.shots, report.flagged
        );
        println!("{summary}");
        page += &format!("　{summary}");
        page += if strict {
            "<br>厳密比較。1画素から要確認。"
        } else {
            "<br>画像差が256画素以内かつ最大差16以内のものを微差として表示。"
        };
    }
    page += &format!(
        "<br>単位は ms。計測値は助走を除外。差の番号は最初に変化したフレーム。<nav>{nav}</nav>"
    );
    page += &report.body;
    page += "</body></html>";
    let path = root.join(if base.is_some() {
        "compare.html"
    } else {
        "index.html"
    });
    fs::write(&path, page)?;
    println!("{}", path.display());
    Ok(report.behavior != 0 || report.flagged != 0)
}
pub fn run() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(2).map(PathBuf::from).collect();
    let result = match args.as_slice() {
        [dir] => generate(dir, None, false),
        [dir, base] => base
            .canonicalize()
            .and_then(|p| generate(dir, Some(&p), false)),
        [dir, base, option] if option == Path::new("--strict") => base
            .canonicalize()
            .and_then(|p| generate(dir, Some(&p), true)),
        _ => Err(Error::other("--report DIR [BEFORE]")),
    };
    match result {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_the_effective_switch_and_the_remembered_choice() {
        let log = "tick,probes,probes_requested\n0,0,1\n1,0,0\n2,1,1\n";
        assert_eq!(effect_caption(log, 0).unwrap(), "照り返し 切");
        assert_eq!(effect_caption(log, 1).unwrap(), "照り返し 切　L 切");
        assert_eq!(effect_caption(log, 2).unwrap(), "全効果 入");
        assert!(effect_caption(log, 3).is_err());
    }
    #[test]
    fn detects_changes_and_truncated_traces() {
        let a = "tick,id\n0,1\n1,1\n";
        assert_eq!(first_change(a, a), None);
        assert_eq!(first_change(a, "tick,id\n0,1\n1,2\n"), Some("1"));
        assert_eq!(first_change(a, "tick,id\n0,1\n"), Some("1"));
    }
    #[test]
    fn small_deltas_are_still_reportable_in_strict_mode() {
        assert!(!review_image(0, 0, true));
        assert!(review_image(1, 1, true));
        assert!(!review_image(256, 16, false));
        assert!(review_image(257, 1, false));
        assert!(review_image(1, 17, false));
    }
    #[test]
    fn nearest_rank_preserves_spikes() {
        let mut data: Vec<_> = (1..=20).rev().map(f64::from).collect();
        assert_eq!(percentiles(&mut data), "10.00 / 19.00");
        assert_eq!(percentiles(&mut [2.]), "2.00 / 2.00");
    }
}
