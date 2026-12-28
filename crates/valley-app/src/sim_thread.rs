//! Dedicated background OS thread owning `ValleyState` and `ValleyWorkspace`.
//!
//! Communicates with the UI/GPU thread via lock-free channels so simulation steps
//! never stall rendering on the RTX 4070.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use valley_core::engine::{
    ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
};
use valley_core::units::{MINUTES_PER_DAY, Minute};

use crate::feed::{News, Reporter};
use crate::groups::{GroupTold, tell};
use crate::plants::PlantsSeen;
use crate::roles::Roles;
use crate::settings::RunSettings;
use crate::snapshot::{
    HistoryCache, LiveSnapshot, StaticWorld, extract_live_snapshot, extract_static_world, take_bed,
};
use crate::story::{Asked, Stories, Story};

/// Simulated minutes per second when the valley runs at the speed of life.
pub const REAL_TIME: f64 = 1.0 / 60.0;

/// How long to simulate before looking at the buttons and the picture again.
const SLICE: Duration = Duration::from_millis(14);
const SLICE_STEP_MIN: i64 = 30;

#[derive(Debug, Clone)]
pub enum SimCommand {
    Start(RunSettings),
    SetPaused(bool),
    StepMinute,
    SetSpeed(f64), // minutes per wall-clock second (`f64::INFINITY` for Max)
    SetFollowed(Option<usize>),
    /// Which story to send, and to keep sending as it goes on.
    SetStory(Asked),
    /// Fast-forward directly to `target_days` plus optional `extra_minutes` (used by `--screenshot` mode).
    FastForwardDays {
        days: u32,
        extra_minutes: i64,
    },
    Shutdown,
}

pub enum SimMessage {
    Status(String),
    WorldReady {
        world: Box<StaticWorld>,
        snapshot: Box<LiveSnapshot>,
    },
    Snapshot(Box<LiveSnapshot>),
    News(Vec<News>),
    Story(Story),
    Groups(Vec<GroupTold>),
    FastForwardDone(Box<LiveSnapshot>),
    Error(String),
}

pub struct SimHandle {
    pub tx: Sender<SimCommand>,
    pub rx: Receiver<SimMessage>,
    thread: Option<JoinHandle<()>>,
}

impl SimHandle {
    pub fn spawn(initial: RunSettings, start_paused: bool, initial_speed_min_per_sec: f64) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (msg_tx, msg_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("valley-sim".to_string())
            .spawn(move || {
                sim_worker_loop(
                    cmd_rx,
                    msg_tx,
                    initial,
                    start_paused,
                    initial_speed_min_per_sec,
                );
            })
            .expect("spawn valley-sim thread");
        Self {
            tx: cmd_tx,
            rx: msg_rx,
            thread: Some(thread),
        }
    }

