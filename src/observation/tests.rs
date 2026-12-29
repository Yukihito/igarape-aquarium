use super::*;
use crate::{Aquarium, Mesh, Pose, food, shrimp};

fn session(source: &str) -> Session {
    let mut mesh = Mesh::default();
    let mut aquarium = Aquarium::with_habitat(&mut mesh);
    let mut poses = aquarium.poses(0.);
    poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
    let mut s = Session::new(State::new(aquarium, poses, &mesh), true);
    s.events = parse(source, &s.state).unwrap();
    s.seek(0.);
    s
}

fn assert_same(a: &Session, b: &Session) {
    assert_eq!(a.ssao, b.ssao);
    let (a, b) = (&a.state, &b.state);
    assert_eq!(a.time, b.time);
    assert_eq!(a.individuals, b.individuals);
    assert_eq!(a.shrimp_index, b.shrimp_index);
    assert_eq!(a.view, b.view);
    assert_eq!(a.aquarium.food().count, b.aquarium.food().count);
    assert_eq!(a.aquarium.food().eaten, b.aquarium.food().eaten);
    assert_eq!(
        a.aquarium.food().splashes(a.time),
        b.aquarium.food().splashes(b.time)
    );
    assert_eq!(a.aquarium.shrimp_meals(), b.aquarium.shrimp_meals());
    assert_eq!(a.frame(1.6), b.frame(1.6));
    assert_eq!(a.legs, b.legs);
    assert_eq!(a.poses.len(), b.poses.len());
    for (x, y) in a.poses.iter().zip(&b.poses) {
        assert_eq!(x.center, y.center);
        assert_eq!(x.attitude, y.attitude);
        assert_eq!(x.breathing, y.breathing);
        assert_eq!(x.gaze, y.gaze);
        assert_eq!(x.pelvic, y.pelvic);
    }
}

#[test]
fn ripples_stay_at_the_entry_points_and_replay_on_the_simulation_clock() {
    let mut s = session("1.25 F\n2 F");
    let impacts = |s: &Session| s.state.aquarium.food().splashes(s.state.time);
    let quiet = impacts(&s);
    s.seek(1.25);
    let start = impacts(&s);
    assert_ne!(start, quiet);
    let grains = &s.state.poses[s.state.poses.len() - food::SLOTS..];
    for [x, z, age, radius] in start.into_iter().filter(|e| e[3] > 0.) {
        assert_eq!(age, 0.);
        assert!(
            grains
                .iter()
                .any(|p| [p.center[0], p.center[2], p.center[3]] == [x, z, radius])
        );
    }
    s.advance(0.);
    assert_eq!(impacts(&s), start);
    s.seek(2.25);
    let waves = impacts(&s);
    assert!(waves.iter().any(|e| e[2] == 0.25));
    assert!(waves.iter().any(|e| e[2] == 1. && e[..2] == start[0][..2]));
    s.seek(3.5);
    assert_eq!(impacts(&s), quiet);
    s.seek(2.25);
    assert_eq!(impacts(&s), waves);
    s.seek(1.);
    assert_eq!(impacts(&s), quiet);
}

#[test]
fn playback_is_independent_of_draws_pause_skip_and_rewind() {
    let scene = "0 E\n0 G\n1.137 camera 1 -3 -9\n2.02 F\n2.02 fish 1 5\n2.02 next\n3.125 O\n4.42 fish 3 2\n6.85 G\n7.5 prev\n8.09 R\n8.5 pan -0.08 0.12";
    let mut direct = session(scene);
    let mut stepped = session(scene);
    for fps in [30, 60] {
        stepped.seek(0.);
        for second in 1..=10 {
            for _ in 0..fps {
                stepped.advance(1. / fps as f64);
                let _ = stepped.state.frame(1.6);
                stepped.advance(0.);
            }
            direct.seek(second as f64);
            assert_same(&direct, &stepped);
            if second == 1 {
                assert_eq!(direct.state.aquarium.shrimp_meals()[0], Some(0));
            }
        }
        stepped.seek(0.0625);
        direct.seek(0.);
        direct.seek(0.0625);
        assert_same(&direct, &stepped);
    }
}

