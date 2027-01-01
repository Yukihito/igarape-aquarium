//! A short, deterministic input tape. Tick 0 renders the initial state.
//! Ticks 1.. advance by 1/60 s, including every unmeasured warmup frame.
mod conditions;
use super::{Command, Frame, Subject, life};
pub use conditions::arguments;
use std::{
    ffi::{CString, c_char},
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub struct Input(pub Command, pub [f32; 3]);

#[derive(Default)]
struct Tick {
    inputs: Vec<Input>,
    mark: bool,
}

pub struct Tape {
    pub view: u32,
    pub time: Option<f64>,
    warmup: usize,
    ticks: Vec<Tick>,
}

fn number(s: &str) -> Option<f32> {
    s.parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() <= 10000.)
}

impl Tape {
    pub(super) fn apply(&self, i: usize, state: &mut Subject, aspect: f32) {
        state.apply_inputs(&self.ticks[i].inputs, aspect);
    }
    pub fn parse(source: &str) -> Result<Tape, String> {
        let mut lines = source.lines().enumerate().filter_map(|(i, line)| {
            let words: Vec<_> = line.split('#').next()?.split_whitespace().collect();
            (!words.is_empty()).then_some((i + 1, words))
        });
        let help = format!("先頭行は {} VIEW TIME WARMUP FRAMES", Subject::APP);
        let (_, header) = lines.next().ok_or(&help)?;
        let &[app, view, start, warmup, count] = header.as_slice() else {
            return Err(help);
        };
        let view = view.parse::<u32>().map_err(|_| &help)?;
        let time = if start == "-" {
            None
        } else {
            Some(
                start
                    .parse::<f64>()
                    .ok()
                    .filter(|s| (0.0..=86400.).contains(s))
                    .ok_or(&help)?,
            )
        };
        let warmup = warmup.parse::<usize>().map_err(|_| &help)?;
        let count = count.parse::<usize>().map_err(|_| &help)?;
        if app != Subject::APP
            || !Subject::valid_start(view, time)
            || warmup > 3600
            || !(1..=3600).contains(&count)
        {
            return Err(help);
        }
        let mut ticks: Vec<Tick> = (0..warmup + count).map(|_| Tick::default()).collect();
        let mut previous = 0;
        for (line, words) in lines {
            let invalid = || format!("観察シーンの {line} 行目を確認してください");
            let index = words[0]
                .parse::<usize>()
                .ok()
                .filter(|&n| n >= previous && n < ticks.len())
                .ok_or_else(invalid)?;
            previous = index;
            let tick = &mut ticks[index];
            if words[1..] == ["mark"] && !tick.mark {
                tick.mark = true;
                continue;
            }
            let &[name, ref args @ ..] = &words[1..] else {
                return Err(invalid());
            };
            let &(id, arity) = Subject::command(name).as_ref().ok_or_else(invalid)?;
            if args.len() != arity {
                return Err(invalid());
            }
            let mut v = [0.; 3];
            for (slot, arg) in v.iter_mut().zip(args) {
                *slot = number(arg).ok_or_else(invalid)?;
            }
            match name {
                "keys" if v[0].fract() != 0. || !(0. ..=15.).contains(&v[0]) => {
                    return Err(invalid());
                }
                "species" if v[0].fract() != 0. || !(0. ..=2.).contains(&v[0]) => {
                    return Err(invalid());
                }
                "triggers" if v.iter().any(|x| !(0. ..=1.).contains(x)) => return Err(invalid()),
                "stick" | "aim" | "tap" if v.iter().any(|x| x.abs() > 1.) => return Err(invalid()),
                _ => {}
            }
            tick.inputs.push(Input(id, v));
        }
        if !ticks.iter().any(|t| t.mark) {
            return Err("撮影するフレームに mark が必要です".into());
        }
        Ok(Tape {
            view,
            time,
            warmup,
            ticks,
        })
    }
}