    pub fn send(&self, cmd: SimCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(SimCommand::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SimHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ActiveSim {
    half_cm: f32,
    state: ValleyState,
    workspace: ValleyWorkspace,
    history: HistoryCache,
    /// Plant states as last sent to the viewer.
    plants_seen: PlantsSeen,
    reporter: Reporter,
    stories: Stories,
    roles: Roles,
}

impl ActiveSim {
    fn advance(&mut self, target: Minute) {
        advance_valley_with_cache(&mut self.state, target, &mut self.workspace);
        self.reporter.read(&self.state, self.half_cm);
        self.stories.read(&self.state);
        for event in &self.state.last_interval {
            self.roles.note(event);
        }
    }

    fn picture(&mut self, followed_id: Option<usize>, days_per_sec: f64) -> LiveSnapshot {
        let mut snap = extract_live_snapshot(
            &self.state,
            self.half_cm,
            followed_id,
            days_per_sec,
            &mut self.history,
            &mut self.plants_seen,
        );
        if let Some(followed) = &mut snap.followed {
            followed.mostly = self.roles.mostly(followed.id);
        }
        snap
    }

    fn send_story(&self, asked: Asked, msg_tx: &Sender<SimMessage>) {
        if let Some(story) = self.stories.tell_asked(&self.state, asked, self.half_cm) {
            let _ = msg_tx.send(SimMessage::Story(story));
        }
    }

    fn send_groups(&self, msg_tx: &Sender<SimMessage>) {
        let _ = msg_tx.send(SimMessage::Groups(tell(&self.state, &self.stories)));
    }

    /// Goes on for `minutes`, or as far as it gets in one slice of time, so that pictures and
    /// buttons do not wait for a whole day.
    fn advance_a_slice(&mut self, minutes: i64) {
        let start = Instant::now();
        let end = self.state.minute.0.saturating_add(minutes);
        while self.state.minute.0 < end && start.elapsed() < SLICE {
            self.advance(Minute(end.min(self.state.minute.0 + SLICE_STEP_MIN)));
        }
    }
}

fn build_sim(run_id: u64, settings: RunSettings) -> Result<(ActiveSim, StaticWorld), String> {
    let cfg = settings.to_valley_config()?;
    let mut state = create_valley_with_shore(cfg, true)
        .map_err(|e| format!("Failed to generate valley: {}", e.0))?;
    let bed = take_bed(&mut state);
    state.record_events = true;
    let workspace = ValleyWorkspace::for_valley(&state);
    let world = extract_static_world(run_id, &state, bed);
    let half_cm = state.config.valley_size_cm.0.max(1) as f32 * 0.5;
    let plants_seen = PlantsSeen::new(&state);
    let reporter = Reporter::new(&state);
    let stories = Stories::new(&state);
    Ok((
        ActiveSim {
            half_cm,
            state,
            workspace,
            history: HistoryCache::default(),
            plants_seen,
            reporter,
            stories,
            roles: Roles::default(),
        },
        world,
    ))
}

fn load_run(
    msg_tx: &Sender<SimMessage>,
    id: u64,
    settings: RunSettings,
    followed_id: Option<usize>,
    sim_slot: &mut Option<ActiveSim>,
) {
    let _ = msg_tx.send(SimMessage::Status(format!(
        "Generating {} km valley (seed {}, {} founders)...",
        settings.world_km, settings.seed, settings.founders
    )));
    match build_sim(id, settings) {
        Ok((mut active, world)) => {
            let snap = active.picture(followed_id, 0.0);
            let _ = msg_tx.send(SimMessage::WorldReady {
                world: Box::new(world),
                snapshot: Box::new(snap),
            });
            active.send_groups(msg_tx);
            *sim_slot = Some(active);
        }
        Err(err) => {
            let _ = msg_tx.send(SimMessage::Error(err));
        }
    }
}

fn sim_worker_loop(
    cmd_rx: Receiver<SimCommand>,
    msg_tx: Sender<SimMessage>,
    initial: RunSettings,
    start_paused: bool,
    initial_speed: f64,
) {
    let mut paused = start_paused;
    let mut speed_min_per_sec = initial_speed.max(REAL_TIME);
    let mut followed_id: Option<usize> = None;
    let mut asked = Asked::Nothing;
    let mut run_id: u64 = 1;
    let mut sim: Option<ActiveSim> = None;
    let mut minute_accum = 0.0_f64;
    let mut ewma_days_per_sec = 0.0_f64;

    load_run(&msg_tx, run_id, initial, followed_id, &mut sim);
    let mut last_tick = Instant::now();
    let mut last_emit = Instant::now();
    let mut last_story = Instant::now();

    loop {
        let mut shutdown = false;
        let mut emit_now = false;
        let mut fast_forward: Option<(u32, i64)> = None;

        // Drain pending commands first; block briefly when paused to stay idle.
        if paused || sim.is_none() {
            match cmd_rx.recv_timeout(Duration::from_millis(20)) {
                Ok(cmd) => match cmd {
                    SimCommand::Start(settings) => {
                        run_id += 1;
                        followed_id = None;
                        asked = Asked::Nothing;
                        minute_accum = 0.0;
                        ewma_days_per_sec = 0.0;
                        load_run(&msg_tx, run_id, settings, followed_id, &mut sim);
                        last_tick = Instant::now();
                        last_emit = Instant::now();
                    }
                    SimCommand::SetPaused(p) => {
                        paused = p;
                        last_tick = Instant::now();
                    }
                    SimCommand::StepMinute => {
                        if let Some(active) = sim.as_mut() {
                            let target = Minute(active.state.minute.0 + 1);
                            active.advance(target);
                            emit_now = true;
                        }
                    }
                    SimCommand::SetSpeed(s) => {
                        speed_min_per_sec = if s.is_infinite() {
                            f64::INFINITY
                        } else {
                            s.max(REAL_TIME)
                        };
                        minute_accum = minute_accum.fract();
                    }
                    SimCommand::SetFollowed(f) => {
                        followed_id = f;
                        emit_now = true;
                    }
                    SimCommand::SetStory(what) => {
                        asked = what;
                        emit_now = true;
                    }
                    SimCommand::FastForwardDays {
                        days,
                        extra_minutes,
                    } => fast_forward = Some((days, extra_minutes)),
                    SimCommand::Shutdown => shutdown = true,
                },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => shutdown = true,
            }
        }

        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                SimCommand::Start(settings) => {
                    run_id += 1;
                    followed_id = None;
                    asked = Asked::Nothing;
                    minute_accum = minute_accum.fract();
                    ewma_days_per_sec = 0.0;
                    load_run(&msg_tx, run_id, settings, followed_id, &mut sim);
                    last_tick = Instant::now();
                    last_emit = Instant::now();
                }
                SimCommand::SetPaused(p) => {
                    paused = p;
                    last_tick = Instant::now();
                }
                SimCommand::StepMinute => {
                    if let Some(active) = sim.as_mut() {
                        let target = Minute(active.state.minute.0 + 1);
                        active.advance(target);
                        emit_now = true;
                    }
                }
                SimCommand::SetSpeed(s) => {
                    speed_min_per_sec = if s.is_infinite() {
                        f64::INFINITY
                    } else {
                        s.max(REAL_TIME)
                    };
                    minute_accum = 0.0;
                }
                SimCommand::SetFollowed(f) => {
                    followed_id = f;
                    emit_now = true;
                }
                SimCommand::SetStory(what) => {
                    asked = what;
                    emit_now = true;
                }
                SimCommand::FastForwardDays {
                    days,
                    extra_minutes,
                } => fast_forward = Some((days, extra_minutes)),
                SimCommand::Shutdown => {
                    shutdown = true;
                    break;
                }
            }
        }

        if shutdown {
            break;
        }

        if let Some((days, extra_minutes)) = fast_forward
            && let Some(active) = sim.as_mut()
        {
            let target_min =
                active.state.minute.0 + i64::from(days) * MINUTES_PER_DAY + extra_minutes;
            let t0 = Instant::now();
            while active.state.minute.0 < target_min {
                let step = (target_min - active.state.minute.0).min(MINUTES_PER_DAY);
                let next_min = Minute(active.state.minute.0 + step);
                active.advance(next_min);
            }
            let wall = t0.elapsed().as_secs_f64().max(1e-6);
            ewma_days_per_sec = f64::from(days) / wall;
            let snap = active.picture(followed_id, ewma_days_per_sec);
            let _ = msg_tx.send(SimMessage::News(active.reporter.take()));
            active.send_story(asked, &msg_tx);
            active.send_groups(&msg_tx);
            let _ = msg_tx.send(SimMessage::FastForwardDone(Box::new(snap)));
            last_tick = Instant::now();
            last_emit = Instant::now();
            continue;
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f64().clamp(0.0, 0.1);
        last_tick = now;

        if !paused && let Some(active) = sim.as_mut() {
            let step_start = Instant::now();
            let before_min = active.state.minute.0;
            if speed_min_per_sec.is_infinite() {
                active.advance_a_slice(i64::MAX);
            } else {
                minute_accum += dt * speed_min_per_sec;
                let whole = minute_accum.floor() as i64;
                if whole >= 1 {
                    active.advance_a_slice(whole);
                    minute_accum -= (active.state.minute.0 - before_min) as f64;
                    // Avoid runaway backlog if simulation can't keep up with requested speed.
                    if step_start.elapsed() > SLICE {
                        minute_accum = minute_accum.min((speed_min_per_sec * 0.1).max(2.0));
                    }
                }
            }
            let delta_min = active.state.minute.0 - before_min;
            if delta_min > 0 {
                let wall = step_start.elapsed().as_secs_f64().max(dt).max(1e-6);
                let inst_dps = (delta_min as f64 / MINUTES_PER_DAY as f64) / wall;
                ewma_days_per_sec = if ewma_days_per_sec <= 0.0 {
                    inst_dps
                } else {
                    0.82 * ewma_days_per_sec + 0.18 * inst_dps
                };
            }
        }

        let should_emit = emit_now || (!paused && last_emit.elapsed() >= Duration::from_millis(33));
        if should_emit && let Some(active) = sim.as_mut() {
            let snap = active.picture(followed_id, ewma_days_per_sec);
            let _ = msg_tx.send(SimMessage::News(active.reporter.take()));
            // Nobody reads a story again thirty times a second.
            if emit_now || last_story.elapsed() >= Duration::from_millis(250) {
                active.send_story(asked, &msg_tx);
                active.send_groups(&msg_tx);
                last_story = Instant::now();
            }
            let _ = msg_tx.send(SimMessage::Snapshot(Box::new(snap)));
            last_emit = Instant::now();
        }
        if !paused && speed_min_per_sec < MINUTES_PER_DAY as f64 {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the simulation thread spends on each update of the picture, at a slow and a fast speed.
    /// `cargo test --release -p valley-app playback_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement"]
    fn playback_cost() {
        let (mut sim, _world) = build_sim(1, RunSettings::default()).expect("valley");
        sim.advance(Minute(12 * 60));
        for (name, minutes) in [("1 hour/s", 2), ("1 day/s", 48), ("1 month/s", 1_440)] {
            let (mut advance, mut snapshot) = (Vec::new(), Vec::new());
            let mut plants = 0;
            for _ in 0..90 {
                let start = Instant::now();
                sim.advance(Minute(sim.state.minute.0 + minutes));
                advance.push(start.elapsed());
                let start = Instant::now();
                let snap = extract_live_snapshot(
                    &sim.state,
                    sim.half_cm,
                    None,
                    0.0,
                    &mut sim.history,
                    &mut sim.plants_seen,
                );
                snapshot.push(start.elapsed());
                plants = plants.max(snap.plant_changes.len());
                sim.reporter.take();
            }
            let mean = |times: &[Duration]| times.iter().sum::<Duration>() / times.len() as u32;
            println!(
                "{name}: {:.1?} to simulate and {:.1?} to describe each update; at most {plants} plants changed at once",
                mean(&advance),
                mean(&snapshot)
            );
        }
    }

    #[test]
    fn worker_starts_steps_follows_and_shuts_down() {
        let settings = RunSettings {
            seed: 42,
            days_per_year: 8,
            world_km: 1,
            founders: 6,
            scattered: true,
        };
        let mut handle = SimHandle::spawn(settings, true, 60.0);

        let mut got_world = false;
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if let Ok(msg) = handle.rx.recv_timeout(Duration::from_millis(100)) {
                match msg {
                    SimMessage::WorldReady { world, snapshot } => {
                        assert!(!world.terrain.mesh.corners.is_empty());
                        assert_eq!(snapshot.living, 6);
                        got_world = true;
                        break;
                    }
                    SimMessage::Error(e) => panic!("worker error: {e}"),
                    _ => {}
                }
            }
        }
        assert!(got_world, "timed out waiting for WorldReady");

        handle.send(SimCommand::SetFollowed(Some(0)));
        handle.send(SimCommand::StepMinute);
        let mut got_step = false;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(SimMessage::Snapshot(snap)) =
                handle.rx.recv_timeout(Duration::from_millis(100))
                && snap.minute >= 1
                && snap.followed.as_ref().is_some_and(|f| f.id == 0)
            {
                got_step = true;
                break;
            }
        }
        assert!(got_step, "timed out waiting for stepped snapshot");
        handle.shutdown();
    }
}
