//! What is heard: real recordings, played from what the simulation has and the picture shows.
//!
//! - Surroundings are loops that swell and fade: wind while trees stand round the listener, the lake
//!   or a stream while its edge is near, a fire while it burns, birds and crickets by season and hour.
//! - Single sounds belong to one moment: the axe reaching the trunk, a foot reaching the ground, a
//!   stag in rut roaring. They are heard while time runs slowly enough to follow the movement.
//!
//! To add a sound: put the recording in `assets/sounds` (and in its `SOURCES.md`), give it a line in
//! [`Sound`] and in [`recording`], and say when it plays: [`strike_of`] for work, [`CALLS`] for birds,
//! [`Hearing::surroundings`] for loops such as rain.
//!
//! The listener is the camera. Nothing here reaches the simulation, and without a sound device it all
//! stays silent.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use glam::{Vec2, Vec3};
use kira::backend::{Backend, DefaultBackend};
use kira::effect::compressor::CompressorBuilder;
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, Panning, Tween};
use valley_core::deer::{Doing, Species};
use valley_core::places::TreeKind;
use valley_core::tasks::TaskKind;
use valley_core::units::{Minute, PointCm};

use crate::camera::Camera;
use crate::people::{Act, Carrying, Figure};
use crate::renderer::{FrameScratch, water_depth_m};
use crate::season::{sun_at, year_fraction};
use crate::snapshot::{LiveSnapshot, StaticWorld};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sound {
    // Surroundings.
    Wind,
    Shore,
    Stream,
    Fire,
    DawnBirds,
    Crickets,
    // Single sounds.
    StepOnEarth,
    StepOnLeaves,
    StepInWater,
    Chop,
    Stone,
    Sticks,
    Scrape,
    Splash,
    Blackbird,
    Robin,
    Chaffinch,
    Chiffchaff,
    GreatTit,
    Cuckoo,
    Woodpecker,
    Raven,
    Owl,
    Roar,
    Bark,
}

const SURROUNDINGS: [Sound; 6] = [
    Sound::Wind,
    Sound::Shore,
    Sound::Stream,
    Sound::Fire,
    Sound::DawnBirds,
    Sound::Crickets,
];

struct Recording {
    /// Takes of the same thing, one of which is played each time.
    takes: &'static [&'static [u8]],
    /// Loudness against the recording, which is itself made as loud as the others of its sort.
    gain: f32,
    /// Full loudness up to here, and nothing from there.
    near_m: f32,
    far_m: f32,
}

macro_rules! takes {
    ($($file:literal),*) => {
        &[$(include_bytes!(concat!("../assets/sounds/", $file, ".ogg"))),*]
    };
}

fn recording(sound: Sound) -> Recording {
    let (takes, gain, near_m, far_m): (&'static [&'static [u8]], _, _, _) = match sound {
        // How loud these are is worked out where they are placed.
        Sound::Wind => (takes!["wind"], 0.50, 1.0, 2.0),
        Sound::DawnBirds => (takes!["dawn-birds"], 0.45, 1.0, 2.0),
        Sound::Crickets => (takes!["crickets"], 0.25, 1.0, 2.0),
        Sound::Shore => (takes!["shore"], 0.85, 6.0, 90.0),
        Sound::Stream => (takes!["stream"], 0.55, 4.0, 60.0),
        Sound::Fire => (takes!["fire"], 0.70, 3.0, 45.0),

        Sound::StepOnEarth => (
            takes![
                "step-earth-1",
                "step-earth-2",
                "step-earth-3",
                "step-earth-4"
            ],
            0.22,
            4.0,
            35.0,
        ),
        Sound::StepOnLeaves => (
            takes![
                "step-leaves-1",
                "step-leaves-2",
                "step-leaves-3",
                "step-leaves-4"
            ],
            0.28,
            4.0,
            45.0,
        ),
        Sound::StepInWater => (
            takes![
                "step-water-1",
                "step-water-2",
                "step-water-3",
                "step-water-4"
            ],
            0.35,
            4.0,
            50.0,
        ),
        Sound::Chop => (
            takes!["chop-1", "chop-2", "chop-3", "chop-4"],
            0.90,
            6.0,
            250.0,
        ),
        Sound::Stone => (takes!["stone-1", "stone-2", "stone-3"], 0.60, 4.0, 120.0),
        Sound::Sticks => (takes!["sticks-1", "sticks-2", "sticks-3"], 0.25, 4.0, 70.0),
        Sound::Scrape => (takes!["scrape-1", "scrape-2", "scrape-3"], 0.30, 3.0, 40.0),
        Sound::Splash => (takes!["splash-1", "splash-2", "splash-3"], 0.60, 4.0, 80.0),

        Sound::Blackbird => (
            takes!["blackbird-1", "blackbird-2", "blackbird-3"],
            0.55,
            10.0,
            160.0,
        ),
        Sound::Robin => (takes!["robin"], 0.40, 10.0, 120.0),
        Sound::Chaffinch => (takes!["chaffinch-1", "chaffinch-2"], 0.45, 10.0, 140.0),
        Sound::Chiffchaff => (takes!["chiffchaff-1", "chiffchaff-2"], 0.40, 10.0, 130.0),
        Sound::GreatTit => (takes!["great-tit-1", "great-tit-2"], 0.45, 10.0, 140.0),
        Sound::Cuckoo => (takes!["cuckoo"], 0.55, 15.0, 260.0),
        Sound::Woodpecker => (takes!["woodpecker-1", "woodpecker-2"], 0.55, 15.0, 260.0),
        Sound::Raven => (takes!["raven-1", "raven-2"], 0.55, 15.0, 260.0),
        Sound::Owl => (takes!["owl-1", "owl-2"], 0.55, 15.0, 260.0),
        Sound::Roar => (takes!["roar-1", "roar-2"], 0.90, 12.0, 400.0),
        Sound::Bark => (takes!["bark-1", "bark-2"], 0.80, 10.0, 260.0),
    };
    Recording {
        takes,
        gain,
        near_m,
        far_m,
    }
}

// ---- How loud and from where ---------------------------------------------------------------------

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Half as loud at twice the distance, and gone at `far`.
fn loudness(away: f32, near: f32, far: f32) -> f32 {
    near / away.max(near) * (1.0 - smoothstep(0.55, 1.0, away / far))
}

/// Where sound is heard from.
#[derive(Debug, Clone, Copy)]
struct Ear {
    at: Vec3,
    right: Vec3,
}

/// How far along the way from what is looked at to the camera the ear is. The camera is 44 m from a
/// person looked at closely, where no step or fire could be heard.
const EAR_BACK: f32 = 0.25;

impl Ear {
    fn of(camera: &Camera) -> Self {
        Self {
            at: camera.target.lerp(camera.eye(), EAR_BACK),
            right: Vec3::new(camera.yaw.cos(), 0.0, -camera.yaw.sin()),
        }
    }

    /// -1 at the left, 1 at the right. Never all the way to one side: a real sound reaches both ears.
    fn side(&self, from: Vec3) -> f32 {
        let way = from - self.at;
        0.8 * way.dot(self.right) / way.length().max(4.0)
    }
}