pub struct Recorder {
    pub tape: Tape,
    pub directory: CString,
    paths: Vec<CString>,
    conditions: conditions::Conditions,
    effects: BufWriter<File>,
    metrics: BufWriter<File>,
    camera: BufWriter<File>,
    animals: BufWriter<File>,
    pose: BufWriter<File>,
    contact: BufWriter<File>,
    selection: BufWriter<File>,
}

impl Recorder {
    pub fn open(source: &Path, dir: &Path) -> Result<Self, String> {
        let source = fs::read_to_string(source).map_err(|e| e.to_string())?;
        let tape = Tape::parse(&source)?;
        Self::create(tape, &source, dir).map_err(|e| format!("{}: {e}", dir.display()))
    }
    fn create(tape: Tape, source: &str, dir: &Path) -> io::Result<Self> {
        let path = |p: PathBuf| {
            CString::new(p.to_str().ok_or(io::ErrorKind::InvalidInput)?).map_err(io::Error::other)
        };
        let directory = path(dir.to_owned())?;
        fs::create_dir(dir)?;
        fs::write(dir.join("input.scene"), source)?;
        let paths = tape
            .ticks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if t.mark {
                    path(dir.join(format!("{i:04}.png")))
                } else {
                    Ok(CString::default())
                }
            })
            .collect::<io::Result<_>>()?;
        let log = |name: &str, header: &str| -> io::Result<_> {
            let mut f = BufWriter::new(File::create_new(dir.join(name))?);
            writeln!(f, "tick,{header}")?;
            Ok(f)
        };
        Ok(Self {
            tape,
            directory,
            paths,
            conditions: conditions::Conditions::new(dir, source),
            effects: log("effects.csv", Subject::EFFECTS)?,
            metrics: log("frames.csv", "warmup,cpu_ms,gpu_ms,thermal,road_reused")?,
            camera: log(
                "camera.csv",
                "time,x,y,z,forward_x,forward_y,forward_z,frame",
            )?,
            selection: log("selection.csv", "mode,subject")?,
            animals: log(
                "animals.csv",
                "subject,state,x,y,z,forward_x,forward_y,forward_z,feeding",
            )?,
            pose: log(
                "pose.csv",
                "id,x,y,z,attitude_x,attitude_y,attitude_z,pose,rig",
            )?,
            contact: log(
                "contact.csv",
                "tap_time,tap_x,tap_z,steps,escaping,prints,waves,tracks,feet",
            )?,
        })
    }
    #[allow(dead_code)] // Only the shore viewer archives an external light map.
    pub fn folder(&self) -> &Path {
        &self.conditions.directory
    }
    pub fn finish(&mut self) -> Result<(), String> {
        for out in [
            &mut self.effects,
            &mut self.metrics,
            &mut self.camera,
            &mut self.selection,
            &mut self.animals,
            &mut self.pose,
            &mut self.contact,
        ] {
            out.flush().map_err(|e| e.to_string())?;
        }
        self.conditions.finish()
    }
}

// A compact change detector over explicit f32 lanes. No padding or addresses.
fn fingerprint(values: impl IntoIterator<Item = [f32; 4]>) -> u64 {
    values
        .into_iter()
        .flatten()
        .fold(0xcbf29ce484222325, |hash, x| {
            (hash ^ u64::from(x.to_bits())).wrapping_mul(0x100000001b3)
        })
}
// Sampled world state, independent of palette order and shader conventions.
// Use the same one-based names as selection.csv, including on a paused tick.
pub(super) fn body_id(i: usize) -> (&'static str, usize) {
    if i < life::SWIMMERS {
        ("swimmer", i + 1)
    } else {
        ("crawler", i + 1 - life::SWIMMERS)
    }
}

