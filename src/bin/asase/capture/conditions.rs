//! Only rendering switches are replayable. Never restore an arbitrary process
//! environment, path or command line from another machine's observation.
use super::{Recorder, Subject};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Conditions {
    pub directory: PathBuf,
    pub replay: Option<PathBuf>,
    pub record: String,
    switches: Vec<&'static str>,
}

fn switches() -> &'static [&'static str] {
    if cfg!(windows) && Subject::APP == "asase" {
        &[
            "PASS_TRACE",
            "DRAW_ALL",
            "LIVE_ROAD",
            "WATER_LAYERS",
            "GPU_STAGES",
            "FLIGHT_1",
            "FLIGHT_2",
            "FLIGHT_3",
            "FLIGHT_RESIZE",
            "FLIGHT_60",
            "DXR_REFIT",
            "DXR_BUILD",
            "REFLECT_1",
            "REFLECT_4",
            "REFRACT_FLAT",
            "REFRACT_1",
            "REFRACT_4",
            "TISSUE_FIN",
            "TISSUE_SKIN",
            "TISSUE_POINT",
            "TISSUE_4",
            "TISSUE_12",
            "TISSUE_BASE",
            "FOG_LOSS",
            "FOG_OPEN",
            "FOG_SUN",
            "FOG_4",
            "FOG_16",
            "FOG_BASE",
            "CAUST_OFF",
            "CAUST_FLAT",
            "CAUST_WIND",
            "CAUST_7",
            "CAUST_13",
            "CAUST_BASE",
            "GI_CTRL",
            "GI_COLOR",
            "GI_BLOCK",
            "GI_GREY",
            "GI_4",
            "GI_16",
            "PEN_MAP",
            "PEN_1",
            "PEN_4",
            "PEN_16",
            "ASYNC_BASE",
            "ASYNC_SERIAL",
            "ASYNC_WAVES",
            "GPU_CULL",
            "CHECK_CULL",
            "DXC_SHARED",
            "DXC_WAVE",
            "CULL_BATCH",
            "WORLD_ONLY",
            "CULL_CLOCK",
            "QUALITY_NORMAL",
            "QUALITY_HIGH",
            "MIRROR_1080",
            "MIRROR_1620",
            "MIRROR_2160",
            "MIRROR_CLIP",
            "MSAA_2",
            "MSAA_4",
            "MSAA_8",
            "SSAA_6K",
            "SSAA_8K",
            "SUN_2",
            "WATER_DXR",
            "WATERLINE",
            "SHORE_DXR",
            "SUN_4",
            "FILM_2",
            "FILM_4",
            "CLIP_CANOPY",
            "CLIP_RISE",
            "CLIP_BODY",
            "CLIP_BLADE",
            "CLIP_LEGS",
            "CLIP_LITTER",
            "CLIP_PLUME",
            "CLIP_GLINT",
            "CLIP_LEAF",
            "CLIP_FEELER",
            "CLIP_FIN",
            "CLIP_BANK",
            "CLIP_KERB",
        ]
    } else if cfg!(windows) {
        &[
            "PASS_TRACE",
            "MOUNT_4K",
            "TISSUE_FIN",
            "TISSUE_SKIN",
            "TISSUE_POINT",
            "TISSUE_4",
            "TISSUE_12",
            "TISSUE_BASE",
        ]
    } else {
        &["PASS_TRACE"]
    }
}

fn enabled(name: &str) -> bool {
    let value = std::env::var_os(format!("IGARAPE_{name}"));
    if name == "PASS_TRACE" {
        value.is_some_and(|s| s == "1")
    } else {
        value.is_some_and(|s| !s.is_empty())
    }
}

fn field<'a>(source: &'a str, key: &str) -> Result<&'a str, String> {
    source
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .ok_or_else(|| format!("missing {key} in render.txt"))
}

fn allowed(flags: &[&str]) -> Result<(), String> {
    for (i, flag) in flags.iter().enumerate() {
        if !Subject::FLAGS.contains(flag) || flags[..i].contains(flag) {
            return Err(format!("invalid observation option: {flag}"));
        }
    }
    if flags.contains(&"--bank-light") && flags.contains(&"--no-bounce") {
        return Err("--bank-light conflicts with --no-bounce".into());
    }
    Ok(())
}

fn read(dir: &Path, name: &str) -> Result<String, String> {
    fs::read_to_string(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))
}

fn compare(saved: &str, current: &str, name: &str) -> Result<(), String> {
    if saved == current {
        return Ok(());
    }
    let line = saved
        .lines()
        .zip(current.lines())
        .take_while(|(a, b)| a == b)
        .count();
    Err(format!(
        "{name} mismatch at line {}: expected {:?}, got {:?}",
        line + 1,
        saved.lines().nth(line),
        current.lines().nth(line)
    ))
}

fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