/// Loudness and side of a sound that comes from many places: as loud as the loudest of them, from
/// where most of it comes.
fn together(parts: impl Iterator<Item = (f32, f32)>) -> (f32, f32) {
    let (mut most, mut all, mut sides) = (0.0_f32, 0.0, 0.0);
    for (gain, side) in parts {
        most = most.max(gain);
        all += gain * gain;
        sides += gain * gain * side;
    }
    (most, if all > 0.0 { sides / all } else { 0.0 })
}

/// 1 up to `slow` simulated seconds a second, 0 from `fast`.
fn slows(pace: f32, slow: f32, fast: f32) -> f32 {
    1.0 - ((pace.max(slow) / slow).ln() / (fast / slow).ln()).min(1.0)
}

/// How much of single sounds is heard: all up to a minute a second, less at ten, none at an hour.
fn single_share(pace: f32) -> f32 {
    slows(pace, 60.0, 3_600.0)
}

/// How much of the surroundings is heard: all up to ten minutes a second, none from a day.
fn around_share(pace: f32) -> f32 {
    slows(pace, 600.0, 86_400.0)
}

// ---- Moments of a movement -----------------------------------------------------------------------

/// Someone's movement as it was in the picture before.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    task: Option<TaskKind>,
    cycle: f32,
    strides: f32,
    thrust: Option<f32>,
}

impl Seen {
    fn of(f: &Figure) -> Self {
        Self {
            task: f.task,
            cycle: f.motion.cycle,
            strides: f.motion.strides,
            thrust: f.with.thrust,
        }
    }
}

/// The part of a repeat at which work is heard.
struct Strike {
    sound: Sound,
    at: f32,
    /// Work in spells of so many repeats is heard in the first so many of them.
    spell: Option<(f32, f32)>,
}

/// What is heard of a task, from the poses in `people.rs`. `pause` is the one of `Motion`.
fn strike_of(task: TaskKind, with: &Carrying, pause: bool) -> Option<Strike> {
    let (sound, at, spell) = match task {
        TaskKind::Cut => (Sound::Chop, 0.68, Some((15.0, 12.0))),
        TaskKind::Make | TaskKind::Knap => (Sound::Stone, 0.50, Some((14.0, 9.0))),
        // The hand is down and takes hold.
        TaskKind::Gather => (Sound::Sticks, 0.46, None),
        TaskKind::Tidy if !pause => (Sound::Sticks, 0.46, None),
        TaskKind::Skins if !with.rubbing => (Sound::Scrape, 0.50, None),
        TaskKind::Strip if with.peeled_m > 0.0 => (Sound::Scrape, 0.05, None),
        TaskKind::Shape => match with.act {
            Act::ScrapeASpear | Act::ScrapeABow | Act::ScrapeAnArrow => (Sound::Scrape, 0.05, None),
            Act::CutAPole => (Sound::Scrape, 0.25, None),
            _ => return None,
        },
        _ => return None,
    };
    Some(Strike { sound, at, spell })
}

/// Whether a movement that went on from `was` to `now` passed `at` in one of its repeats.
fn passed(was: f32, now: f32, at: f32) -> bool {
    now > was && now - was < 0.5 && (now - at).floor() > (was - at).floor()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    Step,
    Work(Sound),
}

/// What is heard of someone between two pictures.
fn heard_of(was: &Seen, f: &Figure) -> Option<Heard> {
    if was.task != f.task || f.carried_by.is_some() {
        return None;
    }
    let m = &f.motion;
    if f.with.bathes.is_some_and(|b| b.strokes) {
        return passed(was.cycle, m.cycle, 0.75).then_some(Heard::Work(Sound::Splash));
    }
    if m.moving {
        // The left foot comes down at whole strides and the right one halfway.
        return passed(was.strides * 2.0, m.strides * 2.0, 0.0).then_some(Heard::Step);
    }
    if f.task == Some(TaskKind::Fish) {
        let lands = if f.with.spear {
            crate::people::LANDS_AT
        } else {
            0.12
        };
        let now = f.with.thrust?;
        return (was.thrust.unwrap_or(0.0) < lands && now >= lands)
            .then_some(Heard::Work(Sound::Splash));
    }
    let strike = strike_of(f.task?, &f.with, m.pause)?;
    let working = strike
        .spell
        .is_none_or(|(whole, busy)| m.cycle.rem_euclid(whole) < busy);
    (working && passed(was.cycle, m.cycle, strike.at)).then_some(Heard::Work(strike.sound))
}

// ---- Birds ---------------------------------------------------------------------------------------

/// Parts of a day by the height of the sun.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hours {
    dawn: f32,
    day: f32,
    dusk: f32,
    night: f32,
}

/// Shares of the hours when the sine of the sun's height is `up`.
fn hours_at(up: f32, morning: bool) -> Hours {
    let low = smoothstep(-0.20, -0.08, up) * (1.0 - smoothstep(0.12, 0.30, up));
    Hours {
        dawn: if morning { low } else { 0.0 },
        day: smoothstep(0.05, 0.25, up),
        dusk: if morning { 0.0 } else { low },
        night: 1.0 - smoothstep(-0.20, -0.08, up),
    }
}

impl Hours {
    fn of(self, [dawn, day, dusk, night]: [f32; 4]) -> f32 {
        self.dawn * dawn + self.day * day + self.dusk * dusk + self.night * night
    }
}

/// When one sort of bird calls.
struct Call {
    sound: Sound,
    /// From and to, as shares of the year since the spring equinox. It may go over the end.
    year: [f32; 2],
    /// Calls a minute at dawn, by day, at dusk and by night, with enough trees about.
    a_minute: [f32; 4],
}

const CALLS: [Call; 9] = [
    Call {
        sound: Sound::Blackbird,
        year: [0.95, 0.33],
        a_minute: [3.0, 0.5, 3.0, 0.0],
    },
    Call {
        sound: Sound::Robin,
        year: [0.45, 0.28],
        a_minute: [2.0, 0.5, 2.0, 0.0],
    },
    Call {
        sound: Sound::Chaffinch,
        year: [0.97, 0.30],
        a_minute: [1.5, 2.5, 0.5, 0.0],
    },
    Call {
        sound: Sound::Chiffchaff,
        year: [0.02, 0.32],
        a_minute: [1.0, 1.5, 0.3, 0.0],
    },
    Call {
        sound: Sound::GreatTit,
        year: [0.85, 0.20],
        a_minute: [1.5, 1.5, 0.2, 0.0],
    },
    Call {
        sound: Sound::Cuckoo,
        year: [0.09, 0.26],
        a_minute: [1.0, 0.7, 0.5, 0.0],
    },
    Call {
        sound: Sound::Woodpecker,
        year: [0.80, 0.12],
        a_minute: [1.0, 0.7, 0.0, 0.0],
    },
    Call {
        sound: Sound::Raven,
        year: [0.50, 0.05],
        a_minute: [0.3, 0.6, 0.2, 0.0],
    },
    Call {
        sound: Sound::Owl,
        year: [0.45, 0.10],
        a_minute: [0.0, 0.0, 0.7, 1.2],
    },
];

fn in_year([from, to]: [f32; 2], year: f32) -> bool {
    if from <= to {
        (from..to).contains(&year)
    } else {
        year >= from || year < to
    }
}