#[test]
fn lighting_is_independent_of_camera_pause_and_rewind() {
    let mut s = session("0 fish 1 3\n1 L\n2 R\n3 lighting white\n4 lighting evening");
    assert!(parse("0 lighting blue", &s.state).is_err());
    let white = s.state.frame(1.6);
    assert_eq!(white.light[3], 1.);
    // Paused keyboard input takes the same path as replay.
    unsafe { crate::aqua_toggle_lighting(&mut s) };
    s.advance(0.);
    let evening = s.state.frame(1.6);
    assert_eq!(evening.light[3], 0.);
    assert_ne!(white.light_right, evening.light_right);
    assert_eq!(white.eye_time, evening.eye_time);
    assert_eq!(white.focus, evening.focus);
    unsafe { crate::aqua_toggle_lighting(&mut s) };
    assert_eq!(s.state.frame(1.6), white);

    for (t, mode) in [
        (2., Lighting::Evening),
        (3., Lighting::White),
        (4., Lighting::Evening),
        (0., Lighting::White),
    ] {
        s.seek(t);
        assert_eq!(s.state.lighting, mode);
    }
    assert_eq!(s.state.frame(1.6), white);
}

#[test]
fn recording_round_trips_paused_inputs_in_order() {
    let path = std::env::temp_dir().join(format!(
        "igarape-{}-{}.scene",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut a = session("");
    a.input(Action::Light(Lighting::Evening));
    a.record(&path).unwrap();
    assert!(a.record(&path).is_err());
    a.input(Action::Feed);
    a.advance(0.4789);
    for action in [
        Action::Shrimp(None),
        Action::Step(false),
        Action::Wafer,
        Action::Toggle,
        Action::ToggleLighting,
        Action::Reset,
        Action::Fish(Species::Rummy, None),
        Action::Step(false),
        Action::Step(true),
        Action::Camera(4.742, -3.01, -14.),
        Action::Reset,
        Action::Pan(-0.12, 0.075),
        Action::Plant(3),
    ] {
        a.input(action);
        a.advance(0.);
    }
    assert!(a.mark());
    a.advance(2.4);
    a.finish_recording().unwrap();
    let mut b = session("");
    b.load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    b.seek(a.state.time);
    assert_same(&a, &b);
}

#[test]
fn dragging_during_a_lift_takes_over_without_moving_the_focus_or_zoom() {
    let mut s = session(include_str!("../../scenes/leaf.scene"));
    s.seek(54.543);
    let before = s.state.frame(1.6);
    let subject = s.state.subject().unwrap();
    let angle = |f: &crate::Frame| (-f.forward[1]).asin();
    let target = angle(&before) - 0.027;
    s.input(Action::Camera(0., -10., 0.));
    let after = s.state.frame(1.6);
    assert!((angle(&after) - target).abs() < 1e-5);
    // Rotating around a lagging camera anchor changes the optical
    // depth of the shrimp slightly, but the same animal stays in focus.
    assert_eq!(s.state.distance, subject.distance);
    assert_eq!(before.focus[1], after.focus[1]);
    for frame in [&before, &after] {
        let [x, y, z, _] = frame.eye_time;
        let [fx, fy, fz, _] = frame.forward;
        let depth = (subject.look - crate::V(x, y, z)).dot(crate::V(fx, fy, fz));
        assert!((frame.focus[0] - depth - subject.focus_margin).abs() < 1e-5);
        assert!((frame.focus[2] - depth + subject.focus_margin).abs() < 1e-5);
        assert_eq!(frame.focus[3], before.focus[3]);
    }
    assert_eq!(before.right_aspect, after.right_aspect);
    s.advance(0.);
    assert_eq!(s.state.frame(1.6), after);
}

#[test]
fn foreground_follows_the_subject_through_crossings_and_lighting_changes() {
    use crate::V;
    let mut s = session(include_str!("../../scenes/near.scene"));
    let tank = s.state.frame(1.6).focus;
    assert_eq!(tank[1], 0.);
    assert!(tank[2] < tank[0] && tank[3] > 0.);
    for t in [2., 5., 8., 12., 13., 15., 25., 28., 52., 55.] {
        s.seek(t);
        let subject = s.state.subject().unwrap();
        let f = s.state.frame(1.6);
        let [ex, ey, ez, _] = f.eye_time;
        let [fx, fy, fz, _] = f.forward;
        let depth = (subject.look - V(ex, ey, ez)).dot(V(fx, fy, fz));
        let [far, _, near, aperture] = f.focus;
        assert!(aperture > tank[3]);
        assert!(near >= 0.07 && near < depth && depth < far);
        assert!((near - (depth - subject.focus_margin).max(0.07)).abs() < 1e-5);
        // Foreground is computed from camera space, independent of lighting.
        s.input(Action::ToggleLighting);
        assert_eq!(s.state.frame(1.6).focus, f.focus);
    }
}

#[test]
fn portrait_bearing_survives_turns_and_manual_orbits() {
    let mut s = session(include_str!("../../scenes/portrait.scene"));
    for (start, end) in [(0.5, 4.), (5., 6.), (8., 10.)] {
        s.seek(start);
        let start_frame = s.state.frame(1.6);
        assert!(start_frame.focus[1] > 0.01);
        s.seek(end);
        let end_frame = s.state.frame(1.6);
        assert_eq!(start_frame.right_aspect, end_frame.right_aspect);
        assert_ne!(&start_frame.eye_time[..3], &end_frame.eye_time[..3]);
        s.input(Action::Camera(120., 0., 0.));
        let manual = s.state.frame(1.6).right_aspect;
        assert_ne!(manual, end_frame.right_aspect);
        s.advance(0.37);
        assert_eq!(s.state.frame(1.6).right_aspect, manual);
    }
}

#[test]
fn zooming_from_a_portrait_still_reaches_the_cheek_and_a_clear_wide_view() {
    use crate::V;
    let mut s = session("");
    for kind in Species::ALL {
        s.input(Action::Reset);
        s.input(Action::Fish(kind, None));
        let portrait = s.state.frame(1.6);
        s.input(Action::Camera(0., 0., -100.));
        let near = s.state.frame(1.6);
        let pose = s.state.poses[s.state.aquarium.group(kind).start];
        let [x, y, z, scale] = pose.center;
        let [yaw, pitch, ..] = pose.attitude;
        let cheek = V(x, y, z)
            + V(
                yaw.cos() * pitch.cos(),
                pitch.sin(),
                yaw.sin() * pitch.cos(),
            ) * (0.22 * scale)
            + V::UP * (0.025 * scale);
        let [ex, ey, ez, _] = near.eye_time;
        let [fx, fy, fz, _] = near.forward;
        assert!((V(ex, ey, ez) + V(fx, fy, fz) * (0.68 * scale) - cheek).len() < 1e-4);
        assert_eq!(near.right_aspect, portrait.right_aspect);
        assert!(near.focus[1] > portrait.focus[1]);
        s.input(Action::Camera(0., 0., 150.));
        let wide = s.state.frame(1.6).focus;
        assert_eq!([wide[1], wide[3]], [0., 0.]);
    }
}

#[test]
fn selection_and_rig_ranges_match_population() {
    use crate::population::{ANGELS, CARDINAL, RUMMY, SHRIMP};
    let mut s = session("");
    for (kind, count) in Species::ALL
        .into_iter()
        .zip([CARDINAL.count, RUMMY.count, ANGELS.len()])
    {
        let select = format!("0 fish {} {count}", kind as usize + 1);
        let action = parse(&select, &s.state).unwrap()[0].1;
        s.input(action);
        assert_eq!(s.state.selection().number as usize, count);
        assert_eq!(s.state.selection().count as usize, count);
        s.input(Action::Step(true));
        assert_eq!(s.state.selection().number, 1);
    }
    let first = CARDINAL.count + RUMMY.count + ANGELS.len();
    assert_eq!(s.state.poses.len(), first + SHRIMP.len() + food::SLOTS);
    assert_eq!(s.state.legs.len(), SHRIMP.len());
    for (i, profile) in SHRIMP.iter().enumerate() {
        assert_eq!(s.state.poses[first + i].center[3], profile.scale);
    }
}

#[test]
fn paused_shrimp_switches_retarget_the_camera_and_wafer_together() {
    use crate::V;
    let mut s = session("0 E\n0 camera 24 10 -15");
    let first = s.state.poses.len() - food::SLOTS - shrimp::COUNT;
    let distance = s.state.distance;
    for i in 0..shrimp::COUNT {
        let selected = s.state.selection();
        assert_eq!(selected.fish_key, 0);
        assert_eq!(selected.number as usize, i + 1);
        assert_eq!(selected.count as usize, shrimp::COUNT);
        let pose = s.state.poses[first + i];
        let [x, y, z, scale] = pose.center;
        let yaw = pose.attitude[0];
        let forward = V(yaw.cos(), 0., yaw.sin());
        let frame = s.state.frame(1.6);
        let [ex, ey, ez, _] = frame.eye_time;
        let [fx, fy, fz, _] = frame.forward;
        let look = V(ex, ey, ez) + V(fx, fy, fz) * distance;
        assert!((look - V(x, y, z) - (forward * 0.15 + V::UP * 0.187) * scale).len() < 0.02);

        assert_eq!(s.input(Action::Wafer), 1);
        let [gx, _, gz, _] = s.state.poses[first + shrimp::COUNT + i].center;
        assert!((V(gx - x, 0., gz - z) - forward * (0.32 * scale)).len() < 0.04);
        assert_eq!(frame, s.state.frame(1.6));
        s.input(Action::Step(true));
        s.advance(0.);
    }
    assert_eq!(s.state.time, 0.);
    assert_eq!(s.state.selection().number, 1);
    s.input(Action::Step(false));
    assert_eq!(s.state.selection().number as usize, shrimp::COUNT);
    s.input(Action::Reset);
    s.input(Action::Shrimp(None));
    assert_eq!(s.state.selection().number as usize, shrimp::COUNT);
}

#[test]
fn wafer_from_fish_view_restores_the_selected_shrimp() {
    let mut s = session("0 shrimp 2\n0 fish 1 3\n0 G");
    assert_eq!(s.state.view, View::Shrimp);
    assert_eq!(s.state.selection().number, 2);
    s.seek(2.);
    assert_eq!(s.state.aquarium.shrimp_meals()[1], Some(0));
    s.input(Action::Fish(Species::Cardinal, None));
    assert_eq!(s.state.selection().number, 3);
}

#[test]
fn plant_guide_changes_only_the_display_and_rewinds_with_the_camera() {
    let mut s = session("1 plant 6\n2 plant 0\n3 plant 1\n4 R");
    s.seek(1.);
    let mut frame = s.state.frame(1.6);
    assert_eq!(frame.forward[3], 6.);
    frame.forward[3] = 0.;
    s.input(Action::Plant(0));
    assert_eq!(s.state.frame(1.6), frame);
    s.seek(3.);
    assert_eq!(s.state.plant, 1);
    s.seek(4.);
    assert_eq!(s.state.plant, 0);
    s.seek(1.5);
    assert_eq!(s.state.plant, 6);
    s.seek(0.);
    assert_eq!(s.state.plant, 0);
}

#[test]
fn invalid_scripts_are_rejected_before_playback() {
    let s = session("");
    for bad in [
        "-1 E",
        "NaN F",
        "1 G\n0 F",
        "0 fish 1 0",
        "0 shrimp 0",
        &format!("0 shrimp {}", shrimp::COUNT + 1),
        &format!("0 fish 3 {}", crate::population::ANGELS.len() + 1),
        &format!("0 fish {} 1", Species::ALL.len() + 1),
        "0 camera nan 0 0",
        "0 pan 0 inf",
        "0 pan 1",
        "0 plant 7",
        "0 plant -1",
        "0 F extra",
    ] {
        assert!(parse(bad, &s.state).is_err(), "{bad}");
    }
}

#[test]
fn fixture_traces_include_individuals_and_do_not_change_the_camera() {
    use crate::{
        aquarium::RATE,
        population::{ANGELS, CARDINAL, RUMMY, SHRIMP},
    };
    // The reference shots have a particular fish taking a grain and
    // a particular direction of travel. More neighbours can change both.
    let reference = [CARDINAL.count, RUMMY.count, ANGELS.len(), SHRIMP.len()] == [26, 18, 3, 4];
    for (source, end, events) in [
        (
            include_str!("../../scenes/tetra.scene"),
            if reference { 10. } else { 20. },
            if reference {
                &[
                    "5.25,bite,Angel,3,9,",
                    "9,peck,Cardinal,20,10,",
                    "9.375,peck,Cardinal,20,10,",
                    "9.625,peck,Cardinal,20,10,",
                    "10,bite,Cardinal,20,10,4,",
                ][..]
            } else {
                &[",bite,"][..]
            },
        ),
        (
            include_str!("../../scenes/overlap.scene"),
            9.75,
            if reference {
                &[
                    "8.625,peck,Rummy,6,4,",
                    "9,peck,Rummy,6,4,",
                    "9.375,peck,Rummy,6,4,",
                    "9.75,bite,Rummy,6,4,9,",
                ][..]
            } else {
                &[][..]
            },
        ),
        (
            include_str!("../../scenes/sand.scene"),
            38.,
            if reference {
                &[
                    // The two trajectories first differed on a completed
                    // swallow here, long before the filmed grain (#102).
                    "24.25,bite,Cardinal,2,12,9,",
                    "36.5,peck,Cardinal,2,10,4,",
                    "36.875,peck,Cardinal,2,10,4,",
                    "37.25,peck,Cardinal,2,10,4,",
                    "37.625,peck,Cardinal,2,10,4,",
                    "38,bite,Cardinal,2,10,3,",
                ][..]
            } else {
                &[",bite,"][..]
            },
        ),
        (
            include_str!("../../scenes/rummy-peck.scene"),
            11.25,
            if reference {
                &[
                    "10.125,peck,Rummy,16,11,4,",
                    "10.5,peck,Rummy,16,11,4,",
                    "10.875,peck,Rummy,16,11,4,",
                    "11.25,bite,Rummy,16,11,3,",
                ][..]
            } else {
                &[][..]
            },
        ),
        (
            include_str!("../../scenes/passing.scene"),
            13.875,
            if reference {
                &[
                    "12.875,peck,Cardinal,8,12,",
                    "13.5,peck,Cardinal,8,12,",
                    "13.875,bite,Cardinal,8,12,",
                ][..]
            } else {
                &[][..]
            },
        ),
        (
            include_str!("../../scenes/snap.scene"),
            2.625,
            if reference {
                &[
                    "1.5,peck,Rummy,1,4,",
                    "1.5,peck,Rummy,9,5,",
                    "1.875,peck,Rummy,1,4,",
                    "1.875,peck,Rummy,9,5,",
                    "2.625,bite,Rummy,4,3,",
                    "2.625,bite,Rummy,9,5,",
                ][..]
            } else {
                &[][..]
            },
        ),
        (
            include_str!("../../scenes/shrimp.scene"),
            16.,
            &[",grasp,Shrimp,1,", ",finish,Shrimp,1,"][..],
        ),
        (
            include_str!("../../scenes/angel.scene"),
            39.625,
            if reference {
                &[",turn+90,Angel,1,"][..]
            } else {
                &["90,Angel,1,"][..]
            },
        ),
    ] {
        let mut s = session(source);
        let mut contacts = Vec::new();
        for tick in 0..=(end * RATE) as u64 {
            let time = tick as f64 / RATE;
            s.seek(time);
            let food = s.state.aquarium.food();
            let mut record = |event: &str, species: Species, individual: usize, slot: usize| {
                contacts.push(format!(
                    "{time},{event},{species:?},{},{},{}",
                    individual + 1,
                    slot + 1,
                    food.visible_count()
                ));
            };
            for peck in &food.pecks {
                record("peck", peck.kind, peck.fish, peck.id);
            }
            for &(species, individual, slot) in &food.bites {
                record("bite", species, individual, slot);
            }
        }
        s.seek(end);
        let frame = s.state.frame(1.6);
        let mut buf = Vec::new();
        s.write_trace(&mut buf, end).unwrap();
        assert_eq!(frame, s.state.frame(1.6));
        let csv = String::from_utf8(buf).unwrap();
        let recorded: Vec<_> = csv
            .lines()
            .filter(|line| line.contains(",bite,") || line.contains(",peck,"))
            .map(|line| line.split(',').take(6).collect::<Vec<_>>().join(","))
            .collect();
        assert_eq!(recorded, contacts);
        for event in events {
            assert!(csv.contains(event), "{event}");
        }
        for line in csv.lines() {
            let fields = line.split(',').collect::<Vec<_>>();
            assert_eq!(fields.len(), 11);
            if matches!(fields[1], "peck" | "bite" | "grasp" | "finish") {
                assert_eq!(fields[0], fields[6], "{line}");
            }
        }
    }
}

// This contract is independent of which school wins a particular grain.
// Check the displayed step, not just the one-tick-ahead simulation counters.
#[test]
fn sand_contacts_match_the_visible_chips_and_replay_after_a_seek() {
    use crate::{aquarium::RATE, math::V};
    let source = include_str!("../../scenes/sand.scene");
    let mut s = session(source);
    s.seek(16.);
    let total = s.state.aquarium.food().visible_count();
    let first = s.state.poses.len() - food::SLOTS;
    let mut swallowed = [false; food::SLOTS];
    let mut settled_pecks = [0; food::SLOTS];
    let mut finished_after_pecks = false;
    for tick in (16. * RATE) as u64..=(38. * RATE) as u64 {
        let time = tick as f64 / RATE;
        s.seek(time);
        let tank = &s.state.aquarium;
        let food = tank.food();
        let grains = &s.state.poses[first..];
        assert_eq!(food.count + food.eaten.iter().sum::<usize>(), total);
        assert_eq!(
            grains.iter().filter(|g| g.center[3] > 0.).count(),
            food.visible_count()
        );
        let mut touched = [false; food::SLOTS];
        for p in &food.pecks {
            assert!(!touched[p.id] && !swallowed[p.id]);
            touched[p.id] = true;
            if food.grain(p.id).is_some_and(|g| g.settled) {
                settled_pecks[p.id] += 1;
            }
            let fish = s.state.poses[tank.group(p.kind).start + p.fish];
            let (_, lips) = p.kind.face_targets(fish);
            let grain = grains[p.id];
            let [x, y, z, r] = grain.breathing;
            assert!(grain.center[3] > 0. && r > 0.);
            assert!(
                (V(x, y, z) - lips).len() <= r,
                "chip away from lips at {time}"
            );
        }
        for &(kind, _, slot) in &food.bites {
            assert!(!touched[slot] && !swallowed[slot]);
            swallowed[slot] = true;
            assert_eq!(grains[slot].center[3], 0.);
            finished_after_pecks |= kind != Species::Angel && settled_pecks[slot] >= 2;
        }
    }
    assert!(
        finished_after_pecks,
        "no tetra finished a repeatedly pecked grain on the bed"
    );
    let mut direct = session(source);
    direct.seek(38.);
    assert_same(&direct, &s);
    // Rewind across the feed. The ordinary trace path must reconstruct the
    // exact final pose, camera, and food state used for the screenshot.
    s.seek(15.875);
    s.write_trace(&mut std::io::sink(), 38.).unwrap();
    assert_same(&direct, &s);
}

#[test]
fn tetras_finish_sinking_grains_across_different_starting_positions() {
    use crate::population::{CARDINAL, RUMMY};
    if [CARDINAL.count, RUMMY.count] != [26, 18] {
        return;
    }
    let mut tank = Aquarium::with_habitat(&mut Mesh::default());
    let mut poses = tank.poses(0.);
    let mut early = 0;
    let mut water = 0;
    let mut sand = 0;
    for at in [0., 2., 5., 8., 10., 12.] {
        tank.restart();
        tank.update(at, &mut poses);
        tank.feed(at);
        // Count only completed tetra swallows, using the grain's actual
        // settled flag at contact. Repeated pecks cannot inflate the count.
        tank.update(at + 9., &mut poses);
        early += tank.food().eaten[1];
        tank.update(at + 45., &mut poses);
        water += tank.food().eaten[1];
        sand += tank.food().eaten[2];
    }
    assert!(
        early >= 11,
        "only {early} early swallows across six pinches"
    );
    assert!(
        water >= 27 && water > sand,
        "{water} midwater, {sand} on sand"
    );
}

#[test]
fn repeated_feeding_reaches_the_lips_and_clears_the_bed() {
    use crate::aquarium::RATE;
    let mut s = session(include_str!("../../scenes/feeding-burst.scene"));
    let mut contacts = 0;
    for tick in 0..=9 * RATE as usize {
        s.seek(tick as f64 / RATE);
        let food = s.state.aquarium.food();
        contacts += food.pecks.len()
            + food
                .bites
                .iter()
                .filter(|(kind, _, _)| *kind != Species::Angel)
                .count();
    }
    assert!(
        contacts >= 3,
        "only {contacts} tetra contacts before landing"
    );
    s.seek(30.);
    let peak = s.state.aquarium.food().visible_count();
    let eaten = |s: &Session| s.state.aquarium.food().eaten.iter().sum::<usize>();
    let total = eaten(&s) + s.state.aquarium.food().count;
    assert!(total >= food::SLOTS);
    s.seek(60.);
    assert!(s.state.aquarium.food().visible_count() < peak);
    s.seek(150.);
    assert_eq!(s.state.aquarium.food().visible_count(), 0);
    assert_eq!(eaten(&s), total);
}

#[test]
fn raised_feeding_view_keeps_the_scatter_in_frame_until_the_first_bite() {
    use crate::math::V;
    let mut s = session(include_str!("../../scenes/feeding.scene"));
    let initial = s.state.aquarium.food().visible_count();
    assert!(initial > 0);
    for step in 0..=15 * 32 {
        s.seek(step as f64 / 32.);
        if !s.state.aquarium.food().bites.is_empty() {
            assert!(s.state.aquarium.food().visible_count() < initial);
            return;
        }
        let grains = &s.state.poses[s.state.poses.len() - food::SLOTS..];
        let visible = grains.iter().filter(|g| g.center[3] > 0.);
        assert_eq!(visible.clone().count(), initial);
        for aspect in [4. / 3., 1.6, 16. / 9., 21. / 9.] {
            let frame = s.state.frame(aspect);
            let xyz = |[x, y, z, _]: [f32; 4]| V(x, y, z);
            // Same perspective as cameraClip in water.metal. Leave room
            // for the entire grain, including just below the waterline.
            for g in visible.clone() {
                let delta = xyz(g.center) - xyz(frame.eye_time);
                let half_height = delta.dot(xyz(frame.forward)) * frame.up_tan[3];
                let radius = g.center[3];
                let x = delta.dot(xyz(frame.right_aspect)).abs() + radius;
                let y = delta.dot(xyz(frame.up_tan)).abs() + radius;
                assert!(x < 0.96 * half_height * frame.right_aspect[3]);
                assert!(y < 0.96 * half_height);
            }
        }
    }
    panic!("no first bite");
}

#[test]
fn pan_is_parallel_to_the_screen_at_every_zoom_and_only_affects_the_tank() {
    use crate::math::V;
    let xyz = |[x, y, z, _]: [f32; 4]| V(x, y, z);
    let mut s = session("");
    let initial = s.state.frame(1.6);
    for _ in 0..3 {
        s.input(Action::Pan(0., 0.015));
    }
    let raised = s.state.frame(1.6);
    assert!((raised.eye_time[1] - 2.21).abs() < 1e-6);
    assert_eq!(raised.forward, initial.forward);
    assert_eq!(raised.focus, initial.focus);
    for (turn, tilt, zoom) in [(0., 0., 0.), (85., 42., -50.)] {
        s.input(Action::Reset);
        s.input(Action::Camera(turn, tilt, zoom));
        let before = s.state.frame(1.6);
        unsafe { crate::aqua_pan(&mut s, 0.12, -0.08) };
        s.advance(0.);
        let after = s.state.frame(1.6);
        assert_eq!(before.forward, after.forward);
        assert_eq!(before.up_tan, after.up_tan);
        assert_eq!(before.right_aspect, after.right_aspect);
        assert_eq!(before.focus, after.focus);
        let shift = xyz(after.eye_time) - xyz(before.eye_time);
        let height = 2. * before.focus[0] * before.up_tan[3];
        assert!((shift.dot(xyz(before.right_aspect)) / height - 0.12).abs() < 1e-6);
        assert!((shift.dot(xyz(before.up_tan)) / height + 0.08).abs() < 1e-6);
        assert!(shift.dot(xyz(before.forward)).abs() < 1e-6);
        s.input(Action::Pan(-0.12, 0.08));
        assert_eq!(s.state.frame(1.6), before);
    }
    s.input(Action::Pan(-100., 100.));
    let limit = s.state.frame(1.6);
    s.input(Action::Pan(-1., 1.));
    assert_eq!(s.state.frame(1.6), limit);
    for action in [Action::Fish(Species::Rummy, None), Action::Shrimp(None)] {
        s.input(action);
        let close = s.state.frame(1.6);
        s.input(Action::Pan(0.3, -0.2));
        assert_eq!(s.state.frame(1.6), close);
    }
    s.input(Action::Reset);
    assert_eq!(s.state.frame(1.6), initial);
}

#[test]
fn feeding_preserves_the_camera_and_reset_restores_the_overview() {
    let mut s = session("");
    s.seek(1.);
    let overview = s.state.frame(1.6);
    assert_eq!(overview.forward, [0., 0., -1., 0.]);
    s.input(Action::Camera(0., -100., 0.));
    assert!(s.state.frame(1.6).forward[1] > 0.);
    s.input(Action::Reset);
    assert_eq!(s.state.frame(1.6), overview);
    s.input(Action::Camera(0., 0., -20.));
    assert_ne!(s.state.frame(1.6), overview);
    s.input(Action::Camera(0., 0., 30.));
    assert_eq!(s.state.frame(1.6), overview);
    for action in [Action::Fish(Species::Cardinal, None), Action::Shrimp(None)] {
        s.input(action);
        s.input(Action::Camera(30., 25., -12.));
        let close = s.state.frame(1.6);
        assert!(s.input(Action::Feed) > 0);
        assert_eq!(s.state.frame(1.6), close);
        s.input(Action::Reset);
        assert_eq!(s.state.frame(1.6), overview);
    }
}

#[test]
fn a_paused_refill_cannot_replace_a_grain_on_its_way_to_the_lips() {
    use crate::aquarium::RATE;
    let mut s = session("0 F");
    let (start, (kind, i, slot, _)) = (0..240)
        .find_map(|tick| {
            let time = tick as f64 / RATE;
            s.seek(time);
            s.state
                .aquarium
                .food()
                .pending_bites(0.)
                .find(|&(kind, _, _, _)| kind != Species::Angel)
                .map(|bite| (time, bite))
        })
        .expect("a tetra takes a grain");
    let fish = s.state.aquarium.group(kind).start + i;
    let index = s.state.poses.len() - food::SLOTS + slot;
    let count = |s: &Session| {
        let drawn = s
            .state
            .poses
            .iter()
            .rev()
            .take(food::SLOTS)
            .filter(|p| p.center[3] > 0.)
            .count();
        assert_eq!(s.state.aquarium.food().visible_count(), drawn);
        drawn
    };
    let before = count(&s);
    let radius = s.state.poses[index].center[3];
    assert!(radius > 0.);
    let end = start + 1. / RATE;
    s.seek(start + 0.5 / RATE);
    assert_eq!(before, count(&s));
    assert_eq!(s.state.poses[index].center[3], radius);
    let mid = s.state.poses[index].center;
    for _ in 0..3 {
        s.input(Action::Feed);
        s.advance(0.);
        assert_eq!(s.state.poses[index].center, mid);
    }
    assert_eq!(count(&s), food::SLOTS);
    let retiring = s.state.aquarium.food().pending_bites(0.).count();
    s.seek(start + 0.8 / RATE);
    assert!(s.state.poses[fish].breathing[0] > 0.04);
    assert!(s.state.poses[index].center[3] < radius);
    s.seek(end - 1e-9);
    assert_eq!(count(&s), food::SLOTS);
    s.seek(end);
    assert_eq!(s.state.poses[index].center[3], 0.);
    assert_eq!(count(&s), food::SLOTS - retiring);
    assert!(s.state.aquarium.food().bites.contains(&(kind, i, slot)));
    s.advance(1. / RATE);
    assert_eq!(s.state.poses[index].center[3], 0.);
    assert!(s.state.poses[fish].breathing[0] <= 0.016);
    s.input(Action::Feed);
    assert!(s.state.poses[index].center[1] > 5.);
    assert_eq!(count(&s), food::SLOTS);
}

#[test]
fn outside_orbit_leaves_the_previous_camera_and_simulation_running() {
    for start in [
        "0 camera 34 10 -8\n0 pan 0.2 0.1",
        "0 fish 2 7",
        "0 shrimp 3",
    ] {
        let mut s = session(start);
        let mut control = session(start);
        s.input(Action::Outside);
        assert!(s.state.exterior.is_some());
        assert_eq!(s.state.selection().count, 0);
        s.input(Action::Camera(-150., 50., -12.));
        s.input(Action::Pan(0.05, 0.07));
        s.input(Action::Step(true));
        let frame = s.state.frame(1.6);
        assert!(frame.eye_time[2] > 6.);
        assert_eq!(frame.focus[1], 0.);
        for camera in [&mut s, &mut control] {
            camera.input(Action::ToggleLighting);
            camera.input(Action::Feed);
            camera.advance(0.5);
        }
        s.input(Action::Outside);
        assert_same(&s, &control);
    }
}

#[test]
fn outside_replays_and_releases_to_subject_and_reset_keys() {
    let mut s = session(include_str!("../../scenes/outside.scene"));
    s.seek(3.);
    let frame = s.state.frame(1.6);
    assert!(s.state.exterior.is_some());
    assert_eq!(frame.light[3], 0.);
    s.seek(8.);
    assert!(s.state.exterior.is_none());
    assert_eq!(s.state.selection().number, 2);
    s.seek(9.);
    assert!(s.state.exterior.is_some());
    s.seek(10.);
    assert_eq!(s.state.selection().number, 2);
    s.seek(3.);
    assert_eq!(frame, s.state.frame(1.6));
    s.input(Action::Wafer);
    assert!(s.state.exterior.is_none());
    assert_eq!(s.state.view, View::Shrimp);
    s.input(Action::Outside);
    s.input(Action::Reset);
    assert!(s.state.exterior.is_none());
    assert_eq!(s.state.view, View::Tank);
}

#[test]
fn outside_fits_the_glass_and_pendant_in_portrait_and_landscape() {
    use crate::V;
    let mut s = session("0 V");
    let xyz = |[x, y, z, _]: [f32; 4]| V(x, y, z);
    for (dx, dy) in [
        (0., 0.),
        (-120., 0.),
        (-120., 0.),
        (480., 0.),
        (0., 160.),
        (-480., 0.),
        (0., -240.),
    ] {
        s.input(Action::Camera(dx, dy, 0.));
        for aspect in [0.64, 1., 1.6, 2.4] {
            let f = s.state.frame(aspect);
            for x in [-11.16, 11.16] {
                for (y, z) in [
                    (-1.69, 6.16),
                    (5.63, 6.16),
                    (5.63, -9.16),
                    (-1.69, -9.16),
                    (8.48, 0.72),
                ] {
                    let p = V(x, y, z) - xyz(f.eye_time);
                    let d = p.dot(xyz(f.forward));
                    assert!((0.07..50.).contains(&d));
                    assert!(p.dot(xyz(f.right_aspect)).abs() < d * aspect * f.up_tan[3]);
                    assert!(p.dot(xyz(f.up_tan)).abs() < d * f.up_tan[3]);
                }
            }
        }
    }
}