impl Conditions {
    pub(super) fn new(directory: &Path, source: &str) -> Self {
        let backend = if cfg!(windows) { "d3d12" } else { "metal" };
        let record = format!(
            "render=1\napp={}\nbackend={backend}\nstep=1/60\ninput={:016x}\n",
            Subject::APP,
            digest(source.as_bytes())
        );
        Self {
            directory: directory.to_owned(),
            replay: None,
            record,
            switches: vec![],
        }
    }
    pub(super) fn finish(&self) -> Result<(), String> {
        let device = read(&self.directory, "device.txt")?;
        let mut hardware = device.trim().split(" / ");
        let size = hardware.next().unwrap_or_default();
        let msaa = hardware.next().ok_or("missing samples")?;
        let mirror = hardware.next().ok_or("missing mirror samples")?;
        let record = format!("{}target={size} / {msaa} / {mirror}\n", self.record);
        if let Some(old) = &self.replay {
            compare(&read(old, "render.txt")?, &record, "render.txt")?;
            compare(
                &read(old, "effects.csv")?,
                &read(&self.directory, "effects.csv")?,
                "effects.csv",
            )?;
        }
        fs::write(self.directory.join("render.txt"), record).map_err(|e| e.to_string())
    }
}

impl Recorder {
    pub fn asset(&mut self, name: &str, bytes: &[u8]) {
        let id = if bytes.is_empty() {
            "off".to_string()
        } else {
            format!("{:016x}", digest(bytes))
        };
        self.conditions.record.push_str(&format!("{name}={id}\n"));
    }

    pub fn check_inputs(&self) -> Result<(), String> {
        if let Some(old) = &self.conditions.replay {
            let record = read(old, "render.txt")?;
            let (inputs, _) = record.rsplit_once("target=").ok_or("invalid render.txt")?;
            compare(inputs, &self.conditions.record, "render.txt")?;
        }
        Ok(())
    }
}

// Replay masks only the small list of diagnostic switches used for this app.
// The caller's process environment and the interactive window are untouched.
macro_rules! option {
    ($symbol:ident, $name:literal) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $symbol(rec: *const Recorder) -> bool {
            // Native replay owns a live capture context for the whole call.
            unsafe { &*rec }.conditions.switches.contains(&$name)
        }
    };
}
option!(capture_pass_trace, "PASS_TRACE");
#[cfg(windows)]
option!(capture_draw_all, "DRAW_ALL");
#[cfg(windows)]
option!(capture_live_road, "LIVE_ROAD");
#[cfg(windows)]
option!(capture_water_layers, "WATER_LAYERS");
#[cfg(windows)]
option!(capture_gpu_stages, "GPU_STAGES");
#[cfg(windows)]
option!(capture_flight_resize, "FLIGHT_RESIZE");
#[cfg(windows)]
option!(capture_flight_paced, "FLIGHT_60");

const QUEUES: [&str; 3] = ["ASYNC_BASE", "ASYNC_SERIAL", "ASYNC_WAVES"];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_queue_mode(rec: *const Recorder) -> u32 {
    let flags = &unsafe { &*rec }.conditions.switches;
    QUEUES
        .iter()
        .position(|key| flags.contains(key))
        .map_or(0, |i| i as u32 + 1)
}

const FLIGHTS: [&str; 3] = ["FLIGHT_1", "FLIGHT_2", "FLIGHT_3"];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_flight_depth(rec: *const Recorder) -> u32 {
    let flags = &unsafe { &*rec }.conditions.switches;
    FLIGHTS
        .iter()
        .position(|key| flags.contains(key))
        .map_or(0, |i| i as u32 + 1)
}

#[cfg(windows)]
option!(capture_gpu_cull, "GPU_CULL");
#[cfg(windows)]
option!(capture_check_cull, "CHECK_CULL");
#[cfg(windows)]
option!(capture_cull_batch, "CULL_BATCH");

#[cfg(windows)]
const PRIMARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/primary.dxil"));

#[cfg(windows)]
option!(capture_ray_refit, "DXR_REFIT");

#[cfg(windows)]
// Rays per lobe and flags matching indirect.hlsl. CTRL still updates
// geometry and runs the DXC receiver programs, with both terms disabled.
const INDIRECT: [(&str, u32, i32); 6] = [
    ("GI_CTRL", 0, 0),
    ("GI_COLOR", 16, 1),
    ("GI_BLOCK", 16, 2),
    ("GI_GREY", 16, 7),
    ("GI_4", 4, 3),
    ("GI_16", 16, 3),
];
#[cfg(windows)]
const GI_PROGRAMS: [(&str, &[u8]); 6] = [
    (
        "gi_receiver_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_receiver.dxil")),
    ),
    (
        "gi_indirect_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_indirect.dxil")),
    ),
    (
        "gi_live_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_live.dxil")),
    ),
    (
        "gi_creature_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_creature.dxil")),
    ),
    (
        "gi_shell_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_shell.dxil")),
    ),
    (
        "gi_surface_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/gi_surface.dxil")),
    ),
];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_scatter_mode(rec: *const Recorder) -> u32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    // Match the SCATTER_MODE specializations in lens.hlsl.
    [
        "FOG_LOSS", "FOG_OPEN", "FOG_SUN", "FOG_4", "FOG_16", "FOG_BASE",
    ]
    .iter()
    .position(|name| keys.contains(name))
    .map_or(0, |index| index as u32 + 1)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_caustic_mode(rec: *const Recorder) -> u32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    // Match the CAUSTIC_MODE specializations in ripples.hlsl.
    [
        "CAUST_OFF",
        "CAUST_FLAT",
        "CAUST_WIND",
        "CAUST_7",
        "CAUST_13",
        "CAUST_BASE",
    ]
    .iter()
    .position(|name| keys.contains(name))
    .map_or(0, |index| index as u32 + 1)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_indirect(rec: *const Recorder, rays: *mut u32) -> i32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    if let Some(&(_, count, flags)) = INDIRECT.iter().find(|(k, _, _)| keys.contains(k)) {
        unsafe { *rays = count };
        flags
    } else {
        -1
    }
}