/// How full the wood is of song: from March to July, most before sunrise.
fn song_share(year: f32, hours: Hours) -> f32 {
    let spring =
        smoothstep(-0.06, 0.08, (year + 0.5).fract() - 0.5) * (1.0 - smoothstep(0.26, 0.36, year));
    spring * hours.of([1.0, 0.35, 0.55, 0.0]).min(1.0)
}

/// Crickets sing in the warm nights from July to September.
fn cricket_share(year: f32, hours: Hours) -> f32 {
    smoothstep(0.26, 0.34, year)
        * (1.0 - smoothstep(0.46, 0.54, year))
        * hours.of([0.3, 0.0, 0.8, 1.0]).min(1.0)
}

/// How much wind trees catch: bare ones less than half as much as in summer. Pines keep their needles.
fn leaf_share(tree: TreeKind, year: f32) -> f32 {
    if tree == TreeKind::Pine {
        return 1.0;
    }
    0.4 + 0.6 * smoothstep(0.03, 0.14, year) * (1.0 - smoothstep(0.56, 0.68, year))
}

/// Fallen leaves lie under broad-leaved trees until the green comes up through them.
fn leaves_lie(year: f32) -> bool {
    in_year([0.55, 0.12], year)
}

// ---- Voices --------------------------------------------------------------------------------------

/// Single sounds at once.
const MOST_VOICES: usize = 14;

#[derive(Debug, PartialEq, Eq)]
enum Room {
    Free,
    /// In place of this one, which is further away.
    For(usize),
    None,
}

/// Whether a sound `new` metres away can be heard besides the ones that are playing.
fn room_among(playing: impl ExactSizeIterator<Item = f32>, new: f32) -> Room {
    if playing.len() < MOST_VOICES {
        return Room::Free;
    }
    match playing.enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((i, away)) if away > new => Room::For(i),
        _ => Room::None,
    }
}

fn tween(seconds: f32) -> Tween {
    Tween {
        duration: Duration::from_secs_f32(seconds),
        ..Tween::default()
    }
}

fn decibels(gain: f32) -> Decibels {
    Decibels((20.0 * gain.max(1e-6).log10()).max(Decibels::SILENCE.0))
}

/// Random numbers for what is heard only.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

struct Voice {
    handle: StaticSoundHandle,
    sound: Sound,
    from: Vec3,
    gain: f32,
}

struct Loop {
    handle: StaticSoundHandle,
    playing: bool,
}

/// All recordings, ready to play.
type Takes = BTreeMap<Sound, Vec<StaticSoundData>>;

fn all_sounds() -> impl Iterator<Item = Sound> {
    let single = [
        Sound::StepOnEarth,
        Sound::StepOnLeaves,
        Sound::StepInWater,
        Sound::Chop,
        Sound::Stone,
        Sound::Sticks,
        Sound::Scrape,
        Sound::Splash,
        Sound::Roar,
        Sound::Bark,
    ];
    SURROUNDINGS
        .into_iter()
        .chain(single)
        .chain(CALLS.iter().map(|c| c.sound))
}

fn unpack() -> Takes {
    all_sounds()
        .map(|sound| {
            let takes = recording(sound).takes.iter().map(|bytes| {
                StaticSoundData::from_cursor(Cursor::new(*bytes)).expect("a built-in recording")
            });
            (sound, takes.collect())
        })
        .collect()
}

/// Plays the recordings.
struct Player<B: Backend> {
    manager: AudioManager<B>,
    takes: Takes,
    last_take: BTreeMap<Sound, usize>,
    loops: BTreeMap<Sound, Loop>,
    voices: Vec<Voice>,
    dice: Dice,
}

impl<B: Backend> Player<B> {
    fn new(mut settings: AudioManagerSettings<B>, takes: Takes) -> Result<Self, B::Error> {
        // Many strokes at once are held back instead of cut off. One by one, nothing is this loud.
        settings.main_track_builder = settings.main_track_builder.with_effect(
            CompressorBuilder::new()
                .threshold(-6.0)
                .ratio(20.0)
                .attack_duration(Duration::from_millis(1))
                .release_duration(Duration::from_millis(150)),
        );
        Ok(Self {
            manager: AudioManager::new(settings)?,
            takes,
            last_take: BTreeMap::new(),
            loops: BTreeMap::new(),
            voices: Vec::new(),
            dice: Dice(0x9e37_79b9),
        })
    }

    fn set_volume(&mut self, gain: f32) {
        self.manager
            .main_track()
            .set_volume(decibels(gain), tween(0.08));
    }

    /// Bring a loop to this loudness and side, smoothly.
    fn surround(&mut self, sound: Sound, gain: f32, side: f32) {
        let gain = gain * recording(sound).gain;
        let on = gain > 0.002;
        if on && !self.loops.contains_key(&sound) {
            // Each run through starts somewhere else.
            let take = &self.takes[&sound][0];
            let start = f64::from(self.dice.roll()) * take.duration().as_secs_f64();
            let data = take
                .loop_region(..)
                .start_position(start)
                .volume(Decibels::SILENCE);
            if let Ok(handle) = self.manager.play(data) {
                let playing = true;
                self.loops.insert(sound, Loop { handle, playing });
            }
        }
        let Some(l) = self.loops.get_mut(&sound) else {
            return;
        };
        if on {
            l.handle.set_volume(decibels(gain), tween(0.35));
            l.handle.set_panning(Panning(side), tween(0.35));
        }
        if on != l.playing {
            l.playing = on;
            if on {
                l.handle.resume(tween(0.5));
            } else {
                l.handle.pause(tween(0.5));
            }
        }
    }

    /// Play a sound once, if it is loud enough there and not too many nearer ones play.
    fn play(&mut self, ear: Ear, sound: Sound, from: Vec3, share: f32) {
        let r = recording(sound);
        let away = from.distance(ear.at);
        let gain = share * r.gain * (0.85 + 0.3 * self.dice.roll());
        let heard = gain * loudness(away, r.near_m, r.far_m);
        if heard < 0.003 {
            return;
        }
        self.voices
            .retain(|v| v.handle.state() != PlaybackState::Stopped);
        match room_among(self.voices.iter().map(|v| v.from.distance(ear.at)), away) {
            Room::Free => {}
            Room::For(i) => self.voices.swap_remove(i).handle.stop(tween(0.05)),
            Room::None => return,
        }

        let takes = &self.takes[&sound];
        let last = self.last_take.get(&sound).copied();
        let mut take = (self.dice.roll() * takes.len() as f32) as usize;
        if last == Some(take) {
            take = (take + 1) % takes.len();
        }
        self.last_take.insert(sound, take);
        // Work is never quite the same twice; an animal keeps its own voice.
        let vary = if sound >= Sound::Blackbird {
            0.03
        } else {
            0.12
        };
        let data = takes[take]
            .volume(decibels(heard))
            .panning(Panning(ear.side(from)))
            .playback_rate(f64::from(1.0 + vary * (self.dice.roll() - 0.5)));
        if let Ok(handle) = self.manager.play(data) {
            self.voices.push(Voice {
                handle,
                sound,
                from,
                gain,
            });
        }
    }

    /// Keep what is playing in its place while the listener moves.
    fn follow(&mut self, ear: Ear) {
        for v in &mut self.voices {
            let r = recording(v.sound);
            let heard = v.gain * loudness(v.from.distance(ear.at), r.near_m, r.far_m);
            v.handle.set_volume(decibels(heard), tween(0.12));
            v.handle.set_panning(Panning(ear.side(v.from)), tween(0.12));
        }
    }

