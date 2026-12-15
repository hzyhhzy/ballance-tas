//! One-pass, read-only differential checker of stock Player logs.
//! Uses the same input semantics as hs13_trace. A render threshold is optional.
//! The CSV logger samples the display camera before the current draw pass.
#[path = "render_camera.rs"]
#[allow(dead_code)]
mod render_camera;
use ballance_core::{
    observation::ObservationMode, runtime::GameplayRuntime, tas_support::PlayMinionMode,
};
use ballance_tas::{
    compat::player_hotfix,
    environment, replay,
    tas::{KeyBindings, KeyboardSemantics, Recording},
};
use serde_json::json;
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};
#[derive(Default)]
struct Field {
    samples: usize,
    nonfinite: usize,
    different: usize,
    missing: usize,
    first: Option<(usize, usize, f64, f64)>,
    last: Option<usize>,
}
impl Field {
    fn add(&mut self, t: usize, idx: usize, a: f64, b: f64) {
        if !a.is_finite() {
            self.nonfinite += 1;
            return;
        }
        self.samples += 1;
        if a != b {
            if !b.is_finite() {
                self.missing += 1;
            }
            if self.last != Some(t) {
                self.different += 1;
            }
            self.first.get_or_insert((t, idx, a, b));
            self.last = Some(t);
        }
    }
    fn report(&self) -> serde_json::Value {
        json!({"samples":self.samples,"ignored_nonfinite":self.nonfinite,"different":self.different,"missing":self.missing,"first":self.first,"last":self.last})
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if !(5..=6).contains(&args.len()) {
        return Err("wide MOVIE NATIVE.csv LIMIT LEVEL [RENDER_FROM]".into());
    }
    // TASSupport compares its incremented frame counter to SkipRenderUntil.
    let render = args
        .get(5)
        .map(|v| v.to_string_lossy().parse::<usize>())
        .transpose()?;
    let first_draw = render.map_or(usize::MAX, |v| v.saturating_sub(1));
    let mut display = render_camera::TargetCamera::default();
    let mut previous = None;
    let limit = args[3].to_string_lossy().parse::<usize>()?;
    let level = args[4].to_string_lossy().parse::<u8>()?;
    if limit == 0 || !(1..=13).contains(&level) {
        return Err("expected a positive frame limit and a level between 1 and 13".into());
    }
    let movie = Recording::decode(&std::fs::read(&args[1])?)?;
    let runtime = GameplayRuntime::Rules;
    let (mut assets, cfg) =
        environment::load_for_headless_runtime(Path::new("assets"), b"..", level, runtime)?;
    player_hotfix::skip_opening(&mut assets)?;
    let (mut sim, _) =
        replay::bootstrap_headless_loaded(assets, cfg, level, runtime, PlayMinionMode::Original)?;
    let inputs = movie.inputs(KeyBindings::default(), KeyboardSemantics::LegacyHeldOnly);
    let mut src = BufReader::with_capacity(128 * 1024, File::open(&args[2])?);
    let mut buf = String::new();
    src.read_line(&mut buf)?;
    let header: Vec<String> = buf
        .trim_end()
        .trim_start_matches('\u{feff}')
        .split(',')
        .map(String::from)
        .collect();
    if header.first().map(String::as_str) != Some("tas_frame0") {
        return Err("expected a zero-based Player trajectory CSV".into());
    }
    let col = |k: &str| {
        header
            .iter()
            .position(|x| x == k)
            .ok_or_else(|| format!("Missing CSV column {k}"))
    };
    let coords = [
        col("pos_x")?,
        col("vel_x")?,
        col("ang_vel_x")?,
        col("energy_points")?,
        col("energy_lives")?,
        col("sr_score")?,
        col("hs_score")?,
    ];
    for (i, name) in ["pos", "vel", "ang_vel"].iter().enumerate() {
        for (j, axis) in ["x", "y", "z"].iter().enumerate() {
            if col(&format!("{name}_{axis}"))? != coords[i] + j {
                return Err(format!("Nonconsecutive {name} columns").into());
            }
        }
    }
    let mates = [
        "ball",
        "cam_mf",
        "cam_pos",
        "cam_orient",
        "cam_orient_ref",
        "cam_target",
        "ingame_cam",
    ];
    let mut matrices = [None; 7];
    for (k, name) in mates.iter().enumerate() {
        let prefix = format!("{name}_matrix_");
        if !header.iter().any(|c| c.starts_with(&prefix)) {
            continue;
        }
        let base = col(&format!("{prefix}00"))?;
        for i in 0..16 {
            if col(&format!("{prefix}{}{}", i / 4, i % 4))? != base + i {
                return Err(format!("Nonconsecutive {name} matrix columns").into());
            }
        }
        matrices[k] = Some(base);
    }
    let names = [
        "scene",
        "velocity",
        "angular",
        "energy",
        "lives",
        "sr",
        "hs",
        "ball",
        "cam_mf",
        "cam_pos",
        "cam_orient",
        "cam_orient_ref",
        "cam_target",
        "ingame_cam",
        "events",
        "ball_kind",
        "physicalized",
    ];
    let objects = [
        ("Cam_MF", 33),
        ("Cam_Pos", 33),
        ("Cam_Orient", 33),
        ("Cam_OrientRef", 33),
        ("Cam_Target", 33),
        ("InGameCam", 35),
    ];
    let mut ids = [None; 6];
    let mut fields: [Field; 17] = std::array::from_fn(|_| Field::default());
    let mut started = None;
    let mut last = None;
    let mut finish = None;
    let mut over = None;
    let mut end = None;
    let mut off = None;
    let mut differences = Vec::new();
    let mut event_trace = Vec::new();
    let idx = [
        col("ball_present")?,
        col("physics_object_index")?,
        col("event")?,
    ];
    let kind = col("ball_name")?;
    let material = |name: &[u8]| match name {
        b"Ball_Paper" => 1.0,
        b"Ball_Wood" => 2.0,
        b"Ball_Stone" => 3.0,
        _ => 4.0,
    };
    for (i, input) in inputs.take(limit).enumerate() {
        buf.clear();
        if src.read_line(&mut buf)? == 0 {
            return Err(format!("Missing raw {i}").into());
        }
        let raw: Vec<&str> = buf.trim_end().split(',').collect();
        let preload = started.is_none()
            && raw.len() + 2 == header.len()
            && raw.get(idx[0]) == Some(&"0")
            && idx.iter().all(|&c| c < raw.len());
        if (!preload && raw.len() != header.len()) || raw[0].parse::<usize>()? != i {
            return Err(format!("Invalid raw {i} cols {}/{}", raw.len(), header.len()).into());
        }
        let native = raw[idx[2]].trim_matches('"');
        let has = |name: &str| native.split('|').any(|s| s == name);
        let present = match raw[idx[0]] {
            "1" => true,
            "0" => false,
            _ => return Err(format!("Invalid ball presence at raw {i}").into()),
        };
        if started.is_none() && present && raw[idx[1]] != "-1" {
            started = Some(i);
        }
        last = Some(i);
        let obs = sim.step_with_observation(&input, ObservationMode::Gameplay)?;
        let events = |name: &str| obs.events.iter().any(|ev| ev.name == name);
        if events("OnLevelFinish") {
            finish = Some(i);
        }
        if events("OnGameOver") {
            over = Some(i);
        }
        if events("OnPreEndLevel") {
            end = Some(i);
        }
        if has("ball_off") {
            off = Some(i);
        }
        let transitions = [
            ("start_level", events("OnStartLevel")),
            ("pause", events("OnPauseLevel")),
            ("unpause", events("OnUnpauseLevel")),
            ("checkpoint_pre", events("OnPreCheckpointReached")),
            ("checkpoint_post", events("OnPostCheckpointReached")),
            ("level_finish", events("OnLevelFinish")),
            (
                "ball_off",
                events("OnBallOff") || (finish.is_none() && events("OnCounterInactive")),
            ),
        ];
        for (j, (flag, actual)) in transitions.into_iter().enumerate() {
            if started.is_none() && j != 0 {
                continue;
            }
            let expected = has(flag);
            fields[14].add(i, j, u8::from(expected) as f64, u8::from(actual) as f64);
            if expected {
                event_trace.push((i, flag));
            }
            if expected != actual && differences.len() < 8 {
                differences.push((i, flag, expected, actual));
            }
        }
        let state = obs.world.as_ref().and_then(|w| w.level.as_ref());
        let player = state.and_then(|l| l.ball_entity);
        let (energy, lives) = state.map(|l| (l.score, l.lives)).unwrap_or_default();
        let velocity = obs.ball.as_ref().map(|b| b.velocity);
        let mut sampled = None;
        if i >= first_draw && matrices[6].is_some() {
            let scene = sim.runtime_state().scene();
            let scene = scene.borrow();
            let mut camera = |index: usize| {
                let (name, class) = objects[index];
                if ids[index].is_none() {
                    ids[index] = scene.find_global(name.as_bytes(), class);
                }
                ids[index]
                    .and_then(|id| scene.matrix(id).ok())
                    .map(|m| m.map(|r| r.map(|x| x as f32)))
            };
            if let (Some(mf), Some(target), Some(view)) = (camera(0), camera(4), camera(5)) {
                let origin = |m: [[f32; 4]; 4]| std::array::from_fn::<_, 3, _>(|j| m[3][j]);
                let (anchor, target) = (origin(mf), origin(target));
                if target == anchor && previous.is_some_and(|(a, t)| a == anchor && t != target) {
                    display = render_camera::TargetCamera::default();
                }
                previous = Some((anchor, target));
                let basis = std::array::from_fn(|r| std::array::from_fn(|c| view[r][c]));
                sampled = Some(display.update(basis, origin(view), target, true).0);
            }
        }
        if started.is_some() {
            let clock = sim.hooks().timer_state();
            for (j, b) in [
                energy as f64,
                lives as f64,
                clock.sr_api_ms as f64,
                sim.hooks().hs_api_score(energy, lives) as f64,
            ]
            .into_iter()
            .enumerate()
            {
                fields[3 + j].add(i, 0, raw[coords[3 + j]].parse::<f64>()?, b);
            }
            let scene = sim.runtime_state().scene();
            let scene = scene.borrow();
            let matrix = player.and_then(|id| scene.matrix(id).ok());
            let expected = if present {
                material(raw[kind].trim_matches('"').as_bytes())
            } else {
                0.0
            };
            let actual = player
                .and_then(|id| scene.object(id).ok())
                .map_or(0.0, |o| material(&o.name));
            fields[15].add(i, 0, expected, actual);
            fields[16].add(
                i,
                0,
                u8::from(present && raw[idx[1]] != "-1") as f64,
                u8::from(velocity.is_some()) as f64,
            );
            if present {
                let mut v = [[f32::NAN; 3]; 3];
                if let Some(m) = &matrix {
                    v[0] = std::array::from_fn(|j| m[3][j] as f32);
                }
                if let (Some(id), Some(b)) = (player, velocity) {
                    v[1] = b;
                    let core = sim.physics_world().body(id)?.integration_state();
                    v[2] = std::array::from_fn(|j| {
                        core.angular_velocity_core[j] + core.angular_velocity_change_core[j]
                    });
                }
                for k in 0..3 {
                    for j in 0..3 {
                        fields[k].add(
                            i,
                            j,
                            raw[coords[k] + j].parse::<f64>()? as f32 as f64,
                            v[k][j] as f64,
                        );
                    }
                }
            }
            for (k, pos) in matrices.iter().enumerate() {
                let Some(offset) = pos else { continue };
                if k == 0 && !present {
                    continue;
                }
                let mat = if k == 0 {
                    matrix
                } else {
                    if ids[k - 1].is_none() {
                        ids[k - 1] =
                            scene.find_global(objects[k - 1].0.as_bytes(), objects[k - 1].1);
                    }
                    ids[k - 1].and_then(|id| scene.matrix(id).ok())
                };
                for j in 0..16 {
                    let a = raw[offset + j].parse::<f64>()? as f32;
                    let b = if k == 6
                        && j / 4 < 3
                        && j % 4 < 3
                        && let Some(basis) = sampled
                    {
                        basis[j / 4][j % 4]
                    } else {
                        mat.as_ref().map_or(f32::NAN, |m| m[j / 4][j % 4] as f32)
                    };
                    fields[7 + k].add(i, j, a as f64, b as f64);
                }
            }
        }
        if over.is_some() || end.is_some() {
            break;
        }
    }
    let absent = names
        .iter()
        .enumerate()
        .filter(|(j, _)| {
            (*j < 7 || *j >= 14 || matrices[*j - 7].is_some()) && fields[*j].samples == 0
        })
        .map(|(_, s)| *s)
        .collect::<Vec<_>>();
    let ok = started.is_some()
        && absent.is_empty()
        && fields.iter().all(|f| f.different == 0)
        && (last == limit.checked_sub(1)
            || over.is_some_and(|i| off == i.checked_sub(2))
            || (end.is_some() && finish.is_some()));
    let report = names
        .into_iter()
        .map(String::from)
        .zip(fields.iter().map(Field::report))
        .collect::<serde_json::Map<String, serde_json::Value>>();
    println!(
        "{}",
        json!({"ok":ok,"render_from":render,"start":started,"last":last,"limit":limit,"game_over":over,"pre_end":end,"finish":finish,"ball_off":off,"fields":report,"absent":absent,"event_trace":event_trace,"event_diffs":differences})
    );
    Ok(())
}
