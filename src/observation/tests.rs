use super::*;
use crate::{Mesh, Pose, Shoal, food, habitat, shrimp};

fn session(source: &str) -> Session {
    let mut mesh = Mesh::default();
    habitat::build(&mut mesh);
    let mut shoal = Shoal::new(&mut mesh);
    let mut poses = shoal.poses(0.);
    poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
    let mut s = Session::new(State::new(shoal, poses), true);
    s.events = parse(source, &s.state).unwrap();
    s.seek(0.);
    s
}

fn assert_same(a: &Session, b: &Session) {
    assert_eq!(a.ssao, b.ssao);
    let (a, b) = (&a.state, &b.state);
    assert_eq!(a.time, b.time);
    assert_eq!(a.individuals, b.individuals);
    assert_eq!(a.view, b.view);
    assert_eq!(a.shoal.food.count, b.shoal.food.count);
    assert_eq!(a.shoal.food.eaten, b.shoal.food.eaten);
    assert_eq!(a.shoal.shrimp_meals(), b.shoal.shrimp_meals());
    assert_eq!(a.frame(1.6), b.frame(1.6));
    assert_eq!(a.legs, b.legs);
    assert_eq!(a.poses.len(), b.poses.len());
    for (x, y) in a.poses.iter().zip(&b.poses) {
        assert_eq!(x.center, y.center);
        assert_eq!(x.attitude, y.attitude);
        assert_eq!(x.breathing, y.breathing);
    }
}

#[test]
fn playback_is_independent_of_draws_pause_skip_and_rewind() {
    let scene = "0 E\n0 G\n1.137 camera 1 -3 -9\n2.02 F\n2.02 fish 1 5\n2.02 next\n3.125 O\n4.42 fish 3 2\n6.85 G\n8.09 R";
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
                assert_eq!(direct.state.shoal.shrimp_meals()[0], Some(0));
            }
        }
        stepped.seek(0.0625);
        direct.seek(0.);
        direct.seek(0.0625);
        assert_same(&direct, &stepped);
    }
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
    a.record(&path).unwrap();
    assert!(a.record(&path).is_err());
    a.input(Action::Feed);
    a.advance(0.4789);
    for action in [
        Action::Shrimp,
        Action::Wafer,
        Action::Toggle,
        Action::Reset,
        Action::Fish(Species::Rummy, None),
        Action::Step(false),
        Action::Step(true),
        Action::Camera(4.742, -3.01, -14.),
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
fn invalid_scripts_are_rejected_before_playback() {
    let s = session("");
    for bad in [
        "-1 E",
        "NaN F",
        "1 G\n0 F",
        "0 fish 1 0",
        "0 fish 3 4",
        "0 fish 4 1",
        "0 camera nan 0 0",
        "0 F extra",
    ] {
        assert!(parse(bad, &s.state).is_err(), "{bad}");
    }
}

#[test]
fn fixture_traces_include_individuals_and_do_not_change_the_camera() {
    for (source, end, events) in [
        (
            include_str!("../../scenes/tetra.scene"),
            6.5,
            &[",bite,Cardinal,5,"][..],
        ),
        (
            include_str!("../../scenes/shrimp.scene"),
            16.,
            &[",grasp,Shrimp,1,", ",finish,Shrimp,1,"][..],
        ),
        (
            include_str!("../../scenes/angel.scene"),
            39.625,
            &[",turn+90,Angel,1,"][..],
        ),
    ] {
        let mut s = session(source);
        s.seek(end);
        let frame = s.state.frame(1.6);
        let mut buf = Vec::new();
        s.write_trace(&mut buf, end).unwrap();
        assert_eq!(frame, s.state.frame(1.6));
        let csv = String::from_utf8(buf).unwrap();
        for event in events {
            assert!(csv.contains(event), "{event}");
        }
        assert!(csv.lines().all(|r| r.split(',').count() == 11));
    }
}