    fn hush(&mut self) {
        for mut v in self.voices.drain(..) {
            v.handle.stop(tween(0.25));
        }
    }
}

// ---- The valley ----------------------------------------------------------------------------------

/// What there is to hear in one picture.
pub struct Scene<'a> {
    pub world: &'a StaticWorld,
    pub snap: &'a LiveSnapshot,
    pub people: &'a FrameScratch,
    pub camera: &'a Camera,
    pub minute: f64,
    /// Simulated seconds in a second of watching.
    pub pace: f32,
    pub dt: f32,
    pub paused: bool,
}

/// Seconds between looks at everything that changes slowly.
const LOOK_S: f32 = 0.1;
/// Someone's steps or strokes never follow each other faster than this.
const GAP_S: f32 = 0.16;
/// People further off are not listened to.
const LISTEN_M: f32 = 250.0;

/// What was heard and seen before.
#[derive(Default)]
struct Hearing {
    seen: BTreeMap<usize, (Seen, f32)>,
    /// Roe deer that were running.
    ran: BTreeMap<u32, bool>,
    clock: f32,
    looked: f32,
}

impl Hearing {
    fn listen<B: Backend>(&mut self, player: &mut Player<B>, scene: &Scene<'_>) {
        self.clock += scene.dt;
        let ear = Ear::of(scene.camera);
        let look = self.clock - self.looked >= LOOK_S;
        let since = self.clock - self.looked;
        if look {
            self.looked = self.clock;
            let share = if scene.paused {
                0.0
            } else {
                around_share(scene.pace)
            };
            self.surroundings(player, scene, ear, share);
            player.follow(ear);
        }

        let share = single_share(scene.pace);
        if scene.paused || share <= 0.0 {
            self.seen.clear();
            self.ran.clear();
            if look {
                player.hush();
            }
            return;
        }
        self.people(player, scene, ear, share);
        if look {
            self.birds(player, scene, ear, share, since);
            self.deer(player, scene, ear, share, since);
        }
    }

    fn surroundings<B: Backend>(
        &self,
        player: &mut Player<B>,
        scene: &Scene<'_>,
        ear: Ear,
        share: f32,
    ) {
        if share <= 0.0 {
            for sound in SURROUNDINGS {
                player.surround(sound, 0.0, 0.0);
            }
            return;
        }
        let (sky, minute) = (scene.world.sky, scene.minute);
        let year = year_fraction(sky, minute);
        let hours = hours_at(sun_at(sky, minute).up, is_morning(minute));

        // Trees within earshot of the ground below. From high up a little of it is left.
        let floor = scene.camera.target.y;
        let high = 1.0 - 0.8 * smoothstep(10.0, 100.0, ear.at.y - floor);
        let ground = Vec3::new(ear.at.x, floor, ear.at.z);
        let (mut trees, mut wind) = (0.0, 0.0);
        for tree in scene.world.plants.trees_near(ground, 45.0) {
            trees += 1.0;
            wind += leaf_share(tree.tree, year);
        }
        // A closed wood has some 300 trees within 45 m, but 60 already sound like one.
        let wood = (trees / 60.0_f32).min(1.0);
        let wind = 0.25 + 0.75 * (wind / 60.0).min(1.0);
        player.surround(Sound::Wind, share * wind * high, 0.0);
        player.surround(
            Sound::DawnBirds,
            share * song_share(year, hours) * wood * high,
            0.0,
        );
        let meadow = cricket_share(year, hours);
        player.surround(Sound::Crickets, share * meadow * high, 0.0);

        let edges = shore_near(scene.world, ear, floor, 90.0);
        for (sound, river) in [(Sound::Shore, false), (Sound::Stream, true)] {
            let r = recording(sound);
            let (gain, side) = together(edges.iter().filter(|e| e.river == river).map(|e| {
                let strong = if river { 1.0 } else { 0.3 + 0.7 * e.laps };
                (
                    strong * loudness(e.at.distance(ear.at), r.near_m, r.far_m),
                    ear.side(e.at),
                )
            }));
            player.surround(sound, share * gain, side);
        }

        let r = recording(Sound::Fire);
        let fires = scene.people.camps.fires.iter().filter(|f| f.lit);
        let (gain, side) = together(fires.map(|f| {
            let at = Vec3::new(f.at.x, floor, f.at.y);
            let big = 0.6 + 0.4 * (f.wood_kg as f32 / 8.0).clamp(0.0, 1.0);
            (
                big * loudness(at.distance(ear.at), r.near_m, r.far_m),
                ear.side(at),
            )
        }));
        player.surround(Sound::Fire, share * gain, side);
    }

    fn people<B: Backend>(
        &mut self,
        player: &mut Player<B>,
        scene: &Scene<'_>,
        ear: Ear,
        share: f32,
    ) {
        let year = year_fraction(scene.world.sky, scene.minute);
        let mut seen = BTreeMap::new();
        for (id, f) in scene.people.figures() {
            if f.pos.distance(ear.at) > LISTEN_M {
                continue;
            }
            let now = Seen::of(f);
            let (was, mut last) = self.seen.get(&id).copied().unwrap_or((now, f32::MIN));
            if let Some(heard) = heard_of(&was, f)
                && self.clock - last >= GAP_S
            {
                last = self.clock;
                let sound = match heard {
                    Heard::Work(sound) => sound,
                    Heard::Step => step_on(scene.world, f.pos, year),
                };
                player.play(ear, sound, f.pos, share);
            }
            seen.insert(id, (now, last));
        }
        self.seen = seen;
    }

    /// Birds sing from real trees round the listener.
    fn birds<B: Backend>(
        &self,
        player: &mut Player<B>,
        scene: &Scene<'_>,
        ear: Ear,
        share: f32,
        since: f32,
    ) {
        let (sky, minute) = (scene.world.sky, scene.minute);
        let year = year_fraction(sky, minute);
        let hours = hours_at(sun_at(sky, minute).up, is_morning(minute));
        for call in CALLS.iter().filter(|c| in_year(c.year, year)) {
            let chance = hours.of(call.a_minute) * since / 60.0;
            if player.dice.roll() >= chance {
                continue;
            }
            let ground = Vec3::new(ear.at.x, scene.camera.target.y, ear.at.z);
            let trees: Vec<Vec3> = scene
                .world
                .plants
                .trees_near(ground, 90.0)
                .map(|t| t.pos)
                .filter(|at| at.distance(ground) > 12.0)
                .collect();
            if !trees.is_empty() {
                let i = (player.dice.roll() * trees.len() as f32) as usize;
                let crown = trees[i.min(trees.len() - 1)] + Vec3::Y * 8.0;
                player.play(ear, call.sound, crown, share);
            }
        }
    }