#[cfg(windows)]
const PENUMBRA: [(&str, u32); 4] = [("PEN_MAP", 0), ("PEN_1", 1), ("PEN_4", 4), ("PEN_16", 16)];

#[cfg(windows)]
const ROAD_PROGRAMS: [(&str, &[u8]); 3] = [
    (
        "receiver_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/receiver.dxil")),
    ),
    (
        "penumbra_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/penumbra.dxil")),
    ),
    (
        "live_dxil",
        include_bytes!(concat!(env!("OUT_DIR"), "/live.dxil")),
    ),
];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_sun_rays(rec: *const Recorder) -> i32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    PENUMBRA
        .iter()
        .find(|(k, _)| keys.contains(k))
        .map_or(-1, |s| s.1 as i32)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_road_shader(gi: bool, i: u32, size: *mut usize) -> *const u8 {
    let programs = if gi {
        &GI_PROGRAMS[..]
    } else {
        &ROAD_PROGRAMS[..]
    };
    let bytes = programs.get(i as usize).map_or(&[][..], |s| s.1);
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

// Release shaders are built offline from the shared street materials.
// They are independent of any optional experiment supplied to build.rs.
#[cfg(windows)]
const BED_PS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shore/dxr/underwater.dxil"
));
#[cfg(windows)]
const WATERLINE_BED_PS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shore/dxr/underwater-v2.dxil"
));
#[cfg(windows)]
const LEGACY_BED_PS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shore/dxr/underwater-v1.dxil"
));

// The raster projection and the refraction program must be replayed as a pair.
#[cfg(any(windows, test))]
fn bank_version(switches: &[&str]) -> u32 {
    if switches.contains(&"BANK_SURFACE") {
        6
    } else if switches.contains(&"BANK_MENISCUS") {
        5
    } else if switches.contains(&"BANK_WAVES") {
        4
    } else if switches.contains(&"BANK_CONTACT") {
        3
    } else if switches.contains(&"WATERLINE") {
        2
    } else {
        1
    }
}

#[cfg(windows)]
fn bed_pixel_shader(version: u32, solar_disc: bool) -> &'static [u8] {
    match version {
        1 => LEGACY_BED_PS,
        2 => WATERLINE_BED_PS,
        3 => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/underwater-v3.dxil"
        )),
        4 => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/underwater-v4.dxil"
        )),
        _ if !solar_disc => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/underwater-v5.dxil"
        )),
        _ => BED_PS,
    }
}

#[cfg(windows)]
const BED_VS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shore/dxr/fullscreen.dxil"
));

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_bed_shader(
    vertex: bool,
    version: u32,
    solar_disc: bool,
    size: *mut usize,
) -> *const u8 {
    let bytes = if vertex {
        BED_VS
    } else {
        bed_pixel_shader(version, solar_disc)
    };
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

#[cfg(windows)]
option!(capture_water_dxr, "WATER_DXR");
#[cfg(windows)]
option!(capture_solar_disc, "SOLAR_DISC");
#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_bank_version(rec: *const Recorder) -> u32 {
    // A null recorder is the interactive renderer, always on the current version.
    match unsafe { rec.as_ref() } {
        Some(rec) => bank_version(&rec.conditions.switches),
        None => 6,
    }
}
#[cfg(windows)]
option!(capture_shore_dxr, "SHORE_DXR");

#[cfg(windows)]
const SHORE_PS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shore/dxr/waterside.dxil"
));