fn animals(
    out: &mut impl Write,
    tick: u32,
    poses: &life::Poses,
    sampled: std::ops::Range<usize>,
) -> io::Result<()> {
    use igarape::math::V;
    for i in 0..life::COUNT {
        let (species, id) = body_id(i);
        if !sampled.contains(&i) {
            writeln!(out, "{tick},{species}-{id},unsampled,,,,,,,")?;
            continue;
        }
        let body = poses.body(i);
        let V(x, y, z) = body.center;
        let V(a, b, c) = body.forward;
        writeln!(
            out,
            "{tick},{species}-{id},present,{x},{y},{z},{a},{b},{c},"
        )?;
    }
    for (i, prey) in poses.pikaia.iter().enumerate() {
        let id = i + 1;
        if !sampled.contains(&i) {
            writeln!(out, "{tick},pikaia-{id},unsampled,,,,,,,")?;
            continue;
        }
        let Some(p) = prey else {
            writeln!(out, "{tick},pikaia-{id},absent,,,,,,,")?;
            continue;
        };
        let V(x, y, z) = p.center;
        let V(a, b, c) = p.forward;
        if let Some(progress) = p.feeding {
            writeln!(
                out,
                "{tick},pikaia-{id},held,{x},{y},{z},{a},{b},{c},{progress}"
            )?;
        } else {
            writeln!(out, "{tick},pikaia-{id},swimming,{x},{y},{z},{a},{b},{c},")?;
        }
    }
    Ok(())
}

pub struct Trace<'a> {
    pub mode: &'static str,
    pub subject: String,
    pub poses: &'a life::Poses,
    // Only include the active rig on the specimen stand. Other entries
    // can retain poses from a previously selected species.
    pub sampled: std::ops::Range<usize>,
    pub waves: super::abi::Waves,
    pub tracks: &'a [super::abi::Imprint],
    pub tap: Option<[f32; 4]>,
    pub escaping: u32,
}

impl Recorder {
    fn write(&mut self, i: u32, f: &Frame, t: Trace<'_>) -> io::Result<()> {
        let [x, y, z, time] = f.eye_time;
        let [a, b, c, _] = f.forward;
        let camera = fingerprint([
            f.eye_time,
            f.right_aspect,
            f.up_tan,
            f.forward,
            f.light,
            f.light_right,
            f.light_up,
            f.focus,
        ]);
        writeln!(
            self.camera,
            "{i},{time},{x},{y},{z},{a},{b},{c},{camera:016x}"
        )?;
        writeln!(self.selection, "{i},{},{}", t.mode, t.subject)?;

        animals(&mut self.animals, i, t.poses, t.sampled)?;
        // Retain the raw transfer fingerprints for same-device regressions.
        for (id, p) in t.poses.palette().enumerate() {
            let [x, y, z, _] = p.center;
            let [a, b, c, _] = p.attitude;
            let hash = fingerprint([p.center, p.attitude, p.breathing, p.pelvic, p.gaze]);
            let rig = if (life::SWIMMERS..life::COUNT).contains(&id) {
                let j = id - life::SWIMMERS;
                fingerprint(
                    t.poses.plates.frames[j]
                        .iter()
                        .chain(t.poses.plates.probes[j].iter().flatten())
                        .copied(),
                )
            } else {
                0
            };
            writeln!(
                self.pose,
                "{i},{id},{x},{y},{z},{a},{b},{c},{hash:016x},{rig:016x}"
            )?;
        }
        let waves = fingerprint(t.waves.splashes.into_iter().chain(t.waves.trains));
        let tracks = fingerprint(t.tracks.iter().flat_map(|p| [p.site, p.cut]));
        let feet = fingerprint(t.poses.feet.tips.into_iter().flatten());
        let tap = t
            .tap
            .map_or_else(|| ",,".to_owned(), |[x, z, t, _]| format!("{t},{x},{z}"));
        writeln!(
            self.contact,
            "{i},{tap},{},{},{},{waves:016x},{tracks:016x},{feet:016x}",
            t.waves.ring[0],
            t.escaping,
            t.tracks.len()
        )
    }
}