    /// Stags in rut roar about once a minute, and a roe that takes flight barks.
    fn deer<B: Backend>(
        &mut self,
        player: &mut Player<B>,
        scene: &Scene<'_>,
        ear: Ear,
        share: f32,
        since: f32,
    ) {
        let second = (scene.minute * 60.0).floor() as i64;
        let minute = Minute(second.div_euclid(60));
        let half = scene.world.half_cm;
        let deers = &scene.snap.deer;
        let mut ran = BTreeMap::new();
        for deer in &deers.list {
            let roars = deer.species == Species::Red && deer.rutting;
            let barks = deer.species == Species::Roe && !deer.is_calf(&scene.world.config, minute);
            if !roars && !barks {
                continue;
            }
            let pose = deers.pose(deer, second);
            let at = on_ground(pose.point, half, scene.camera.target.y);
            if at.distance(ear.at) > recording(Sound::Roar).far_m {
                continue;
            }
            if roars {
                if pose.doing != Doing::Dead && player.dice.roll() < since / 60.0 {
                    player.play(ear, Sound::Roar, at, share);
                }
                continue;
            }
            let runs = pose.doing == Doing::Running;
            if runs && self.ran.get(&deer.id) == Some(&false) {
                player.play(ear, Sound::Bark, at, share);
            }
            ran.insert(deer.id, runs);
        }
        self.ran = ran;
    }
}

fn is_morning(minute: f64) -> bool {
    minute.rem_euclid(1_440.0) < 720.0
}

fn on_ground(p: PointCm, half_cm: f32, y: f32) -> Vec3 {
    Vec3::new(
        (p.x.0 as f32 - half_cm) * 0.01,
        y,
        (p.y.0 as f32 - half_cm) * 0.01,
    )
}

/// What a foot comes down on.
fn step_on(world: &StaticWorld, at: Vec3, year: f32) -> Sound {
    if water_depth_m(world, at.x, at.z).is_some_and(|d| d > 0.02) {
        return Sound::StepInWater;
    }
    let litter = leaves_lie(year)
        && world
            .plants
            .trees_near(at, 5.0)
            .any(|t| t.tree != TreeKind::Pine);
    if litter {
        Sound::StepOnLeaves
    } else {
        Sound::StepOnEarth
    }
}

/// A place at the edge of water.
struct Edge {
    at: Vec3,
    river: bool,
    /// How strongly the water laps there, 1 at a wide lake.
    laps: f32,
}

/// What `ShoreMap` has for every river.
const RIVER_LAPS: i8 = 32;

/// The edges of water within `reach` of the listener, one every four metres or so.
fn shore_near(world: &StaticWorld, ear: Ear, floor: f32, reach: f32) -> Vec<Edge> {
    let map = &world.terrain.shore;
    let spot_m = world.half_cm * 0.02 / map.side as f32;
    let half_m = world.half_cm * 0.01;
    let middle = (Vec2::new(ear.at.x, ear.at.z) + half_m) / spot_m;
    let n = (reach / spot_m) as i32 / 2;
    let mut out = Vec::new();
    for j in -n..=n {
        for i in -n..=n {
            let (x, y) = (middle.x as i32 + 2 * i, middle.y as i32 + 2 * j);
            let side = map.side as i32;
            if !(0..side).contains(&x) || !(0..side).contains(&y) {
                continue;
            }
            let [depth, laps] = map.spots[(y * side + x) as usize];
            // Within three metres of the edge.
            if depth.unsigned_abs() > 63 {
                continue;
            }
            let (wx, wz) = (
                (x as f32 + 0.5) * spot_m - half_m,
                (y as f32 + 0.5) * spot_m - half_m,
            );
            out.push(Edge {
                at: Vec3::new(wx, floor, wz),
                river: laps == RIVER_LAPS,
                laps: f32::from(laps) / 127.0,
            });
        }
    }
    out
}

// ---- What the window talks to --------------------------------------------------------------------

/// The sound of the viewer.
pub struct SoundOutput {
    waiting: Option<Receiver<Player<DefaultBackend>>>,
    player: Option<Player<DefaultBackend>>,
    hearing: Hearing,
    /// 0 to 1, as on the slider.
    pub volume: f32,
    pub muted: bool,
    set: Option<f32>,
}

impl SoundOutput {
    /// Opens the sound device and unpacks the recordings in the background, so that the window does
    /// not wait for them. Without a device nothing is ever heard.
    pub fn start() -> Self {
        let (send, waiting) = channel();
        std::thread::spawn(move || {
            if let Ok(player) = Player::new(AudioManagerSettings::default(), unpack()) {
                // The window may be closed already.
                let _ = send.send(player);
            }
        });
        Self {
            waiting: Some(waiting),
            ..Self::silent()
        }
    }

    /// Never plays anything, for pictures of the window.
    pub fn silent() -> Self {
        Self {
            waiting: None,
            player: None,
            hearing: Hearing::default(),
            volume: 0.5,
            muted: false,
            set: None,
        }
    }

    fn arrive(&mut self) {
        if let Some(player) = self.waiting.as_ref().and_then(|w| w.try_recv().ok()) {
            self.player = Some(player);
            self.waiting = None;
        }
    }