#[cfg(windows)]
fn mirror_pixel_shader(version: u32) -> &'static [u8] {
    if version < 4 {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/waterside-v1.dxil"
        ))
    } else if version == 4 {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/waterside-v2.dxil"
        ))
    } else if version == 5 {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/shore/dxr/waterside-v3.dxil"
        ))
    } else {
        SHORE_PS
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_mirror_shader(version: u32, size: *mut usize) -> *const u8 {
    let bytes = mirror_pixel_shader(version);
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

#[cfg(windows)]
const REFRACTION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/refraction.dxil"));

#[cfg(windows)]
option!(capture_flat_surface, "REFRACT_FLAT");

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_refraction(rec: *const Recorder) -> bool {
    unsafe { &*rec }
        .conditions
        .switches
        .iter()
        .any(|s| s.starts_with("REFRACT_"))
}

#[cfg(windows)]
const REFLECTION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reflection.dxil"));
#[cfg(windows)]
const FULLSCREEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fullscreen.dxil"));

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_water_samples(rec: *const Recorder) -> u32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    if keys.contains(&"REFLECT_1") || keys.contains(&"REFRACT_1") || keys.contains(&"REFRACT_FLAT")
    {
        1
    } else if keys.contains(&"REFLECT_4") || keys.contains(&"REFRACT_4") {
        4
    } else {
        0
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_water_shader(
    vertex: bool,
    refract: bool,
    size: *mut usize,
) -> *const u8 {
    let bytes = if vertex {
        FULLSCREEN
    } else if refract {
        REFRACTION
    } else {
        REFLECTION
    };
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_ray_shader(rec: *const Recorder, size: *mut usize) -> *const u8 {
    let selected = &unsafe { &*rec }.conditions.switches;
    let bytes = if selected.iter().any(|k| k.starts_with("DXR_")) {
        PRIMARY
    } else {
        &[]
    };
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

#[cfg(windows)]
fn cull_shader(selected: &[&str]) -> &'static [u8] {
    if selected.contains(&"DXC_SHARED") {
        include_bytes!(concat!(env!("OUT_DIR"), "/shared.dxil"))
    } else if selected.contains(&"DXC_WAVE") {
        include_bytes!(concat!(env!("OUT_DIR"), "/wave.dxil"))
    } else {
        &[]
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_cull_shader(rec: *const Recorder, size: *mut usize) -> *const u8 {
    // Native caller owns both pointers. The embedded bytecode has static lifetime.
    let bytes = cull_shader(&unsafe { &*rec }.conditions.switches);
    unsafe { *size = bytes.len() };
    bytes.as_ptr()
}

#[cfg(windows)]
option!(capture_world_only, "WORLD_ONLY");
#[cfg(windows)]
option!(capture_cull_clock, "CULL_CLOCK");

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_mirror_height(rec: *const Recorder) -> u32 {
    // Observe and replay both use the recorded whitelist, never window settings.
    let switches = &unsafe { &*rec }.conditions.switches;
    for (flag, height) in MIRRORS {
        if switches.contains(&flag) {
            return height;
        }
    }
    0
}
#[cfg(windows)]
option!(capture_quality_normal, "QUALITY_NORMAL");
#[cfg(windows)]
option!(capture_quality_high, "QUALITY_HIGH");
#[cfg(windows)]
option!(capture_mirror_clip, "MIRROR_CLIP");

#[cfg(windows)]
option!(capture_rise_clip, "CLIP_RISE");

#[cfg(windows)]
option!(capture_mount_4k, "MOUNT_4K");

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_tissue_mode(rec: *const Recorder) -> u32 {
    let keys = &unsafe { &*rec }.conditions.switches;
    [
        "TISSUE_FIN",
        "TISSUE_SKIN",
        "TISSUE_POINT",
        "TISSUE_4",
        "TISSUE_12",
        "TISSUE_BASE",
    ]
    .iter()
    .position(|k| keys.contains(k))
    .map_or(0, |i| i as u32 + 1)
}

const SAMPLES: [(&str, u32); 3] = [("MSAA_2", 2), ("MSAA_4", 4), ("MSAA_8", 8)];
const CROPS: [&str; 12] = [
    "CLIP_LEAF",
    "CLIP_FEELER",
    "CLIP_FIN",
    "CLIP_GLINT",
    "CLIP_CANOPY",
    "CLIP_BODY",
    "CLIP_BLADE",
    "CLIP_LEGS",
    "CLIP_LITTER",
    "CLIP_PLUME",
    "CLIP_BANK",
    "CLIP_KERB",
];
const LIGHT: [(&str, bool, u32); 4] = [
    ("SUN_2", false, 2),
    ("SUN_4", false, 4),
    ("FILM_2", true, 2),
    ("FILM_4", true, 4),
];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_light_scale(rec: *const Recorder, film: bool) -> u32 {
    let switches = &unsafe { &*rec }.conditions.switches;
    LIGHT
        .iter()
        .find(|(key, is_film, _)| film == *is_film && switches.contains(key))
        .map_or(1, |s| s.2)
}
const SUPER: [(&str, u32); 2] = [("SSAA_6K", 3240), ("SSAA_8K", 4320)];

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_internal_height(rec: *const Recorder) -> u32 {
    let switches = &unsafe { &*rec }.conditions.switches;
    SUPER
        .iter()
        .find(|(key, _)| switches.contains(key))
        .map_or(0, |s| s.1)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_scene_samples(rec: *const Recorder) -> u32 {
    let switches = &unsafe { &*rec }.conditions.switches;
    SAMPLES
        .iter()
        .find(|(name, _)| switches.contains(name))
        .map_or(2, |s| s.1)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn capture_detail_clip(rec: *const Recorder, x: *mut u32, y: *mut u32) -> bool {
    let switches = &unsafe { &*rec }.conditions.switches;
    // 512 x 288 pixels in the 4K observation frame.
    for (name, (left, top)) in CROPS.into_iter().zip([
        (768, 496),
        (2192, 1216),
        (1536, 1232),
        (1192, 992),
        (1392, 216),
        (1064, 1816),
        (1576, 1560),
        (2056, 1056),
        (1304, 586),
        (768, 1248),
        (2260, 898),
        (1278, 1490),
    ]) {
        if switches.contains(&name) {
            unsafe {
                *x = left;
                *y = top;
            }
            return true;
        }
    }
    false
}

const MIRRORS: [(&str, u32); 3] = [
    ("MIRROR_1080", 1080),
    ("MIRROR_1620", 1620),
    ("MIRROR_2160", 2160),
];

// The first High recording only scaled reflections. Later captures added
// MSAA_4, then SUN_2. Replays must retain exactly the settings they saved.
fn quality_preset(
    selected: &mut Vec<&'static str>,
    replay: bool,
    dxr: bool,
    shore: bool,
) -> Result<usize, String> {
    let high = selected.contains(&"QUALITY_HIGH");
    let normal = selected.contains(&"QUALITY_NORMAL");
    if selected.contains(&"WATER_DXR") && !(replay && high && selected.contains(&"SUN_2")) {
        return Err("WATER_DXR requires a recorded high preset with sun shadows".into());
    }
    if (selected.contains(&"SHORE_DXR") || selected.contains(&"WATERLINE"))
        && !selected.contains(&"WATER_DXR")
    {
        return Err("SHORE_DXR and WATERLINE require a recorded DXR water preset".into());
    }
    if !high && !normal {
        return Ok(0);
    }
    let saved_high = replay && high;
    if (high && normal)
        || selected.iter().any(|&key| match key {
            "QUALITY_NORMAL" | "QUALITY_HIGH" | "GPU_STAGES" | "MIRROR_CLIP" | "CLIP_RISE"
            | "WATER_DXR" | "WATERLINE" | "SHORE_DXR" => false,
            "MSAA_4" => !saved_high,
            "SUN_2" => !saved_high || !selected.contains(&"MSAA_4"),
            _ => !CROPS.contains(&key),
        })
    {
        return Err("choose one quality preset without experiment overrides".into());
    }
    if high && !replay {
        // Keep the same order as switches(), including when a crop is recorded.
        let at = selected
            .iter()
            .position(|key| CROPS.contains(key) || *key == "CLIP_RISE")
            .unwrap_or(selected.len());
        selected.splice(at..at, ["MSAA_4", "SUN_2"]);
        if dxr {
            selected.insert(at + 2, "WATER_DXR");
            selected.insert(at + 3, "WATERLINE");
            if shore {
                selected.insert(at + 4, "SHORE_DXR");
            }
        }
    }
    Ok(1)
}

// The released presets include the meniscus. Keep the original explicit
// waves-only comparison and let old recordings supply their own markers.
fn bank_effects(fixed: bool, waves_only: bool, meniscus: bool) -> (bool, bool) {
    (!fixed, !fixed && (!waves_only || meniscus))
}

pub fn arguments(mut args: Vec<OsString>) -> Result<(Vec<OsString>, Option<Recorder>), String> {
    if args.len() < 3
        || !matches!(
            args[args.len() - 3].to_str(),
            Some("--observe" | "--replay")
        )
    {
        return Ok((args, None));
    }
    let tail = args.split_off(args.len() - 3);
    let source = Path::new(&tail[1]);
    let dir = Path::new(&tail[2]);
    let mut trial = None;
    let mut flags = Vec::new();
    let mut selected = Vec::new();
    let old = tail[0] == "--replay";
    let mut bank_contact = true;
    let solar_disc;
    let (bank_waves, meniscus, shared_surface);
    let saved;
    if old {
        if !args.is_empty() {
            return Err("--replay OLD_DIR NEW_DIR takes no overrides".into());
        }
        saved = read(source, "render.txt")?;
        flags.extend(field(&saved, "flags=")?.split_ascii_whitespace());
        if flags.contains(&"--bank-light") {
            trial = Some(source.join("trial.bank"));
        }
        let names = field(&saved, "diagnostics=")?
            .split_ascii_whitespace()
            .collect::<Vec<_>>();
        solar_disc = names.contains(&"SOLAR_DISC");
        bank_contact = names.contains(&"BANK_CONTACT");
        bank_waves = names.contains(&"BANK_WAVES");
        meniscus = names.contains(&"BANK_MENISCUS");
        shared_surface = names.contains(&"BANK_SURFACE");
        selected.extend(switches().iter().copied().filter(|k| names.contains(k)));
    } else {
        solar_disc = !enabled("FIXED_SHADOW") && (enabled("QUALITY_HIGH") || enabled("SOLAR_DISC"));
        shared_surface = true;
        (bank_waves, meniscus) = bank_effects(
            enabled("BANK_FIXED"),
            enabled("BANK_WAVES"),
            enabled("BANK_MENISCUS"),
        );
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let flag = arg.to_str().ok_or("invalid observation flag")?;
            if flag == "--bank-light" {
                trial = Some(PathBuf::from(it.next().ok_or("--bank-light FILE")?));
            }
            flags.push(flag);
        }
        selected.extend(switches().iter().copied().filter(|k| enabled(k)));
    }
    if selected.iter().any(|k| k.starts_with("TISSUE_")) {
        let mount = Subject::APP == "specimen";
        let valid = if mount {
            selected.contains(&"MOUNT_4K") && selected.len() == 2
        } else {
            ["GPU_STAGES", "MSAA_2", "MIRROR_1080"]
                .iter()
                .all(|k| selected.contains(k))
                && selected.len() == 4 + usize::from(CROPS.iter().any(|k| selected.contains(k)))
        };
        if !valid {
            return Err("Use a single tissue mode with the 4K observation settings".into());
        }
    }
    #[cfg(windows)]
    if selected
        .iter()
        .any(|k| k.starts_with("CAUST_") || k.starts_with("FOG_"))
    {
        let clip = CROPS.iter().any(|k| selected.contains(k));
        if !["GPU_STAGES", "MSAA_2", "MIRROR_1080"]
            .iter()
            .all(|k| selected.contains(k))
            || selected.len() != 4 + usize::from(clip)
        {
            return Err(
                "Water optics need GPU_STAGES, MSAA_2, MIRROR_1080 and one CAUST or FOG mode"
                    .into(),
            );
        }
    }
    #[cfg(windows)]
    if selected.iter().any(|k| k.starts_with("GI_")) {
        let clip = CROPS.iter().any(|k| selected.contains(k));
        if GI_PROGRAMS.iter().any(|s| s.1.is_empty())
            || !["GPU_STAGES", "MSAA_2", "MIRROR_1080"]
                .iter()
                .all(|k| selected.contains(k))
            || selected.len() != 4 + usize::from(clip)
        {
            return Err("Indirect light needs its experiment build, GPU_STAGES, MSAA_2, MIRROR_1080 and one GI mode".into());
        }
    }
    #[cfg(windows)]
    if selected.iter().any(|k| k.starts_with("PEN_")) {
        let clip = ["CLIP_BODY", "CLIP_LEGS", "CLIP_CANOPY"]
            .iter()
            .any(|k| selected.contains(k));
        if ROAD_PROGRAMS.iter().any(|s| s.1.is_empty())
            || !["GPU_STAGES", "MSAA_2", "MIRROR_1080"]
                .iter()
                .all(|k| selected.contains(k))
            || selected.len() != 4 + usize::from(clip)
        {
            return Err("Sun rays need the penumbra build, GPU_STAGES, MSAA_2, MIRROR_1080 and one PEN mode".into());
        }
    }
    #[cfg(windows)]
    if selected.iter().any(|key| key.starts_with("REFRACT_")) {
        if REFRACTION.is_empty()
            || FULLSCREEN.is_empty()
            || !["GPU_STAGES", "MIRROR_1080", "MSAA_2"]
                .iter()
                .all(|k| selected.contains(k))
            || selected.len() != 4 + usize::from(selected.contains(&"CLIP_RISE"))
        {
            return Err("Refraction needs the experiment build, GPU_STAGES, MSAA_2, MIRROR_1080 and one refraction mode".into());
        }
    }
    #[cfg(windows)]
    if selected.iter().any(|key| key.starts_with("REFLECT_")) {
        let required = ["GPU_STAGES", "MSAA_2", "MIRROR_1080"];
        if REFLECTION.is_empty()
            || FULLSCREEN.is_empty()
            || !required.iter().all(|k| selected.contains(k))
            || selected.len() != 4 + usize::from(selected.contains(&"MIRROR_CLIP"))
        {
            return Err("Reflection needs the experiment build, GPU_STAGES, MSAA_2, MIRROR_1080 and one ray count".into());
        }
    }
    #[cfg(windows)]
    if selected.iter().any(|key| key.starts_with("DXR_"))
        && (PRIMARY.is_empty()
            || selected.len() != 4
            || !["GPU_STAGES", "MSAA_2", "MIRROR_1080"]
                .iter()
                .all(|key| selected.contains(key)))
    {
        return Err(
            "DXR needs the experiment build, GPU_STAGES, MSAA_2, MIRROR_1080 and one DXR mode"
                .into(),
        );
    }
    if selected.iter().any(|key| QUEUES.contains(key))
        && (!selected.contains(&"FLIGHT_1") || selected.len() != 5)
    {
        return Err(
            "async replay needs FLIGHT_1, GPU_STAGES, MIRROR_1080, MSAA_2 and one queue mode"
                .into(),
        );
    }
    if selected.iter().any(|key| key.starts_with("FLIGHT_")) {
        let base = ["GPU_STAGES", "MIRROR_1080", "MSAA_2"];
        if FLIGHTS.iter().filter(|key| selected.contains(key)).count() != 1
            || !base.iter().all(|key| selected.contains(key))
            || selected.iter().any(|key| {
                !base.contains(key) && !key.starts_with("FLIGHT_") && !QUEUES.contains(key)
            })
            || (selected.contains(&"FLIGHT_RESIZE") && selected.contains(&"FLIGHT_60"))
        {
            return Err(
                "flight replay needs one depth, GPU_STAGES, MIRROR_1080 and MSAA_2 only".into(),
            );
        }
    }
    if (selected.contains(&"GPU_CULL") && selected.contains(&"DRAW_ALL"))
        || (["CHECK_CULL", "DXC_SHARED", "DXC_WAVE", "CULL_BATCH"]
            .iter()
            .any(|key| selected.contains(key))
            && !selected.contains(&"GPU_CULL"))
    {
        return Err("indirect selection requires GPU_CULL and conflicts with DRAW_ALL".into());
    }
    #[cfg(windows)]
    if selected.contains(&"DXC_SHARED") || selected.contains(&"DXC_WAVE") {
        if selected.contains(&"DXC_SHARED") && selected.contains(&"DXC_WAVE") {
            return Err("choose only one DXC selection shader".into());
        }
        if cull_shader(&selected).is_empty() {
            return Err("DXC observation requires the Windows experiment build".into());
        }
    }
    if selected.contains(&"WORLD_ONLY")
        && (selected.contains(&"GPU_CULL") || selected.contains(&"DRAW_ALL"))
    {
        return Err("WORLD_ONLY requires the CPU selector".into());
    }
    let mirrors = MIRRORS
        .iter()
        .filter(|(name, _)| selected.contains(name))
        .count();
    let presets = quality_preset(
        &mut selected,
        old,
        !enabled("NO_DXR"),
        !enabled("NO_SHORE_DXR"),
    )?;
    if mirrors > 1 || (mirrors + presets == 0 && selected.contains(&"MIRROR_CLIP")) {
        return Err("select exactly one mirror resolution for the 4K experiment".into());
    }
    let samples = SAMPLES
        .iter()
        .filter(|(key, _)| selected.contains(key))
        .count();
    let crops = CROPS.iter().filter(|key| selected.contains(key)).count()
        + usize::from(selected.contains(&"CLIP_RISE"));
    if samples > 1
        || (samples == 1 && mirrors + presets != 1)
        || crops > 1
        || (crops == 1 && (samples + presets == 0 || selected.contains(&"MIRROR_CLIP")))
    {
        return Err("invalid MSAA observation or clip selection".into());
    }
    let scales = SUPER
        .iter()
        .filter(|(key, _)| selected.contains(key))
        .count();
    let lights = LIGHT
        .iter()
        .filter(|(key, _, _)| selected.contains(key))
        .count();
    if presets == 0
        && lights > 0
        && (lights + scales > 1
            || !selected.contains(&"MIRROR_1080")
            || !selected.contains(&"MSAA_2")
            || selected.contains(&"WATER_LAYERS"))
    {
        return Err("vary one shadow map with 1080p mirror and 2x scene only".into());
    }
    if scales > 1
        || (scales == 1
            && (!selected.contains(&"MIRROR_1080")
                || !selected.contains(&"MSAA_2")
                || selected.contains(&"WATER_LAYERS")))
    {
        return Err(
            "supersampling requires 1080p mirror, 2x scene and no water diagnostic views".into(),
        );
    }
    allowed(&flags)?;
    // Keep the same ordering as the application's startup parser.
    let flags = Subject::FLAGS
        .iter()
        .copied()
        .filter(|f| flags.contains(f))
        .collect::<Vec<_>>();
    let mut options = Vec::new();
    for &f in &flags {
        options.push(OsString::from(f));
        if f == "--bank-light" {
            options.push(trial.take().unwrap().into_os_string());
        }
    }
    let input = if old {
        source.join("input.scene")
    } else {
        source.to_owned()
    };
    // A format marker, not an environment switch or experiment override.
    if cfg!(windows) && Subject::APP == "asase" && bank_contact {
        selected.push("BANK_CONTACT");
        if bank_waves {
            selected.push("BANK_WAVES");
            if meniscus {
                selected.push("BANK_MENISCUS");
                // Only the local mirror changed bytecode. Preserve v5 replays.
                if shared_surface && selected.contains(&"SHORE_DXR") {
                    selected.push("BANK_SURFACE");
                }
            }
        }
    }
    if cfg!(windows) && Subject::APP == "asase" && solar_disc && selected.contains(&"SUN_2") {
        selected.push("SOLAR_DISC");
    }
    let mut rec = Recorder::open(&input, dir)?;
    let c = &mut rec.conditions;
    c.record.push_str(&format!(
        "flags={}\ndiagnostics={}\n",
        flags.join(" "),
        selected.join(" ")
    ));
    if cfg!(windows) && Subject::APP == "asase" {
        c.record.push_str(&format!(
            "culling={}\nroad_cache={}\n",
            u8::from(!selected.contains(&"DRAW_ALL")),
            u8::from(!selected.contains(&"LIVE_ROAD"))
        ));
    } else if Subject::APP == "asase" {
        c.record.push_str("culling=1\nroad_cache=1\n");
    }
    c.switches = selected;
    if old {
        c.replay = Some(source.to_owned());
    }
    #[cfg(windows)]
    if rec
        .conditions
        .switches
        .iter()
        .any(|k| k.starts_with("DXR_"))
    {
        rec.asset("primary_dxil", PRIMARY);
    }
    #[cfg(windows)]
    if rec
        .conditions
        .switches
        .iter()
        .any(|k| k.starts_with("REFLECT_"))
    {
        rec.asset("reflection_dxil", REFLECTION);
        rec.asset("fullscreen_dxil", FULLSCREEN);
    }
    #[cfg(windows)]
    if rec
        .conditions
        .switches
        .iter()
        .any(|k| k.starts_with("REFRACT_"))
    {
        rec.asset("refraction_dxil", REFRACTION);
        rec.asset("fullscreen_dxil", FULLSCREEN);
    }
    #[cfg(windows)]
    if rec
        .conditions
        .switches
        .iter()
        .any(|k| k.starts_with("PEN_"))
    {
        for (name, bytes) in ROAD_PROGRAMS {
            rec.asset(name, bytes);
        }
    }
    #[cfg(windows)]
    if rec.conditions.switches.iter().any(|k| k.starts_with("GI_")) {
        for (name, bytes) in GI_PROGRAMS {
            rec.asset(name, bytes);
        }
    }
    #[cfg(windows)]
    if rec.conditions.switches.contains(&"WATER_DXR") {
        rec.asset(
            "underwater_dxil",
            bed_pixel_shader(
                bank_version(&rec.conditions.switches),
                rec.conditions.switches.contains(&"SOLAR_DISC"),
            ),
        );
        rec.asset("water_vertex_dxil", BED_VS);
        if rec.conditions.switches.contains(&"SHORE_DXR") {
            rec.asset(
                "waterside_dxil",
                mirror_pixel_shader(bank_version(&rec.conditions.switches)),
            );
        }
    }
    #[cfg(windows)]
    if !cull_shader(&rec.conditions.switches).is_empty() {
        rec.asset("selection_dxil", cull_shader(&rec.conditions.switches));
    }
    Ok((options, Some(rec)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_water_defaults_keep_both_comparison_modes() {
        assert_eq!(bank_effects(false, false, false), (true, true));
        assert_eq!(bank_effects(false, true, false), (true, false));
        assert_eq!(bank_effects(false, true, true), (true, true));
        assert_eq!(bank_effects(true, false, false), (false, false));
    }

    #[test]
    fn bank_projection_and_shading_follow_the_recorded_revision() {
        assert_eq!(
            bank_version(&["SHORE_DXR", "BANK_MENISCUS", "BANK_SURFACE"]),
            6
        );
        assert_eq!(bank_version(&["WATER_DXR"]), 1);
        assert_eq!(bank_version(&["WATER_DXR", "WATERLINE"]), 2);
        assert_eq!(bank_version(&["QUALITY_NORMAL", "BANK_CONTACT"]), 3);
        assert_eq!(bank_version(&["WATERLINE", "BANK_CONTACT"]), 3);
        assert_eq!(bank_version(&["BANK_CONTACT", "BANK_WAVES"]), 4);
        assert_eq!(
            bank_version(&["BANK_CONTACT", "BANK_WAVES", "BANK_MENISCUS"]),
            5
        );
    }

    #[test]
    fn high_quality_records_sun_size_without_upgrading_older_captures() {
        let mut current = vec!["GPU_STAGES", "QUALITY_HIGH", "CLIP_BODY"];
        assert_eq!(quality_preset(&mut current, false, true, true), Ok(1));
        assert_eq!(
            current,
            [
                "GPU_STAGES",
                "QUALITY_HIGH",
                "MSAA_4",
                "SUN_2",
                "WATER_DXR",
                "WATERLINE",
                "SHORE_DXR",
                "CLIP_BODY"
            ]
        );
        let mut previous = vec!["QUALITY_HIGH"];
        assert_eq!(quality_preset(&mut previous, false, false, true), Ok(1));
        assert_eq!(previous, ["QUALITY_HIGH", "MSAA_4", "SUN_2"]);
        assert!(quality_preset(&mut vec!["WATER_DXR"], true, true, true).is_err());
        let mut refraction = vec!["QUALITY_HIGH"];
        assert_eq!(quality_preset(&mut refraction, false, true, false), Ok(1));
        assert_eq!(
            refraction,
            ["QUALITY_HIGH", "MSAA_4", "SUN_2", "WATER_DXR", "WATERLINE"]
        );
        assert!(quality_preset(&mut vec!["WATERLINE"], true, true, true).is_err());
        assert!(quality_preset(&mut vec!["SHORE_DXR"], true, true, true).is_err());
        for saved in [
            refraction,
            vec!["QUALITY_HIGH", "MSAA_4", "SUN_2", "WATER_DXR"],
            vec!["QUALITY_HIGH", "MSAA_4", "SUN_2", "WATER_DXR", "SHORE_DXR"],
            current,
            previous,
            vec!["QUALITY_HIGH"],
            vec!["QUALITY_HIGH", "MSAA_4"],
            vec!["QUALITY_NORMAL"],
        ] {
            let mut replay = saved.clone();
            assert_eq!(quality_preset(&mut replay, true, true, true), Ok(1));
            assert_eq!(replay, saved);
        }
        for key in ["SUN_2", "SUN_4", "FILM_2", "MSAA_4", "QUALITY_NORMAL"] {
            assert!(quality_preset(&mut vec!["QUALITY_HIGH", key], false, true, true).is_err());
        }
        assert!(quality_preset(&mut vec!["QUALITY_HIGH", "SUN_2"], true, true, true).is_err());
        assert!(
            quality_preset(
                &mut vec!["QUALITY_NORMAL", "MSAA_4", "SUN_2"],
                true,
                true,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn replay_checks_inputs_before_drawing_and_every_effect_afterwards() {
        let base = std::env::temp_dir().join(format!(
            "igarape-effects-{}-{}",
            Subject::APP,
            std::process::id()
        ));
        fs::create_dir(&base).unwrap();
        let scene = base.join("source.scene");
        let old = base.join("first");
        let new = base.join("second");
        fs::write(&scene, format!("{} 1 0 0 1\n0 mark\n", Subject::APP)).unwrap();
        let flag = Subject::FLAGS[0];
        let (_, first) = arguments(vec![
            flag.into(),
            "--observe".into(),
            scene.into(),
            old.clone().into(),
        ])
        .unwrap();
        let mut first = first.unwrap();
        first.asset("test", &[1]);
        let device = "2304x1296 / MSAA 2 / mirror 4 / example";
        fs::write(old.join("device.txt"), device).unwrap();
        first.finish().unwrap();
        let (args, second) = arguments(vec![
            "--replay".into(),
            old.clone().into(),
            new.clone().into(),
        ])
        .unwrap();
        assert_eq!(args, [flag]);
        let mut second = second.unwrap();
        assert!(second.check_inputs().is_err());
        second.asset("test", &[1]);
        second.check_inputs().unwrap();
        fs::write(new.join("device.txt"), device).unwrap();
        fs::write(old.join("effects.csv"), "altered").unwrap();
        assert!(second.finish().unwrap_err().contains("effects.csv"));
        assert!(!new.join("render.txt").exists());
        drop(first);
        drop(second);
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn no_paths_or_arbitrary_switches_in_replay() {
        assert!(allowed(&["--snapshot"]).is_err());
        assert!(allowed(&["--observe"]).is_err());
        assert!(allowed(&["--no-bounce", "--bank-light"]).is_err());
        assert!(allowed(&[Subject::FLAGS[0]; 2]).is_err());
        assert!(
            compare("a\nb\n", "a\n", "input")
                .unwrap_err()
                .contains("line 2")
        );
    }
}