// Synchronous callbacks in native/capture.h. No borrow extends across a draw.
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_input(
    rec: *const Recorder,
    state: *mut Subject,
    i: u32,
    aspect: f32,
) -> *const c_char {
    let (rec, state) = unsafe { (&*rec, &mut *state) };
    if i as usize >= rec.paths.len() {
        return std::ptr::null();
    }
    rec.tape.apply(i as usize, state, aspect);
    rec.paths[i as usize].as_ptr()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn capture_sample(
    rec: *mut Recorder,
    state: *mut Subject,
    i: u32,
    f: *const Frame,
    cpu: f64,
    gpu: f64,
    thermal: i32,
    cached: bool,
) -> bool {
    // The usual path does both together. Pipelined replay records the
    // borrowed simulation trace now and writes the timings in FIFO order.
    unsafe { capture_trace(rec, state, i, f) && capture_metrics(rec, i, cpu, gpu, thermal, cached) }
}

#[cfg_attr(windows, unsafe(no_mangle))]
unsafe extern "C" fn capture_metrics(
    rec: *mut Recorder,
    i: u32,
    cpu: f64,
    gpu: f64,
    thermal: i32,
    cached: bool,
) -> bool {
    let rec = unsafe { &mut *rec };
    let warmup = usize::from((i as usize) < rec.tape.warmup);
    let line = writeln!(
        rec.metrics,
        "{i},{warmup},{cpu:.6},{gpu:.6},{thermal},{}",
        u8::from(cached)
    );
    if let Err(e) = line {
        eprintln!("{e}");
        return false;
    }
    true
}

#[cfg_attr(windows, unsafe(no_mangle))]
unsafe extern "C" fn capture_trace(
    rec: *mut Recorder,
    state: *mut Subject,
    i: u32,
    f: *const Frame,
) -> bool {
    let (rec, state, f) = unsafe { (&mut *rec, &mut *state, &*f) };
    if let Err(e) = (|| {
        write!(rec.effects, "{i}")?;
        state.write_effects(&mut rec.effects)?;
        rec.write(i, f, state.trace())
    })() {
        eprintln!("{e}");
        return false;
    }
    true
}

pub fn context(record: &mut Option<Recorder>) -> *mut std::ffi::c_void {
    record
        .as_mut()
        .map_or(std::ptr::null_mut(), |r| std::ptr::from_mut(r).cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encounter_log_distinguishes_origin_first_contact_and_absence() {
        use igarape::math::V;
        let mut poses = life::Poses::default();
        let at_origin = life::Pikaia {
            center: V::default(),
            forward: V(0., 0., 1.),
            feeding: None,
        };
        poses.pikaia = [
            Some(at_origin),
            None,
            Some(life::Pikaia {
                feeding: Some(0.),
                ..at_origin
            }),
        ];
        let mut out = Vec::new();
        animals(&mut out, 17, &poses, 0..life::COUNT).unwrap();
        let log = String::from_utf8(out).unwrap();
        assert_eq!(
            log.lines().skip(life::COUNT).collect::<Vec<_>>(),
            [
                "17,pikaia-1,swimming,0,0,0,0,0,1,",
                "17,pikaia-2,absent,,,,,,,",
                "17,pikaia-3,held,0,0,0,0,0,1,0",
            ]
        );
    }

    #[test]
    fn inactive_specimen_rigs_do_not_report_stale_animals() {
        let mut poses = life::Poses::default();
        life::Alarms::default().sample(&mut poses, 26.75);
        assert!(poses.pikaia[0].is_some());
        let mut out = Vec::new();
        animals(&mut out, 0, &poses, life::SWIMMERS..life::SWIMMERS + 1).unwrap();
        let rows = String::from_utf8(out).unwrap();
        assert!(rows.contains("0,pikaia-1,unsampled,"));
        assert!(rows.contains("0,crawler-1,present,"));
        assert_eq!(rows.matches(",present,").count(), 1);
    }

    #[test]
    fn invalid_tapes_do_not_start_rendering() {
        let parse = |lines: &str| Tape::parse(&format!("{} 1 0 1 2\n{lines}", Subject::APP));
        assert!(parse("0 mark # initial\n2 mark").is_ok());
        for bad in [
            "",
            "3 mark",
            "1 mark\n0 mark",
            "0 mark\n0 mark",
            "0 reset\n1 mark",
            "1 mark\n2 zoom NaN",
            "1 mark\n2 zoom NaN 0 0",
            "1 mark\n2 species 3",
            "0 keys 1.5\n1 mark",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