    pub fn hear(&mut self, scene: &Scene<'_>) {
        self.arrive();
        let Some(player) = &mut self.player else {
            return;
        };
        // Loudness goes with the square of the slider, which is how it sounds even.
        let volume = if self.muted {
            0.0
        } else {
            self.volume * self.volume
        };
        if self.set != Some(volume) {
            self.set = Some(volume);
            player.set_volume(volume);
        }
        self.hearing.listen(player, scene);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Instant;

    use kira::Frame;
    use kira::backend::Renderer;
    use valley_core::engine::{
        ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
    };

    use super::*;
    use crate::people::{Animator, Goal, Motion, Tick, pose_for};
    use crate::plants::PlantsSeen;
    use crate::settings::RunSettings;
    use crate::sim_thread::REAL_TIME;
    use crate::snapshot::{HistoryCache, extract_live_snapshot, extract_static_world, take_bed};
    use crate::ui::SPEED_PRESETS;

    const RATE: u32 = 48_000;

    /// Plays into memory.
    struct Tape(Option<Renderer>);

    impl Backend for Tape {
        /// Whether there is a device.
        type Settings = bool;
        type Error = &'static str;

        fn setup(there: bool, _: usize) -> Result<(Self, u32), Self::Error> {
            if there {
                Ok((Self(None), RATE))
            } else {
                Err("no sound device")
            }
        }

        fn start(&mut self, renderer: Renderer) -> Result<(), Self::Error> {
            self.0 = Some(renderer);
            Ok(())
        }
    }

    fn player(takes: Takes) -> Player<Tape> {
        Player::new(on_tape(true), takes).expect("a tape")
    }

    fn on_tape(there: bool) -> AudioManagerSettings<Tape> {
        AudioManagerSettings {
            backend_settings: there,
            capacities: Default::default(),
            main_track_builder: Default::default(),
            internal_buffer_size: 128,
        }
    }

    /// The next `seconds` as left and right.
    fn record(player: &mut Player<Tape>, seconds: f32) -> Vec<[f32; 2]> {
        let renderer = player.manager.backend_mut().0.as_mut().expect("started");
        let mut out = vec![0.0; (seconds * RATE as f32) as usize * 2];
        // As a device asks for it, a hundredth of a second at a time.
        for part in out.chunks_mut(960) {
            renderer.on_start_processing();
            renderer.process(part, 2);
        }
        out.as_chunks::<2>().0.to_vec()
    }

    fn rms(heard: &[[f32; 2]], ear: usize) -> f32 {
        (heard.iter().map(|f| f[ear] * f[ear]).sum::<f32>() / heard.len() as f32).sqrt()
    }

    fn peak(heard: &[[f32; 2]]) -> f32 {
        heard.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
    }

    fn at_origin() -> Ear {
        Ear {
            at: Vec3::ZERO,
            right: Vec3::X,
        }
    }

    #[test]
    fn sounds_fade_with_distance_and_come_from_their_side() {
        assert_eq!(loudness(1.0, 6.0, 250.0), 1.0);
        assert!((loudness(12.0, 6.0, 250.0) - 0.5).abs() < 1e-6);
        assert_eq!(loudness(250.0, 6.0, 250.0), 0.0);
        let falls = (1..300).map(|d| loudness(d as f32, 6.0, 250.0));
        assert!(falls.clone().zip(falls.skip(1)).all(|(a, b)| b <= a));

        let mut camera = Camera::for_valley(1_000.0, 0.0);
        for turn in 0..8 {
            camera.yaw = turn as f32 * 0.8;
            let ear = Ear::of(&camera);
            // The camera itself knows what is on the right of the picture.
            let size = Vec2::new(1_000.0, 800.0);
            for off in [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z] {
                let from = camera.target + off * camera.distance * 0.2;
                let (px, _) = camera.project_to_screen(from, size).expect("in view");
                let side = ear.side(from);
                assert!((side > 0.0) == (px.x > 500.0) || side.abs() < 0.02);
            }
        }
        let ear = at_origin();
        assert!(ear.side(Vec3::X * 50.0) > 0.7);
        // Something at your feet is not on one side.
        assert!(ear.side(Vec3::X * 0.5) < 0.15);
        let (gain, side) = together([(0.5, -0.8), (0.5, 0.8), (0.1, 0.8)].into_iter());
        assert!(gain == 0.5 && side.abs() < 0.05);
    }

    #[test]
    fn single_sounds_stop_when_time_flies_and_everything_at_a_day_a_second() {
        let share = |f: fn(f32) -> f32| {
            SPEED_PRESETS.map(|(_, speed)| f((speed / REAL_TIME).min(1e9) as f32))
        };
        let (single, around) = (share(single_share), share(around_share));
        println!("single {single:.2?}\naround {around:.2?}");
        assert_eq!(single[..2], [1.0, 1.0]);
        assert!((0.3..0.7).contains(&single[2]));
        assert!(single[3..].iter().all(|&s| s < 1e-3));
        assert_eq!(around[..3], [1.0; 3]);
        assert!((0.4..0.9).contains(&around[3]) && (0.1..0.5).contains(&around[4]));
        assert!(around[5..].iter().all(|&s| s < 1e-3));
    }

    #[test]
    fn the_nearest_are_taken_first() {
        let few = [5.0, 90.0];
        assert_eq!(room_among(few.into_iter(), 200.0), Room::Free);
        let full: [f32; MOST_VOICES] = std::array::from_fn(|i| 10.0 + i as f32);
        assert_eq!(
            room_among(full.into_iter(), 5.0),
            Room::For(MOST_VOICES - 1)
        );
        assert_eq!(room_among(full.into_iter(), 100.0), Room::None);
    }

    fn figure(task: TaskKind, with: Carrying) -> Figure {
        let goal = Goal {
            pos: Vec3::ZERO,
            facing: Vec3::X,
            walking: false,
            task: Some(task),
            with,
            carried_by: None,
            height: 1.0,
            ease: 1.0,
            hut: None,
            beat: None,
            trunks: Vec::new(),
        };
        let mut people = Animator::default();
        people.step(0, &goal, None, &[]);
        people.get(0).expect("just put there").clone()
    }

    /// Goes through `n` repeats in small steps and gives the parts of a repeat at which `task` is
    /// heard.
    fn strikes(task: TaskKind, with: &Carrying, n: f32) -> Vec<f32> {
        let mut f = figure(task, with.clone());
        let mut out = Vec::new();
        let step = 0.004;
        let mut was = Seen::of(&f);
        for i in 0..(n / step) as usize {
            f.motion.cycle = i as f32 * step;
            if heard_of(&was, &f).is_some() {
                out.push(f.motion.cycle);
            }
            was = Seen::of(&f);
        }
        out
    }

    #[test]
    fn the_axe_and_the_stone_are_heard_when_they_are_drawn_landing() {
        let with = Carrying::default();
        let hand = |task: TaskKind, cycle: f32| {
            let m = Motion {
                cycle,
                ..Motion::default()
            };
            let p = pose_for(Some(task), m, 0, &with);
            p.shoulder[1] + p.elbow[1] + p.twist
        };
        for (task, whole, busy) in [(TaskKind::Cut, 15.0, 12), (TaskKind::Knap, 14.0, 9)] {
            let heard = strikes(task, &with, whole * 2.0);
            assert_eq!(heard.len(), 2 * busy, "{task:?}: {heard:?}");
            for at in heard {
                // It has been moving fast, and now it is at rest.
                let speed = |c: f32| (hand(task, c + 0.005) - hand(task, c - 0.005)).abs();
                let (before, after) = (speed(at - 0.03), speed(at + 0.02));
                assert!(
                    before > 5.0 * after,
                    "{task:?} at {at}: {before} then {after}"
                );
            }
        }
    }

    #[test]
    fn a_step_is_heard_when_the_foot_comes_down() {
        let with = Carrying::default();
        let mut f = figure(TaskKind::Walk, with.clone());
        f.motion.moving = true;
        f.motion.stride = 1.35;
        let knees = |m: Motion| pose_for(Some(TaskKind::Walk), m, 0, &with).knee;
        let (mut was, mut steps) = (Seen::of(&f), 0);
        let mut before = knees(f.motion);
        for i in 1..2_000 {
            f.motion.strides = i as f32 * 0.005;
            let now = knees(f.motion);
            // A foot in the air is on a bent knee.
            let landed = (0..2).any(|k| before[k] > 0.061 && now[k] <= 0.061);
            let heard = heard_of(&was, &f) == Some(Heard::Step);
            if heard {
                steps += 1;
                let up = (0..2).any(|k| before[k] > 0.061);
                assert!(landed || up, "no foot was up at {}", f.motion.strides);
            }
            (was, before) = (Seen::of(&f), now);
        }
        // Two steps a stride.
        assert!((19..=20).contains(&steps), "{steps}");
    }

    #[test]
    fn a_fish_splashes_once_and_a_changed_task_is_not_heard() {
        let mut with = Carrying {
            spear: true,
            ..Carrying::default()
        };
        let mut f = figure(TaskKind::Fish, with.clone());
        let mut was = Seen::of(&f);
        let mut splashes = 0;
        for i in 0..100 {
            with.thrust = (i > 10).then_some((i - 10) as f32 / 90.0);
            f.with = with.clone();
            splashes += usize::from(heard_of(&was, &f) == Some(Heard::Work(Sound::Splash)));
            was = Seen::of(&f);
        }
        assert_eq!(splashes, 1);

        let mut f = figure(TaskKind::Cut, Carrying::default());
        f.motion.cycle = 0.6;
        let was = Seen {
            task: Some(TaskKind::Rest),
            ..Seen::of(&f)
        };
        f.motion.cycle = 0.7;
        assert_eq!(heard_of(&was, &f), None);
    }

    #[test]
    fn birds_keep_to_their_season_and_hour() {
        let noon = hours_at(0.7, true);
        let midnight = hours_at(-0.4, false);
        let dawn = hours_at(0.02, true);
        let rate = |sound, year, hours: Hours| {
            let c = CALLS.iter().find(|c| c.sound == sound).expect("a call");
            f32::from(u8::from(in_year(c.year, year))) * hours.of(c.a_minute)
        };
        // Parts of the year from the spring equinox: May is about 0.15, January about 0.8.
        assert!(rate(Sound::Owl, 0.8, midnight) > 1.0 && rate(Sound::Owl, 0.8, noon) == 0.0);
        assert!(rate(Sound::Cuckoo, 0.15, dawn) > 0.5);
        assert_eq!(rate(Sound::Cuckoo, 0.15, midnight), 0.0);
        assert_eq!(rate(Sound::Cuckoo, 0.5, noon), 0.0);
        assert!(rate(Sound::Blackbird, 0.15, dawn) > rate(Sound::Blackbird, 0.15, noon));
        assert!(rate(Sound::Woodpecker, 0.95, noon) > 0.5);

        assert!(song_share(0.15, dawn) > 0.9 && song_share(0.15, midnight) == 0.0);
        assert!(song_share(0.15, noon) < song_share(0.15, dawn));
        assert_eq!(song_share(0.8, dawn), 0.0);
        assert!(cricket_share(0.4, midnight) > 0.9 && cricket_share(0.4, noon) == 0.0);
        assert_eq!(cricket_share(0.8, midnight), 0.0);
        assert!(leaf_share(TreeKind::Birch, 0.8) < 0.5 * leaf_share(TreeKind::Birch, 0.3));
        assert_eq!(leaf_share(TreeKind::Pine, 0.8), 1.0);
        assert!(leaves_lie(0.7) && leaves_lie(0.05) && !leaves_lie(0.3));
    }

    #[test]
    fn without_a_sound_device_there_is_no_player_and_no_failure() {
        assert!(Player::<Tape>::new(on_tape(false), Takes::new()).is_err());
        let mut output = SoundOutput {
            waiting: Some(channel().1),
            player: None,
            hearing: Hearing::default(),
            volume: 0.5,
            muted: false,
            set: None,
        };
        output.arrive();
        assert!(output.player.is_none());
    }

    #[test]
    fn every_recording_opens_and_repeats_are_varied() {
        let mut p = player(unpack());
        for (sound, takes) in &p.takes {
            assert!(!takes.is_empty(), "{sound:?}");
            for t in takes {
                let most = if SURROUNDINGS.contains(sound) {
                    40.0
                } else {
                    9.0
                };
                let long = t.duration().as_secs_f32();
                assert!((0.02..most).contains(&long), "{sound:?} is {long} s");
            }
        }
        let mut takes = Vec::new();
        for _ in 0..40 {
            p.play(at_origin(), Sound::Chop, Vec3::X * 10.0, 1.0);
            takes.push(p.last_take[&Sound::Chop]);
            record(&mut p, 0.7);
        }
        assert!(takes.windows(2).all(|t| t[0] != t[1]), "{takes:?}");
        assert_eq!(takes.iter().collect::<BTreeSet<_>>().len(), 4);
        for _ in 0..40 {
            p.play(at_origin(), Sound::Chop, Vec3::X * 10.0, 1.0);
        }
        assert_eq!(p.voices.len(), MOST_VOICES);
    }

    #[test]
    fn loops_do_not_click_where_they_start_again() {
        let takes = unpack();
        for sound in SURROUNDINGS {
            let f = &takes[&sound][0].frames;
            let step = |a: Frame, b: Frame| (a.left - b.left).abs().max((a.right - b.right).abs());
            // Its own steps from one sample to the next, all but the largest hundredth.
            let mut usual: Vec<f32> = f.windows(2).map(|w| step(w[0], w[1])).collect();
            usual.sort_by(f32::total_cmp);
            let usual = usual[usual.len() * 99 / 100];
            let seam = step(f[f.len() - 1], f[0]);
            println!("{sound:?}: {seam:.4} at the seam, {usual:.4} within");
            assert!(seam <= usual, "{sound:?}");
        }
    }

    #[test]
    fn an_axe_on_the_left_is_louder_on_the_left_and_silent_far_away() {
        let mut p = player(unpack());
        p.play(at_origin(), Sound::Chop, Vec3::X * -20.0, 1.0);
        let heard = record(&mut p, 0.4);
        let (l, r) = (rms(&heard, 0), rms(&heard, 1));
        assert!(l > 2.0 * r && r > 0.0, "{l} and {r}");
        p.play(at_origin(), Sound::Chop, Vec3::X * 400.0, 1.0);
        assert_eq!(p.voices.len(), 1);
    }

    /// Somebody watching a real valley.
    struct Watching {
        state: valley_core::engine::ValleyState,
        workspace: ValleyWorkspace,
        world: StaticWorld,
        seen: PlantsSeen,
        history: HistoryCache,
        snap: LiveSnapshot,
        people: FrameScratch,
        camera: Camera,
        player: Player<Tape>,
        hearing: Hearing,
    }

    #[derive(Default)]
    struct Watched {
        heard: Vec<[f32; 2]>,
        kinds: BTreeMap<Sound, usize>,
        most: usize,
        /// What `listen` took for each picture, and mixing for all of them.
        took: Vec<Duration>,
        /// What a fixed piece of work took beside each, to tell a busy computer from slow sound.
        fixed: Vec<Duration>,
        mixing: Duration,
    }

    const FRAME_S: f32 = 1.0 / 60.0;

    impl Watching {
        fn start(at: i64) -> Self {
            let settings = RunSettings {
                world_km: 2,
                ..RunSettings::default()
            };
            let cfg = settings.to_valley_config().expect("valid");
            let mut state = create_valley_with_shore(cfg, true).expect("valley");
            let bed = take_bed(&mut state);
            let mut workspace = ValleyWorkspace::for_valley(&state);
            let mut seen = PlantsSeen::new(&state);
            let mut history = HistoryCache::default();
            advance_valley_with_cache(&mut state, Minute(at), &mut workspace);
            let world = extract_static_world(1, &state, bed);
            let half_cm = world.half_cm;
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, &mut history, &mut seen);
            Self {
                camera: Camera::for_valley(2_000.0, world.mean_height_m),
                state,
                workspace,
                world,
                seen,
                history,
                snap,
                people: FrameScratch::default(),
                player: player(unpack()),
                hearing: Hearing::default(),
            }
        }

        fn go_to(&mut self, minute: i64) {
            advance_valley_with_cache(&mut self.state, Minute(minute), &mut self.workspace);
            self.snap = extract_live_snapshot(
                &self.state,
                self.world.half_cm,
                None,
                0.0,
                &mut self.history,
                &mut self.seen,
            );
        }

        /// Looks closely at one person after another for `seconds`, those at noisy work first.
        fn watch(&mut self, seconds: f32, pace: f32, paused: bool) -> Watched {
            let mut out = Watched::default();
            let start = self.snap.minute as f64;
            let mut before: BTreeMap<Sound, usize> = BTreeMap::new();
            for i in 0..(seconds / FRAME_S) as usize {
                let gone = if paused { 0.0 } else { i as f32 * FRAME_S };
                let now = start + f64::from(gone * pace / 60.0);
                if now.floor() as i64 > self.snap.minute {
                    self.go_to(now.floor() as i64);
                }
                let tick = Tick {
                    dt: FRAME_S,
                    pace,
                    place: false,
                };
                self.people
                    .move_people(&self.world, &self.snap, now, true, tick);
                if i % 240 == 1 {
                    let mut all: Vec<_> = (self.people.figures())
                        .map(|(id, f)| {
                            let works = f
                                .task
                                .and_then(|t| strike_of(t, &f.with, f.motion.pause))
                                .is_some();
                            (!works, !f.motion.moving, id, f.pos)
                        })
                        .collect();
                    all.sort_by_key(|p| (p.0, p.1, p.2));
                    self.camera
                        .focus_closeup(all[(i / 240) % all.len().min(3)].3);
                }
                let scene = Scene {
                    world: &self.world,
                    snap: &self.snap,
                    people: &self.people,
                    camera: &self.camera,
                    minute: now,
                    pace,
                    dt: FRAME_S,
                    paused,
                };
                let clock = Instant::now();
                self.hearing.listen(&mut self.player, &scene);
                out.took.push(clock.elapsed());
                let clock = Instant::now();
                std::hint::black_box((0..200_000_u64).fold(0, |a, b| std::hint::black_box(a ^ b)));
                out.fixed.push(clock.elapsed());

                let mut voices: BTreeMap<Sound, usize> = BTreeMap::new();
                for v in &self.player.voices {
                    *voices.entry(v.sound).or_default() += 1;
                }
                for l in self.player.loops.iter().filter(|l| l.1.playing) {
                    voices.insert(*l.0, 1);
                }
                for (&sound, &n) in &voices {
                    let was = before.get(&sound).copied().unwrap_or(0);
                    *out.kinds.entry(sound).or_default() += n.saturating_sub(was);
                }
                before = voices;
                out.most = out.most.max(self.player.voices.len());
                let clock = Instant::now();
                out.heard.extend(record(&mut self.player, FRAME_S));
                out.mixing += clock.elapsed();
            }
            out
        }
    }

    fn spread(mut took: Vec<Duration>) -> String {
        took.sort();
        let part = |p: usize| took[(took.len() - 1) * p / 1_000];
        format!(
            "middle {:?}, 99% under {:?}, 99.9% under {:?}, slowest {:?}",
            part(500),
            part(990),
            part(999),
            part(1_000)
        )
    }

    /// How long the window waits for the sound, and how long until it can be heard. Opens the real
    /// sound device and plays nothing. Run with `-- --ignored --nocapture`.
    #[test]
    #[ignore = "opens the sound device of the computer"]
    fn the_window_does_not_wait_for_the_sound() {
        let clock = Instant::now();
        let mut sound = SoundOutput::start();
        let waits = clock.elapsed();
        while sound.waiting.is_some() && clock.elapsed() < Duration::from_secs(20) {
            sound.arrive();
            std::thread::sleep(Duration::from_millis(1));
        }
        let ready = clock.elapsed();
        let there = sound.player.is_some();
        println!("the window waits {waits:?}, ready after {ready:?}, device there: {there}");
        assert!(waits < Duration::from_millis(20));
    }

    #[test]
    fn a_camp_at_work_is_heard_and_costs_little() {
        let mut valley = Watching::start(2 * 1_440 + 600);
        valley.player.set_volume(1.0);
        let w = valley.watch(20.0, 60.0, false);
        let each = w.took.iter().sum::<Duration>() / w.took.len() as u32;
        println!(
            "{each:?} a picture, {:?} mixing 20 s, {:?}",
            w.mixing, w.kinds
        );
        println!("a picture: {}", spread(w.took.clone()));
        println!("fixed work: {}", spread(w.fixed.clone()));
        assert!(w.most <= MOST_VOICES);
        assert!(w.kinds.contains_key(&Sound::Wind));
        assert!(w.kinds.keys().any(|k| !SURROUNDINGS.contains(k)));
        assert!(rms(&w.heard, 0) > 0.0 && peak(&w.heard) < 0.95);
        assert!(each < Duration::from_millis(1), "{each:?}");

        // Paused, it all fades away.
        valley.watch(1.0, 60.0, true);
        assert_eq!(peak(&valley.watch(0.5, 60.0, true).heard), 0.0);
    }

    /// Writes what is heard round the year to `target/sound/`, and prints how loud it is, what it is
    /// made of and what it costs. Run with `-- --ignored --nocapture`.
    #[test]
    #[ignore = "writes files to listen to"]
    fn listen_to_the_valley() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/sound");
        std::fs::create_dir_all(&dir).expect("a folder");
        let mut valley = Watching::start(600);
        let sky = valley.world.sky;
        let mut scenes = [
            ("spring-dawn", 0.12, 4.2),
            ("spring-noon", 0.12, 12.0),
            ("summer-night", 0.30, 23.5),
            ("autumn-morning", 0.55, 10.0),
            ("autumn-evening", 0.55, 19.0),
            ("winter-noon", 0.80, 12.0),
            ("late-winter-morning", 0.95, 9.0),
        ]
        .map(|(name, year, hour)| {
            let dpy = f64::from(sky.days_per_year);
            let day = (year * dpy - sky.arrival_day as f64).rem_euclid(dpy).ceil();
            (name, (day * 1_440.0 + hour * 60.0) as i64)
        });
        scenes.sort_by_key(|s| s.1);
        // As loud as it can be set.
        valley.player.set_volume(1.0);
        let (mut took, mut fixed) = (Vec::new(), Vec::new());
        for (name, minute) in scenes {
            valley.go_to(minute.max(600));
            // Let what sounded before fade.
            valley.watch(0.5, 1.0, true);
            for pace in [1.0, 60.0] {
                let w = valley.watch(16.0, pace, false);
                let db = |v: f32| 20.0 * v.max(1e-6).log10();
                println!(
                    "{name} x{pace}: rms {:.1} dB, peak {:.1} dB, at most {} single sounds, mixing \
                     {:?}\n   {:?}",
                    db(rms(&w.heard, 0)),
                    db(peak(&w.heard)),
                    w.most,
                    w.mixing,
                    w.kinds
                );
                let bytes: Vec<u8> = (w.heard.iter().flatten())
                    .flat_map(|v| v.to_le_bytes())
                    .collect();
                std::fs::write(dir.join(format!("{name}-{pace}.f32")), bytes).expect("written");
                took.extend(w.took);
                fixed.extend(w.fixed);
            }
        }
        println!("a picture: {}", spread(took));
        println!("fixed work: {}", spread(fixed));
    }

    /// The loudest there can be: the most voices at once, close by, over every loop.
    #[test]
    fn the_loudest_moment_is_not_cut_off() {
        let mut p = player(unpack());
        p.set_volume(1.0);
        for sound in SURROUNDINGS {
            p.surround(sound, 1.0, 0.0);
        }
        record(&mut p, 1.0);
        let mut heard = Vec::new();
        for i in 0..60 {
            p.play(at_origin(), Sound::Chop, Vec3::X * (i % 5) as f32, 1.0);
            heard.extend(record(&mut p, 0.03));
        }
        println!("peak {:.2}", peak(&heard));
        assert!(peak(&heard) < 1.0, "{}", peak(&heard));
    }
}
