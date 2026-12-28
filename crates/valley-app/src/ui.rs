//! Native `eframe` / `egui` / `egui_plot` UI, 3D viewport interaction, minimap,
//! person inspector, 4-tab macro/economic analytics, and `--screenshot` automation.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align2, CentralPanel, Color32, ColorImage, CornerRadius, FontId, Frame as UiFrame, Id,
    Key, Margin, Panel, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use eframe::egui_wgpu;
use glam::{Vec2 as GVec2, Vec3};
use valley_core::units::MINUTES_PER_DAY;

use crate::badges::{GOLD, MARK_S, Mark, draw_inventions_tab, draw_mark, person_badges};
use crate::bucket::Held;
use crate::camera::Camera;
use crate::charts::{
    draw_demographics_tab, draw_food_tab, draw_macro_tab, draw_skills_relations_tab, draw_work_tab,
};
use crate::feed::{Feed, News, Part, degrees};
use crate::find::{self, Finder, Kind, Shown};
use crate::ground::Ground;
use crate::groups::{self, Camp, GroupsView};
use crate::icons::{ICON_SIZE, Icon, draw_icon};
use crate::inspect::{Found, MARKED_M, Scene};
use crate::people::Tick;
use crate::renderer::{
    FrameScratch, Scenery, SizedValleyCallback, ValleyGpuState, build_frame_data,
    interpolated_person_pos,
};
use crate::season::{crop_name, group_rgb_u8, season_name};
use crate::settings::RunSettings;
use crate::sim_thread::{REAL_TIME, SimCommand, SimHandle, SimMessage};
use crate::snapshot::{
    FollowedDetail, LiveSnapshot, MINIMAP_SIZE, StaticWorld, age_label, death_cause_label,
    reason_label, task_label,
};
use crate::sound::{self, SoundOutput};
use crate::story::Asked;
use crate::story_ui::{Go, StoryView, top_line};

// Crisp slate/charcoal dark mode palette (comfortable at both night and daylight).
const PANEL_BG: Color32 = Color32::from_rgb(20, 24, 30);
const CARD_BG: Color32 = Color32::from_rgb(27, 32, 40);
pub const CARD_INNER: Color32 = Color32::from_rgb(33, 39, 49);
pub const BORDER_COL: Color32 = Color32::from_rgb(56, 66, 82);
pub const INK_MAIN: Color32 = Color32::from_rgb(226, 232, 240);
pub const INK_MUTED: Color32 = Color32::from_rgb(148, 160, 178);
/// Behind what is written over the valley.
const PLATE: Color32 = Color32::from_rgba_premultiplied(15, 18, 24, 236);
/// Round what is pointed at, chosen or found.
const FOUND: Color32 = Color32::from_rgb(255, 214, 92);
/// The words around the names in the events list.
pub const FEED_SAY: Color32 = Color32::from_rgb(186, 196, 210);
const ACCENT_TEAL: Color32 = Color32::from_rgb(66, 188, 200);
const ACCENT_TERRA: Color32 = Color32::from_rgb(232, 134, 88);
const ACCENT_OCHRE: Color32 = Color32::from_rgb(236, 190, 76);
pub const ACCENT_MOSS: Color32 = Color32::from_rgb(112, 198, 120);
const ACCENT_PLUM: Color32 = Color32::from_rgb(204, 136, 190);
const ACCENT_COBALT: Color32 = Color32::from_rgb(116, 160, 234);
pub const ACCENT_RUST: Color32 = Color32::from_rgb(228, 106, 112);

pub const SPEED_PRESETS: [(&str, f64); 9] = [
    ("Real time", REAL_TIME),
    ("1 min/s", 1.0),
    ("10 min/s", 10.0),
    ("1 hr/s", 60.0),
    ("6 hr/s", 360.0),
    ("1 day/s", 1_440.0),
    ("1 wk/s", 10_080.0),
    ("1 mo/s", 43_200.0),
    ("Max", f64::INFINITY),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyticsTab {
    Macroeconomy,
    FoodSurvival,
    Demographics,
    WorkTime,
    SkillsRelations,
    Inventions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialPanel {
    None,
    Analytics(AnalyticsTab),
    Person,
    Story,
    Dead,
    Groups,
}

pub struct ScreenshotConfig {
    pub path: PathBuf,
    pub sim_days: u32,
    pub hour: Option<u32>,
    pub open_panel: InitialPanel,
    pub panel_height: f32,
    pub speed_idx: Option<usize>,
    pub camp_closeup: bool,
    /// Frame someone doing this task.
    pub watch: Option<String>,
    /// Whose story to open.
    pub person: usize,
    /// Which group to choose.
    pub group: Option<Camp>,
    pub distance: Option<f32>,
    pub pitch: Option<f32>,
    pub play_frames: u32,
    /// Pictures on one sheet, `frame_step` seconds of watching apart.
    pub frames: u32,
    pub frame_step: f32,
    pub everyday: bool,
    /// Go to the nearest of a kind, and on to the next so many times in all.
    pub find: Option<(Kind, usize)>,
    pub find_open: bool,
    /// Put the pointer on what was found, or on the person nearest to the middle.
    pub point: bool,
}

/// Plays a run in step with the pictures taken of it, however long each takes to draw.
#[derive(Default)]
struct Strip {
    clock: f64,
    asked: i64,
    ticks: u32,
    pictures: Vec<Arc<ColorImage>>,
}
/// Seconds of watching between two frames of a strip.
const STRIP_DT: f32 = 1.0 / 60.0;

struct ScreenshotState {
    cfg: ScreenshotConfig,
    ff_sent: bool,
    ff_done: bool,
    found: bool,
    settle_frames: u32,
    request_sent: bool,
    captured: Arc<Mutex<Option<Arc<ColorImage>>>>,
    strip: Option<Strip>,
    /// Minutes waited for someone to `watch`.
    waited: i64,
}

pub struct ValleyApp {
    sim: SimHandle,
    target_is_srgb: bool,
    world: Option<StaticWorld>,
    /// Waiting to be sent to the GPU.
    scenery: Option<Scenery>,
    /// Time people have to move on by in the next frame.
    tick: Tick,
    /// How far the shown minute is behind the simulation, made up little by little.
    behind_min: f64,
    /// Where the followed person was last drawn.
    follow_from: Option<(usize, Vec3)>,
    /// Clock for water, wind and flames.
    scene_s: f32,
    feed: Feed,
    /// Inventions to show over people's heads.
    marks: Vec<Mark>,
    show_feed: bool,
    show_everyday: bool,
    minimap_tex: Option<TextureHandle>,
    snap: Option<LiveSnapshot>,
    status_text: String,
    error_text: Option<String>,
    camera: Camera,
    paused: bool,
    speed_idx: usize,
    display_minute: f64,
    last_snap_minute: i64,
    last_frame_time: Instant,
    fps_ewma: f32,
    followed_id: Option<usize>,
    show_person_panel: bool,
    story: StoryView,
    groups: GroupsView,
    show_analytics_panel: bool,
    analytics_tab: AnalyticsTab,
    show_new_run_modal: bool,
    draft_settings: RunSettings,
    active_settings: RunSettings,
    panel_height: f32,
    frame_scratch: FrameScratch,
    /// The thing under the pointer, and the one that was clicked.
    pointed: Option<Found>,
    /// Where the pointer is over the valley.
    pointer: Option<Pos2>,
    /// What the mouse button went down on.
    pressed: Option<Found>,
    chosen: Option<Found>,
    finder: Finder,
    /// What was just found, and until when it is marked.
    marked: Option<(Found, f64)>,
    screenshot: Option<ScreenshotState>,
    sound: SoundOutput,
}

impl ValleyApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_settings: RunSettings,
        screenshot: Option<ScreenshotConfig>,
    ) -> Self {
        let mut target_is_srgb = false;
        if let Some(rs) = &cc.wgpu_render_state {
            target_is_srgb = rs.target_format.is_srgb();
            let gpu_state = ValleyGpuState::new(&rs.device, rs.target_format);
            rs.renderer.write().callback_resources.insert(gpu_state);
        }

        apply_theme(&cc.egui_ctx);
        forgive_clicks(&cc.egui_ctx);

        let is_screenshot = screenshot.is_some();
        let initial_speed_idx = screenshot
            .as_ref()
            .and_then(|s| s.speed_idx)
            .map(|i| i.min(SPEED_PRESETS.len() - 1))
            .unwrap_or(3); // 1 hr/s default live speed
        let start_paused = is_screenshot;
        let sim = SimHandle::spawn(
            initial_settings,
            start_paused,
            SPEED_PRESETS[initial_speed_idx].1,
        );

        let (show_person, show_analytics, tab) = match screenshot.as_ref().map(|s| s.open_panel) {
            Some(InitialPanel::Analytics(tab)) => (false, true, tab),
            Some(InitialPanel::Person | InitialPanel::Story | InitialPanel::Dead) => {
                (true, false, AnalyticsTab::Macroeconomy)
            }
            _ => (false, false, AnalyticsTab::Macroeconomy),
        };

        let show_everyday = screenshot.as_ref().is_some_and(|s| s.everyday);
        let panel_height = screenshot
            .as_ref()
            .map_or(DEFAULT_PANEL_HEIGHT, |s| s.panel_height);
        let groups = GroupsView::new(
            (screenshot.as_ref()).is_some_and(|s| s.open_panel == InitialPanel::Groups),
        );
        let ss_state = screenshot.map(|cfg| ScreenshotState {
            cfg,
            ff_sent: false,
            ff_done: false,
            found: false,
            settle_frames: 0,
            request_sent: false,
            captured: Arc::new(Mutex::new(None)),
            strip: None,
            waited: 0,
        });

        Self {
            sim,
            target_is_srgb,
            world: None,
            scenery: None,
            tick: Tick {
                dt: 0.0,
                pace: 1.0,
                place: false,
            },
            behind_min: 0.0,
            follow_from: None,
            scene_s: 5.0,
            feed: Feed::default(),
            marks: Vec::new(),
            show_feed: true,
            show_everyday,
            minimap_tex: None,
            snap: None,
            status_text: "Initializing valley simulation...".to_string(),
            error_text: None,
            camera: Camera::for_valley(initial_settings.world_km as f32 * 1000.0, 12.0),
            paused: start_paused,
            speed_idx: initial_speed_idx,
            display_minute: 0.0,
            last_snap_minute: 0,
            last_frame_time: Instant::now(),
            fps_ewma: 60.0,
            followed_id: None,
            show_person_panel: show_person,
            story: StoryView::default(),
            groups,
            show_analytics_panel: show_analytics,
            analytics_tab: tab,
            show_new_run_modal: false,
            draft_settings: initial_settings,
            active_settings: initial_settings,
            panel_height,
            frame_scratch: FrameScratch::default(),
            pointed: None,
            pointer: None,
            pressed: None,
            finder: Finder::default(),
            marked: None,
            chosen: None,
            screenshot: ss_state,
            sound: if is_screenshot {
                SoundOutput::silent()
            } else {
                SoundOutput::start()
            },
        }
    }

    fn drain_sim_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.sim.rx.try_recv() {
            match msg {
                SimMessage::Status(s) => self.status_text = s,
                SimMessage::Error(e) => self.error_text = Some(e),
                SimMessage::WorldReady {
                    mut world,
                    snapshot,
                } => {
                    self.error_text = None;
                    self.status_text.clear();
                    self.camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                    self.scenery = Some(Scenery {
                        terrain: Arc::clone(&world.terrain),
                        plants: std::mem::take(&mut world.plant_instances),
                    });
                    let img = ColorImage::from_rgba_unmultiplied(
                        [MINIMAP_SIZE, MINIMAP_SIZE],
                        &world.minimap_rgba,
                    );
                    self.minimap_tex = Some(ctx.load_texture(
                        format!("valley-minimap-{}", world.run_id),
                        img,
                        TextureOptions::LINEAR,
                    ));
                    self.display_minute = snapshot.minute as f64;
                    self.last_snap_minute = snapshot.minute;
                    self.followed_id = None;
                    self.story = StoryView::default();
                    self.groups.forget();
                    self.feed.clear();
                    self.marks.clear();
                    self.world = Some(*world);
                    self.pointed = None;
                    self.marked = None;
                    self.finder.forget();
                    self.chosen = None;
                    self.snap = Some(*snapshot);
                }
                SimMessage::News(news) => {
                    let now = ctx.input(|i| i.time);
                    self.marks.extend(news.iter().filter_map(|n| {
                        Some(Mark {
                            forager_id: n.forager_id?,
                            skill: n.invented?,
                            minute: n.minute,
                            shown_s: now,
                        })
                    }));
                    self.feed.add(news);
                }
                SimMessage::Story(story) => self.story.receive(story),
                SimMessage::Groups(told) => self.groups.receive(told),
                SimMessage::Snapshot(snapshot) => {
                    self.apply_plant_changes(&snapshot);
                    let m = snapshot.minute;
                    if let Some(strip) = self.strip() {
                        if m >= strip.asked {
                            self.last_snap_minute = m;
                            self.snap = Some(*snapshot);
                        }
                        continue;
                    }
                    if m != self.last_snap_minute {
                        self.behind_min = m as f64 - self.display_minute;
                        let speed = SPEED_PRESETS[self.speed_idx].1;
                        if self.paused
                            || speed >= MINUTES_PER_DAY as f64
                            || self.behind_min.abs() > (speed * 0.25).max(2.0)
                        {
                            self.display_minute = m as f64;
                            self.behind_min = 0.0;
                            self.tick.place |= self.paused;
                        }
                        self.last_snap_minute = m;
                    }
                    self.snap = Some(*snapshot);
                }
                SimMessage::FastForwardDone(snapshot) => {
                    self.apply_plant_changes(&snapshot);
                    self.display_minute = snapshot.minute as f64;
                    self.last_snap_minute = snapshot.minute;
                    self.behind_min = 0.0;
                    self.tick.place = true;
                    // For `--open-panel person`, auto-select and zoom onto a living person near activity.
                    if let Some(ss) = self.screenshot.as_mut() {
                        if ss.cfg.camp_closeup {
                            // Prefer a standing camp that already has huts AND people near camp right now.
                            let best_group = snapshot.groups.iter().max_by_key(|g| {
                                let gp = Vec3::from_array(g.flag_pos);
                                let huts_near = snapshot
                                    .huts
                                    .iter()
                                    .filter(|h| {
                                        !h.abandoned
                                            && h.wood_kg > 0
                                            && Vec3::from_array(h.world_pos).distance_squared(gp)
                                                < 40.0 * 40.0
                                    })
                                    .count();
                                let people_near = snapshot
                                    .persons
                                    .iter()
                                    .filter(|p| {
                                        Vec3::from_array(p.world_pos).distance_squared(gp)
                                            < 26.0 * 26.0
                                    })
                                    .count();
                                (
                                    people_near > 0,
                                    huts_near > 0,
                                    people_near,
                                    huts_near,
                                    g.living_members,
                                )
                            });
                            if let Some(g) = best_group {
                                let gp = Vec3::from_array(g.flag_pos);
                                self.camera.target = gp + Vec3::new(0.0, 0.7, 0.0);
                                self.camera.distance = 22.0;
                                self.camera.pitch = 0.36;
                                self.camera.yaw = 0.54;
                            }
                        } else if ss.cfg.open_panel == InitialPanel::Person {
                            let hut_positions: Vec<Vec3> = snapshot
                                .huts
                                .iter()
                                .filter(|h| !h.abandoned && h.wood_kg > 0)
                                .map(|h| Vec3::from_array(h.world_pos))
                                .collect();
                            let target_person = snapshot
                                .persons
                                .iter()
                                .filter(|p| p.group_id.is_some())
                                .min_by(|a, b| {
                                    let da = hut_positions
                                        .iter()
                                        .map(|hp| {
                                            hp.distance_squared(Vec3::from_array(a.world_pos))
                                        })
                                        .fold(f32::INFINITY, f32::min);
                                    let db = hut_positions
                                        .iter()
                                        .map(|hp| {
                                            hp.distance_squared(Vec3::from_array(b.world_pos))
                                        })
                                        .fold(f32::INFINITY, f32::min);
                                    da.total_cmp(&db)
                                })
                                .or_else(|| snapshot.persons.first());
                            if let Some(p) = target_person {
                                self.followed_id = Some(p.id);
                                self.sim.send(SimCommand::SetFollowed(Some(p.id)));
                                self.camera.focus_closeup(Vec3::from_array(p.world_pos));
                                self.camera.follow_lock = true;
                            }
                        } else if let Some(g) = snapshot.groups.first() {
                            // Wide scenic valley angle framing active camps nicely.
                            let gp = Vec3::from_array(g.flag_pos);
                            self.camera.target = gp.lerp(self.camera.target, 0.55);
                            self.camera.distance =
                                (self.camera.valley_size_m * 0.42).clamp(240.0, 2_200.0);
                            self.camera.pitch = 0.52;
                            self.camera.yaw = 0.42;
                        }
                        let asked = match ss.cfg.open_panel {
                            InitialPanel::Story => Asked::Life(ss.cfg.person),
                            InitialPanel::Dead => Asked::Dead,
                            _ => Asked::Nothing,
                        };
                        self.story.open(asked);
                        self.sim.send(SimCommand::SetStory(asked));
                        if let Some(task) = &ss.cfg.watch {
                            let found = snapshot.persons.iter().find(|p| {
                                task_label(p.task).to_lowercase().contains(task.as_str())
                            });
                            if found.is_none() {
                                if ss.waited < MINUTES_PER_DAY {
                                    ss.waited += 1;
                                    self.sim.send(SimCommand::FastForwardDays {
                                        days: 0,
                                        extra_minutes: 1,
                                    });
                                    self.snap = Some(*snapshot);
                                    continue;
                                }
                                eprintln!("Nobody does '{task}' that day");
                            }
                            if let Some(p) = found {
                                self.followed_id = Some(p.id);
                                self.camera.focus_closeup(Vec3::from_array(p.world_pos));
                                self.camera.distance = 12.0;
                                self.camera.follow_lock = true;
                            }
                        }
                        self.camera.distance = ss.cfg.distance.unwrap_or(self.camera.distance);
                        self.camera.pitch = ss.cfg.pitch.unwrap_or(self.camera.pitch);
                        if ss.cfg.play_frames > 0 {
                            self.paused = false;
                            self.sim.send(SimCommand::SetPaused(false));
                        }
                        ss.ff_done = true;
                        ss.settle_frames = 0;
                    }
                    self.snap = Some(*snapshot);
                }
            }
        }
    }

    fn apply_plant_changes(&mut self, snap: &LiveSnapshot) {
        if let Some(world) = &mut self.world {
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
        }
    }

    fn handle_screenshot_driver(&mut self, ctx: &egui::Context) {
        let Some(ss) = self.screenshot.as_mut() else {
            return;
        };
        if self.world.is_none() || self.snap.is_none() {
            return;
        }
        if !ss.ff_sent {
            ss.ff_sent = true;
            let extra_minutes = i64::from(ss.cfg.hour.unwrap_or(12).min(23)) * 60;
            if ss.cfg.sim_days == 0 && extra_minutes == 0 {
                ss.ff_done = true;
            } else {
                self.sim.send(SimCommand::FastForwardDays {
                    days: ss.cfg.sim_days,
                    extra_minutes,
                });
            }
            return;
        }
        if !ss.ff_done {
            return;
        }
        // Wait for followed-person detail snapshot when person panel requested.
        if ss.cfg.open_panel == InitialPanel::Person
            && let Some(fid) = self.followed_id
            && self
                .snap
                .as_ref()
                .and_then(|s| s.followed.as_ref())
                .map(|f| f.id)
                != Some(fid)
        {
            return;
        }
        if self.story.asked() != Asked::Nothing && !self.story.is_here() {
            return;
        }
        // Check if captured screenshot arrived.
        let maybe_img = ss.captured.lock().ok().and_then(|mut g| g.take());
        if let Some(img) = maybe_img {
            let img = if let Some(strip) = ss.strip.as_mut() {
                strip.pictures.push(img);
                ss.request_sent = false;
                if strip.pictures.len() < ss.cfg.frames as usize {
                    return;
                }
                Arc::new(contact_sheet(&strip.pictures))
            } else {
                img
            };
            let w = img.resolution()[0] as u32;
            let h = img.resolution()[1] as u32;
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for px in img.pixels() {
                rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            if let Some(parent) = ss.cfg.path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = std::fs::create_dir_all(parent);
            }
            image::save_buffer(&ss.cfg.path, &rgba, w, h, image::ColorType::Rgba8)
                .unwrap_or_else(|e| eprintln!("Failed to save screenshot {:?}: {e}", ss.cfg.path));
            self.sim.send(SimCommand::Shutdown);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        ss.settle_frames += 1;
        if ss.cfg.frames > 1 {
            if ss.settle_frames >= 30 && ss.strip.is_none() {
                ss.strip = Some(Strip {
                    clock: self.display_minute,
                    asked: self.last_snap_minute,
                    ..Strip::default()
                });
            }
            return;
        }
        if ss.settle_frames >= 30 + ss.cfg.play_frames && !ss.request_sent {
            ss.request_sent = true;
            let slot = Arc::clone(&ss.captured);
            let ctx_cb = ctx.clone();
            ctx.request_screenshot(move |img| {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(img);
                }
                ctx_cb.request_repaint();
            });
        }
    }

    fn strip(&mut self) -> Option<&mut Strip> {
        self.screenshot.as_mut()?.strip.as_mut()
    }

    /// Seconds to move on by while filming a strip: none until the simulation has caught up and the
    /// last picture is taken.
    fn strip_tick(&mut self, ctx: &egui::Context) -> Option<f32> {
        let speed = SPEED_PRESETS[self.speed_idx].1.min(100_000.0);
        let minute = self.last_snap_minute;
        let ss = self.screenshot.as_mut()?;
        let strip = ss.strip.as_mut()?;
        let next = strip.clock + speed * f64::from(STRIP_DT);
        let need = next.floor() as i64;
        if ss.request_sent {
            return Some(0.0);
        }
        if minute < need {
            for _ in strip.asked..need {
                self.sim.send(SimCommand::StepMinute);
            }
            strip.asked = need;
            return Some(0.0);
        }
        strip.clock = next;
        strip.ticks += 1;
        self.display_minute = next;
        let every = (ss.cfg.frame_step / STRIP_DT).round().max(1.0) as u32;
        if strip.ticks.is_multiple_of(every) {
            ss.request_sent = true;
            let who = self.followed_id;
            let person =
                (self.snap.as_ref()).and_then(|s| s.persons.iter().find(|p| Some(p.id) == who));
            println!(
                "{:3} {:9.2} min  {:<12} at {:.1?}",
                strip.pictures.len(),
                next,
                person.map_or("", |p| task_label(p.task)),
                who.and_then(|id| self.frame_scratch.drawn_pos(id)),
            );
            let slot = Arc::clone(&ss.captured);
            let ctx_cb = ctx.clone();
            ctx.request_screenshot(move |img| {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(img);
                }
                ctx_cb.request_repaint();
            });
        }
        Some(STRIP_DT)
    }

    fn set_followed(&mut self, id: Option<usize>) {
        self.followed_id = id;
        self.sim.send(SimCommand::SetFollowed(id));
        if let Some(id) = id {
            self.show_person_panel = true;
            // An open story turns to whoever is chosen.
            if self.story.asked() != Asked::Nothing {
                self.open_story(Asked::Life(id));
            }
        } else {
            self.camera.follow_lock = false;
        }
    }

    fn open_story(&mut self, asked: Asked) {
        self.show_person_panel |= asked != Asked::Nothing;
        self.story.open(asked);
        self.sim.send(SimCommand::SetStory(asked));
    }

    fn draw_story(&mut self, ui: &mut Ui) {
        let widest = ui.available_width() * 0.6;
        Panel::right("life-story")
            .default_size(400.0_f32.min(widest))
            .min_size(340.0_f32.min(widest))
            .max_size(widest)
            .resizable(true)
            .frame(
                UiFrame::new()
                    .fill(PANEL_BG)
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0, BORDER_COL)),
            )
            .show(ui, |ui| {
                let (back, close) = top_line(ui, self.story.asked());
                let go = self.story.show(ui);
                if back || close {
                    self.show_person_panel = !close;
                    self.open_story(Asked::Nothing);
                }
                match go {
                    Some(Go::Person { id, alive }) => {
                        self.set_followed(Some(id));
                        let snap = self.snap.as_ref().filter(|_| alive);
                        let person = snap.and_then(|s| s.persons.iter().find(|p| p.id == id));
                        if let Some(p) = person {
                            self.camera.focus_closeup(Vec3::from_array(p.world_pos));
                        }
                    }
                    Some(Go::Place(at)) => {
                        self.camera.follow_lock = false;
                        self.camera.focus_closeup(at);
                    }
                    None => {}
                }
            });
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, dt: f32) {
        if ctx.egui_wants_keyboard_input() || self.show_new_run_modal {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(Key::Space) {
                self.paused = !self.paused;
                self.sim.send(SimCommand::SetPaused(self.paused));
            }
            if i.key_pressed(Key::Period) {
                self.paused = true;
                self.sim.send(SimCommand::SetPaused(true));
                self.sim.send(SimCommand::StepMinute);
            }
            if i.key_pressed(Key::R)
                && let Some(world) = &self.world
            {
                self.camera.reset(world.mean_height_m);
            }
            if i.key_pressed(Key::F) && self.followed_id.is_some() {
                self.camera.follow_lock = !self.camera.follow_lock;
            }
            if i.key_pressed(Key::Escape) {
                self.groups.choose(None);
            }
            if i.key_pressed(Key::G) {
                self.finder.open = !self.finder.open;
            }
            let pan_speed = self.camera.distance * 0.85 * dt;
            let mut right = 0.0;
            let mut fwd = 0.0;
            if i.key_down(Key::W) || i.key_down(Key::ArrowUp) {
                fwd += pan_speed;
            }
            if i.key_down(Key::S) || i.key_down(Key::ArrowDown) {
                fwd -= pan_speed;
            }
            if i.key_down(Key::D) || i.key_down(Key::ArrowRight) {
                right += pan_speed;
            }
            if i.key_down(Key::A) || i.key_down(Key::ArrowLeft) {
                right -= pan_speed;
            }
            if right != 0.0 || fwd != 0.0 {
                self.camera.follow_lock = false;
                self.camera.pan_ground(right, fwd);
            }
            let orbit_speed = 1.6 * dt;
            if i.key_down(Key::Q) {
                self.camera.orbit(-orbit_speed, 0.0);
            }
            if i.key_down(Key::E) {
                self.camera.orbit(orbit_speed, 0.0);
            }
        });
    }

    fn draw_top_bar(&mut self, ui: &mut Ui) {
        Panel::top("top-playback-bar")
            .frame(
                UiFrame::new()
                    .fill(CARD_BG)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0, BORDER_COL)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);
                // Row 1: Controls & panel toggles.
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("New Run").strong().color(INK_MAIN))
                                .fill(Color32::from_rgb(44, 54, 68))
                                .stroke(Stroke::new(1.0, BORDER_COL)),
                        )
                        .clicked()
                    {
                        self.draft_settings = self.active_settings;
                        self.show_new_run_modal = true;
                    }
                    ui.separator();

                    let play_label = if self.paused { "▶ Play" } else { "⏸ Pause" };
                    let play_fill = if self.paused {
                        Color32::from_rgb(42, 92, 98)
                    } else {
                        Color32::from_rgb(44, 54, 68)
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(play_label).strong().color(INK_MAIN))
                                .fill(play_fill)
                                .stroke(Stroke::new(1.0, BORDER_COL)),
                        )
                        .clicked()
                    {
                        self.paused = !self.paused;
                        self.sim.send(SimCommand::SetPaused(self.paused));
                    }
                    if ui
                        .button("Step +1m")
                        .on_hover_text("Step one minute (.)")
                        .clicked()
                    {
                        self.paused = true;
                        self.sim.send(SimCommand::SetPaused(true));
                        self.sim.send(SimCommand::StepMinute);
                    }

                    ui.separator();
                    for (idx, (label, speed)) in SPEED_PRESETS.iter().enumerate() {
                        let selected = self.speed_idx == idx;
                        if ui.selectable_label(selected, *label).clicked() {
                            self.speed_idx = idx;
                            self.sim.send(SimCommand::SetSpeed(*speed));
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Reset (R)").clicked()
                            && let Some(w) = &self.world
                        {
                            self.camera.reset(w.mean_height_m);
                        }
                        if self.followed_id.is_some() {
                            ui.toggle_value(&mut self.camera.follow_lock, "Lock");
                        }
                        ui.toggle_value(&mut self.show_person_panel, "Person");
                        let groups = ui.toggle_value(&mut self.groups.open, "Groups");
                        if groups.on_hover_text("Every group and its people").clicked()
                            && self.groups.open
                            && narrow(ui.ctx())
                        {
                            self.show_person_panel = false;
                        }
                        ui.toggle_value(&mut self.show_analytics_panel, "Analytics");
                        ui.toggle_value(&mut self.show_feed, "Events");
                        ui.toggle_value(&mut self.finder.open, "Find (G)");
                        draw_volume(ui, &mut self.sound);
                    });
                });

                // Row 2: Live clock, valley status & telemetry.
                if let Some(snap) = &self.snap {
                    ui.horizontal(|ui| {
                        let mut clock = format!(
                            "{:02}:{:02}",
                            snap.minute_of_day / 60,
                            snap.minute_of_day % 60
                        );
                        if SPEED_PRESETS[self.speed_idx].1 < 1.0 {
                            let s = (self.display_minute - snap.minute as f64) * 60.0;
                            clock += &format!(":{:02}", s.clamp(0.0, 59.0) as u32);
                        }
                        let sname = season_name(snap.season);
                        let hcrop = crop_name(snap.hazel_crop);
                        let bcrop = crop_name(snap.berry_crop);
                        ui.label(
                            RichText::new(format!(
                                "Day {} · {clock} · Yr {} {} · Hazel: {} · Berries: {}",
                                snap.day + 1,
                                snap.year + 1,
                                sname,
                                hcrop,
                                bcrop
                            ))
                            .strong()
                            .color(INK_MAIN),
                        );
                        ui.separator();
                        let mut weather = format!("{} · {}", degrees(snap.sky.air), snap.sky.words());
                        if let Some(lies) = snap.sky.on_the_ground() {
                            weather += &format!(" · {lies}");
                        }
                        ui.label(RichText::new(weather).strong().color(INK_MAIN))
                            .on_hover_text(format!(
                                "In the valley bottom. Wind {:.0} m/s, cloud {:.0}%, rain {:.1} mm/h.",
                                snap.sky.wind,
                                snap.sky.cloud * 100.0,
                                snap.sky.rain + snap.sky.snowfall,
                            ));
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Alive {} ({} u15) · B {} · D {} · Grps {} · Shelters {}/{}",
                                snap.living,
                                snap.under_15,
                                snap.births_total,
                                snap.deaths_total,
                                snap.active_groups,
                                snap.whole_huts,
                                snap.total_huts
                            ))
                            .color(INK_MAIN),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut text = format!("{:.0} FPS", self.fps_ewma);
                            if SPEED_PRESETS[self.speed_idx].1 >= MINUTES_PER_DAY as f64 {
                                text += &format!(" · {:.2} d/s", snap.actual_days_per_sec);
                            }
                            ui.label(RichText::new(text).monospace().color(INK_MUTED));
                        });
                    });
                }
            });
    }

    fn draw_groups_panel(&mut self, ui: &mut Ui) {
        self.groups.open &= !(self.show_person_panel && narrow(ui.ctx()));
        if !self.groups.open {
            return;
        }
        Panel::left(groups::PANEL)
            .default_size(310.0)
            .min_size(260.0)
            .resizable(true)
            .frame(
                UiFrame::new()
                    .fill(PANEL_BG)
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0, BORDER_COL)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Groups").color(INK_MAIN).size(16.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            self.groups.open = false;
                        }
                    });
                });
                let year = self.active_settings.days_per_year;
                match self.groups.show(ui, self.followed_id, year) {
                    Some(groups::Go::Camp(camp)) => self.go_to_group(camp),
                    Some(groups::Go::Person(id)) => {
                        let beside = self.show_person_panel;
                        self.set_followed(Some(id));
                        // The list they were clicked in stays.
                        self.show_person_panel = beside || !narrow(ui.ctx());
                        self.go_to(Kind::Person, Found::Person(id));
                    }
                    None => {}
                }
            });
    }

    /// Marks the people of a group and sets out to its camp.
    fn go_to_group(&mut self, camp: Camp) {
        self.groups.choose(Some(camp));
        if let Some(id) = camp {
            self.go_to(Kind::Camp, Found::Camp(id));
        }
    }

    fn go_to(&mut self, kind: Kind, thing: Found) {
        let mut finder = std::mem::take(&mut self.finder);
        if let Some(shown) = self.shown() {
            finder.go_to(&shown, kind, thing, &self.camera);
        }
        self.finder = finder;
        self.camera.follow_lock = false;
    }

    /// Outlines everybody of the chosen group, in sight or not, with their names over them.
    fn draw_group(&self, ui: &Ui, rect: Rect) {
        let Some(camp) = self.groups.chosen() else {
            return;
        };
        let Some(snap) = &self.snap else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let size = GVec2::new(rect.width(), rect.height());
        let colour = group_colour(camp);
        let mut heads = Vec::new();
        for p in snap.persons.iter().filter(|p| p.group_id == camp) {
            let who = Found::Person(p.id);
            let drawn = &self.frame_scratch;
            let foot = drawn.drawn_pos(p.id);
            let foot = foot.unwrap_or(Vec3::from_array(p.world_pos));
            let top = self.top_of(who).unwrap_or(foot + Vec3::Y);
            let Some((px, _)) = self.camera.project_to_screen(top, size) else {
                continue;
            };
            let at = rect.min + Vec2::new(px.x, px.y);
            if self.camera.distance > MARKED_M || drawn.drawn.bounds(who).is_none() {
                painter.circle_stroke(at, 8.0, Stroke::new(2.0, colour));
                heads.push((at - Vec2::new(0.0, 8.0), p.id));
            } else {
                self.draw_rim(&painter, rect, who, true, colour);
                heads.push((at, p.id));
            }
        }
        groups::names(&painter, heads, colour);
    }

    fn draw_person_panel(&mut self, ui: &mut Ui) {
        if !self.show_person_panel {
            return;
        }
        if self.story.asked() != Asked::Nothing {
            return self.draw_story(ui);
        }
        Panel::right("person-inspector")
            .default_size(310.0)
            .resizable(true)
            .frame(
                UiFrame::new()
                    .fill(PANEL_BG)
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0, BORDER_COL)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Person Inspector").color(INK_MAIN).size(16.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            self.show_person_panel = false;
                        }
                        if self.followed_id.is_some() && ui.small_button("Clear").clicked() {
                            self.set_followed(None);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if let Some(id) = self.followed_id
                        && ui.button("Life story").clicked()
                    {
                        self.open_story(Asked::Life(id));
                    }
                    if ui.button("Those who died").clicked() {
                        self.open_story(Asked::Dead);
                    }
                });
                ui.separator();

                let detail_opt = self.snap.as_ref().and_then(|s| s.followed.clone());
                let Some(d) = detail_opt else {
                    ui.label(
                        RichText::new("Click a person in the 3D valley, Skill Triangle, or Relationship Graph to inspect.")
                            .color(INK_MUTED),
                    );
                    return;
                };

                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.render_person_detail(ui, &d);
                });
            });
    }

    fn render_person_detail(&mut self, ui: &mut Ui, d: &FollowedDetail) {
        let [gr, gg, gb] = group_rgb_u8(d.group_id);
        let group_col = Color32::from_rgb(gr, gg, gb);
        let yrs = d.age_milli / 1_000;
        let months = ((d.age_milli % 1_000) * 12) / 1_000;

        ui.horizontal(|ui| {
            let (badge_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            ui.painter()
                .circle_filled(badge_rect.center(), 6.0, group_col);
            ui.label(
                RichText::new(format!("Forager {}", d.id + 1))
                    .strong()
                    .size(16.0)
                    .color(INK_MAIN),
            );
            let grp_label = d
                .group_id
                .map_or("Ungrouped".to_string(), |g| format!("Group {}", g + 1));
            ui.label(RichText::new(grp_label).color(group_col).strong());
        });
        ui.label(
            RichText::new(format!(
                "{} · {}y {}m · {}",
                age_label(d.sex, d.age_milli),
                yrs,
                months,
                if d.alive {
                    "Alive".to_string()
                } else {
                    let causes: Vec<&str> = d
                        .death_causes
                        .iter()
                        .copied()
                        .map(death_cause_label)
                        .collect();
                    if causes.is_empty() {
                        "Deceased".to_string()
                    } else {
                        format!("Deceased ({})", causes.join(", "))
                    }
                }
            ))
            .color(if d.alive { INK_MUTED } else { ACCENT_RUST }),
        );

        ui.add_space(6.0);
        card(ui, |ui| {
            kv_row(ui, "Task", task_label(d.task));
            kv_row(ui, "Reason", reason_label(d.reason));
            kv_row(ui, "Route", &d.route_desc);
        });

        ui.add_space(6.0);
        card(ui, |ui| person_badges(ui, &d.lore));

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Needs & Stores").strong().color(INK_MAIN));
            bar_row(
                ui,
                "Energy",
                (d.energy_kcal as f32 / d.reserve_max_kcal as f32).clamp(0.0, 1.0),
                format!("{} / {} kcal", d.energy_kcal, d.reserve_max_kcal),
                ACCENT_MOSS,
            );
            bar_row(
                ui,
                "Thirst",
                (d.water_deficit_ml as f32 / d.thirst_fatal_ml as f32).clamp(0.0, 1.0),
                format!(
                    "{} / {} ml{}",
                    d.water_deficit_ml,
                    d.thirst_fatal_ml,
                    if d.water_deficit_ml >= d.thirst_urgent_ml {
                        " (!)"
                    } else {
                        ""
                    }
                ),
                ACCENT_COBALT,
            );
            bar_row(
                ui,
                "Sleep pressure",
                d.sleep_pressure_pct as f32 / 100.0,
                format!("{}%", d.sleep_pressure_pct),
                ACCENT_RUST,
            );
            bar_row(
                ui,
                "Melatonin",
                d.melatonin_pct as f32 / 100.0,
                format!("{}% of its nightly peak", d.melatonin_pct),
                ACCENT_COBALT,
            );
            bar_row(
                ui,
                "Warmth",
                // The heart stops at 30.
                ((d.core - 30.0) / 7.0).clamp(0.0, 1.0),
                {
                    let mut text = format!("{:.1} °C inside", d.core);
                    if d.wet_ml > 0 {
                        text += ", wet";
                    }
                    if d.cold_kcal_per_hour > 0 {
                        text += &format!(", cold costs {} kcal/h", d.cold_kcal_per_hour);
                    }
                    text
                },
                ACCENT_RUST,
            );
            bar_row(
                ui,
                "Comfort",
                d.comfort_pct.unwrap_or(0) as f32 / 100.0,
                d.comfort_pct.map_or_else(
                    || "not slept yet".to_owned(),
                    |pct| format!("{pct}%, on {}", d.bed.to_lowercase()),
                ),
                ACCENT_MOSS,
            );
            bar_row(
                ui,
                "Load",
                (d.load_kg as f32 / d.load_cap_kg as f32).clamp(0.0, 1.0),
                format!(
                    "{} / {} kg ({} kcal, {} kg wood)",
                    d.load_kg, d.load_cap_kg, d.carried_food_kcal, d.carried_wood_kg
                ),
                ACCENT_OCHRE,
            );
            bar_row(
                ui,
                if d.household_size > 1 {
                    "Household store"
                } else {
                    "Store"
                },
                (d.store_days as f32 / 30.0).clamp(0.0, 1.0),
                match d.household_size {
                    0 | 1 => format!("{} kcal (~{} d)", d.store_kcal, d.store_days),
                    n => format!("{} kcal (~{} d for {n})", d.store_kcal, d.store_days),
                },
                ACCENT_TERRA,
            );
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Body & Big Five").strong().color(INK_MAIN));
            ui.label(
                RichText::new(format!(
                    "{} cm · {} kg · {} kg grip",
                    d.height_cm, d.weight_kg, d.grip_kg
                ))
                .color(INK_MUTED),
            );
            for (name, val) in [
                ("Openness", d.traits[0]),
                ("Conscient.", d.traits[1]),
                ("Extraversion", d.traits[2]),
                ("Agreeable.", d.traits[3]),
                ("Neuroticism", d.traits[4]),
            ] {
                signed_bar_row(ui, name, (val as f32 / 3_000.0).clamp(-1.0, 1.0));
            }
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Family").strong().color(INK_MAIN));
            kv_row(
                ui,
                "Partner",
                &d.partner_id
                    .map_or("—".to_string(), |i| format!("Forager {}", i + 1)),
            );
            let parents = format!(
                "{} / {}",
                d.mother_id
                    .map_or("—".to_string(), |i| format!("F{}", i + 1)),
                d.father_id
                    .map_or("—".to_string(), |i| format!("F{}", i + 1))
            );
            kv_row(ui, "Parents (M/F)", &parents);
            kv_row(ui, "Living children", &d.living_children.to_string());
            let mut flags = Vec::new();
            if d.pregnant {
                flags.push("Pregnant");
            }
            if d.nursing {
                flags.push("Carrying/Nursing");
            }
            if let Some(cid) = d.carried_by {
                ui.label(
                    RichText::new(format!("Carried by Forager {}", cid + 1))
                        .color(ACCENT_TEAL)
                        .small(),
                );
            }
            if !flags.is_empty() {
                ui.label(RichText::new(flags.join(" · ")).color(ACCENT_PLUM).small());
            }
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("By the fire").strong().color(INK_MAIN));
            let evening = &d.evening;
            for words in [&evening.now, &evening.heard].into_iter().flatten() {
                ui.label(sentence(words, 12.0));
            }
            kv_row(ui, "Tales they can tell", &evening.tales.to_string());
            kv_row(
                ui,
                "Heard good of them",
                &format!("{} people", evening.well_spoken),
            );
            if evening.ill_spoken > 0 {
                kv_row(
                    ui,
                    "Heard bad of them",
                    &format!("{} people", evening.ill_spoken),
                );
            }
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Practice & Tools").strong().color(INK_MAIN));
            kv_row(
                ui,
                "Foraging",
                &format!(
                    "{} (talent {:+.1})",
                    d.forage_skill,
                    d.forage_talent as f32 / 1000.0
                ),
            );
            kv_row(
                ui,
                "Wood",
                &format!(
                    "{} (talent {:+.1})",
                    d.wood_skill,
                    d.wood_talent as f32 / 1000.0
                ),
            );
            kv_row(
                ui,
                "Craft",
                &format!(
                    "{} (talent {:+.1})",
                    d.craft_skill,
                    d.craft_talent as f32 / 1000.0
                ),
            );
            let axe_txt = if d.has_axe {
                format!(
                    "Axe ({} logs left){}",
                    d.axe_logs_left,
                    if d.has_spare_axe { " + spare" } else { "" }
                )
            } else {
                "No axe".to_string()
            };
            kv_row(ui, "Tool", &axe_txt);
            let spear = d.spear_worn_pct.map(|worn| format!("{worn}% worn"));
            kv_row(ui, "Fishing spear", spear.as_deref().unwrap_or("None"));
            let stick = d.digging_stick_worn_pct.map(|worn| format!("{worn}% worn"));
            kv_row(ui, "Digging stick", stick.as_deref().unwrap_or("None"));
            let gear = &d.gear;
            let much = |cm: i32| match cm {
                0 => "none".to_string(),
                _ => format!("{:.1} m", cm as f32 * 0.01),
            };
            let w = &d.weapons;
            let spears = match (w.spears, w.poles) {
                (0, 0) => "None".to_string(),
                (n, 0) => n.to_string(),
                (n, poles) => format!("{n}, and {poles} not yet pointed"),
            };
            kv_row(ui, "Spears", &spears);
            if w.thrown > 0 {
                kv_row(ui, "Spears thrown so far", &w.thrown.to_string());
            }
            let bow = match (w.bows, w.staves) {
                (0, 0) => "None".to_string(),
                (0, _) => "Has a stave for one".to_string(),
                (n, _) => n.to_string(),
            };
            kv_row(ui, "Bows", &bow);
            if w.arrows + w.shafts > 0 {
                let arrows = match w.shafts {
                    0 => w.arrows.to_string(),
                    n => format!("{}, and {n} shafts", w.arrows),
                };
                kv_row(ui, "Arrows", &arrows);
            }
            if w.shot > 0 {
                kv_row(ui, "Arrows shot so far", &w.shot.to_string());
            }
            kv_row(ui, "Stone flakes", &gear.flakes.to_string());
            kv_row(ui, "Bark strips", &much(gear.strips_cm().0));
            kv_row(ui, "Nettle fibre", &much(gear.fibre.0));
            kv_row(ui, "Cord", &much(gear.cord.0));
            let carries = match (gear.tray.is_some(), gear.strap.is_some()) {
                (true, true) => "A bark tray and a strap",
                (true, false) => "A bark tray",
                (false, true) => "A strap",
                (false, false) => "Only their arms",
            };
            kv_row(ui, "To carry with", carries);
            let water = match d.bucket {
                None => "No bucket".to_string(),
                Some(Held { litres, .. }) if litres < 0.05 => "The bucket is empty".to_string(),
                Some(Held { litres, ice: false }) => format!("{litres:.1} l"),
                Some(Held { litres, ice: true }) => format!("{litres:.1} l, frozen"),
            };
            kv_row(ui, "Water at home", &water);
            for (bit, name) in [(0, "Flaked"), (1, "Tranchet"), (2, "Ground")] {
                let status = if (d.axe_known_mask & (1 << bit)) != 0 {
                    format!("Known ({})", d.axe_proficiency[bit])
                } else if (d.axe_ideas_mask & (1 << bit)) != 0 {
                    "Idea".to_string()
                } else {
                    "—".to_string()
                };
                kv_row(ui, name, &status);
            }
        });

        ui.add_space(6.0);
        let mut jump_to: Option<usize> = None;
        card(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Social Ties ({} known, {} close)",
                    d.total_ties, d.close_ties
                ))
                .strong()
                .color(INK_MAIN),
            );
            for t in &d.top_ties {
                ui.horizontal(|ui| {
                    let lbl = format!(
                        "F{}{}",
                        t.other_id + 1,
                        if t.other_alive { "" } else { " †" }
                    );
                    if ui.small_button(lbl).clicked() {
                        jump_to = Some(t.other_id);
                    }
                    ui.label(
                        RichText::new(format!(
                            "fam {} · cr {} · gr {}",
                            t.familiarity, t.credit, t.grievance
                        ))
                        .small()
                        .color(if t.grievance > 20 {
                            ACCENT_RUST
                        } else {
                            INK_MUTED
                        }),
                    );
                });
            }
        });
        if let Some(target) = jump_to {
            self.set_followed(Some(target));
        }
    }

    fn draw_analytics_panel(&mut self, ui: &mut Ui) {
        if !self.show_analytics_panel {
            return;
        }
        analytics_panel(ui.available_height(), self.panel_height)
            .frame(
                UiFrame::new()
                    .fill(PANEL_BG)
                    .inner_margin(Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0, BORDER_COL)),
            )
            .show(ui, |ui| {
                fill_panel(ui);
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (AnalyticsTab::Macroeconomy, "Macroeconomy"),
                        (AnalyticsTab::FoodSurvival, "Food & Survival"),
                        (AnalyticsTab::Demographics, "People & Demographics"),
                        (AnalyticsTab::WorkTime, "Work & Time"),
                        (AnalyticsTab::SkillsRelations, "Practice & Relationships"),
                        (AnalyticsTab::Inventions, "Skills & Inventions"),
                    ] {
                        if ui
                            .selectable_label(self.analytics_tab == tab, label)
                            .clicked()
                        {
                            self.analytics_tab = tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            self.show_analytics_panel = false;
                        }
                    });
                });
                ui.separator();

                let (clicked_pid, clicked_pos) = {
                    let Some(snap) = &self.snap else {
                        ui.label("Waiting for first snapshot...");
                        return;
                    };

                    let place_of = |pid: usize| {
                        let person = snap.persons.iter().find(|p| p.id == pid);
                        person.map(|p| Vec3::from_array(p.world_pos))
                    };
                    match self.analytics_tab {
                        AnalyticsTab::Macroeconomy => {
                            draw_macro_tab(ui, snap);
                            (None, None)
                        }
                        AnalyticsTab::FoodSurvival => {
                            draw_food_tab(ui, snap);
                            (None, None)
                        }
                        AnalyticsTab::Demographics => {
                            draw_demographics_tab(ui, snap);
                            (None, None)
                        }
                        AnalyticsTab::WorkTime => {
                            draw_work_tab(ui, snap);
                            (None, None)
                        }
                        AnalyticsTab::SkillsRelations => {
                            let clicked = draw_skills_relations_tab(ui, snap, self.followed_id);
                            (clicked, clicked.and_then(place_of))
                        }
                        AnalyticsTab::Inventions => {
                            let clicked = draw_inventions_tab(ui, snap);
                            (clicked, clicked.and_then(place_of))
                        }
                    }
                };
                if let Some(pid) = clicked_pid {
                    self.set_followed(Some(pid));
                    if let Some(wp) = clicked_pos {
                        self.camera.focus_closeup(wp);
                    }
                }
            });
    }

    fn draw_viewport(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }

        let response = ui.allocate_rect(rect, Sense::click_and_drag());

        // Minimap bounds (bottom-left corner inside the 3D viewport).
        let mini_size = 148.0_f32.min(rect.width() * 0.25).min(rect.height() * 0.42);
        let mini_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.bottom() - mini_size - 12.0),
            Vec2::splat(mini_size),
        );
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());
        let over_minimap = pointer_pos.is_some_and(|p| mini_rect.contains(p));

        let size = GVec2::new(rect.width(), rect.height());
        let local = |p: Pos2| GVec2::new(p.x - rect.left(), p.y - rect.top());
        // At high speeds they are gone by the time the button comes up, so what counts is what was
        // shown under the pointer when it went down.
        if response.contains_pointer() && !over_minimap && ui.input(|i| i.pointer.primary_pressed())
        {
            self.pressed = pointer_pos.and_then(|p| self.pointed_at(local(p), size));
        }

        let fast_mode = SPEED_PRESETS[self.speed_idx].1 >= MINUTES_PER_DAY as f64;
        if let (Some(world), Some(snap)) = (&self.world, &self.snap) {
            let minute = self.display_minute;
            self.frame_scratch
                .move_people(world, snap, minute, !fast_mode, self.tick);
            self.tick.place = false;
        }

        // Camera follow lock tracks the selected person smoothly.
        if self.camera.follow_lock
            && let Some(fid) = self.followed_id
            && let Some(snap) = &self.snap
            && let Some(person) = snap.persons.iter().find(|p| p.id == fid)
        {
            let target = self.frame_scratch.drawn_pos(fid).unwrap_or_else(|| {
                interpolated_person_pos(person, &snap.persons, self.display_minute, !fast_mode)
            });
            // Keep level with them however fast they go, and drift to the middle.
            if let Some((id, from)) = self.follow_from
                && id == fid
            {
                self.camera.target += target - from;
            }
            self.camera.target = self.camera.target.lerp(target, 0.22);
            self.follow_from = Some((fid, target));
        } else {
            self.follow_from = None;
        }

        // Camera drag/orbit/zoom/pick (only outside minimap, and not while taking a picture).
        if !over_minimap && self.screenshot.is_none() {
            if response.dragged_by(egui::PointerButton::Primary) {
                let delta = response.drag_delta();
                if delta.length_sq() > 0.0 {
                    self.camera.follow_lock = false;
                    self.camera.pan_pixels(delta.x, delta.y, rect.height());
                }
            }
            if response.dragged_by(egui::PointerButton::Secondary) {
                let delta = response.drag_delta();
                self.camera.orbit(-delta.x * 0.006, delta.y * 0.005);
            }
            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.01 {
                    let factor = (1.0 - scroll * 0.0018).clamp(0.75, 1.32);
                    self.camera.zoom(factor);
                }
            }
            if response.clicked_by(egui::PointerButton::Primary) {
                let click = response.interact_pointer_pos();
                let found = (self.pressed.take()).or_else(|| self.pointed_at(local(click?), size));
                self.choose(found);
            }
        }

        self.steer_to_found(ui);

        // Emit custom wgpu 3D callback covering the exact viewport rect.
        if let (Some(world), Some(snap)) = (&mut self.world, &self.snap) {
            let ppp = ui.ctx().pixels_per_point();
            let width_px = (rect.width() * ppp).round().max(1.0) as u32;
            let height_px = (rect.height() * ppp).round().max(1.0) as u32;
            let aspect = rect.width() / rect.height().max(1.0);
            let scenery = self.scenery.take();
            world.plants.show_midway(&self.frame_scratch.works.plants);
            let plant_writes = world.plants.take_writes();
            let frame_data = build_frame_data(
                world,
                scenery,
                plant_writes,
                snap,
                &self.camera,
                aspect,
                self.display_minute,
                fast_mode,
                self.followed_id,
                self.scene_s,
                self.target_is_srgb,
                &mut self.frame_scratch,
            );
            let cb = egui_wgpu::Callback::new_paint_callback(
                rect,
                SizedValleyCallback {
                    width_px,
                    height_px,
                    data: Arc::new(frame_data),
                },
            );
            ui.painter().add(cb);

            // From high up the trees hide people, so mark where everyone is.
            if self.camera.distance > MARKED_M {
                let size = GVec2::new(rect.width(), rect.height());
                let painter = ui.painter().with_clip_rect(rect);
                for p in &snap.persons {
                    let pos = self.frame_scratch.drawn_pos(p.id);
                    let at = pos.unwrap_or(Vec3::from_array(p.world_pos));
                    if let Some((px, _)) = self.camera.project_to_screen(at, size) {
                        let [r, g, b] = group_rgb_u8(p.group_id);
                        painter.circle(
                            rect.min + Vec2::new(px.x, px.y),
                            3.5,
                            Color32::from_rgb(r, g, b),
                            Stroke::new(1.2, Color32::WHITE),
                        );
                    }
                }
            }

            self.pointer = response.hover_pos().filter(|_| !over_minimap);
            if let Some(ss) = self.screenshot.as_ref().filter(|ss| ss.cfg.point) {
                self.pointer = self.place_to_point_at(rect, ss.cfg.find.is_some());
            }
            self.pointed = self.pointer.and_then(|p| self.pointed_at(local(p), size));
            if self.pointed.is_some() && !response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            self.draw_group(ui, rect);
            self.draw_found(ui, rect);
            self.draw_marks(ui, rect);
            let (Some(_), Some(snap)) = (&self.world, &self.snap) else {
                return;
            };

            // Draw interactive minimap overlay in bottom-left corner.
            draw_minimap(
                ui,
                mini_rect,
                snap,
                self.minimap_tex.as_ref(),
                &mut self.camera,
                self.followed_id,
                self.display_minute,
                fast_mode,
            );

            // Subtle viewport control hint (top-left pill).
            let hint_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 12.0, rect.top() + 10.0),
                Vec2::new(372.0, 22.0),
            );
            // Not under the list of events, which takes the right of the view.
            if hint_rect.right() < rect.right() - rect.width() * 0.4 - 12.0 {
                ui.painter().rect_filled(
                    hint_rect,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(16, 20, 26, 195),
                );
                ui.painter().text(
                    hint_rect.center(),
                    Align2::CENTER_CENTER,
                    "LMB drag: Pan · RMB/QE: Orbit · Wheel: Zoom · Click: Follow or look inside",
                    FontId::proportional(11.5),
                    INK_MAIN,
                );
            }
            self.draw_feed(ui, rect);
            self.draw_find_list(ui, rect, mini_rect);
        } else {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, PANEL_BG);
            let msg = self.error_text.as_deref().unwrap_or(&self.status_text);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                msg,
                FontId::proportional(16.0),
                INK_MAIN,
            );
        }
    }

    fn scene(&self) -> Option<Scene<'_>> {
        Some(Scene {
            world: self.world.as_ref()?,
            snap: self.snap.as_ref()?,
            camps: &self.frame_scratch.camps,
            works: &self.frame_scratch.works,
            second: self.display_minute * 60.0,
        })
    }

    /// Who or what is at a place of the view, as it was last drawn.
    fn pointed_at(&self, px: GVec2, size: GVec2) -> Option<Found> {
        self.scene()?
            .pointed(&self.frame_scratch.drawn, &self.camera, px, size)
    }

    fn shown(&self) -> Option<Shown<'_>> {
        Some(Shown {
            scene: self.scene()?,
            scratch: &self.frame_scratch,
        })
    }

    /// The top of the middle of something, to put a mark over.
    fn top_of(&self, thing: Found) -> Option<Vec3> {
        if let Some((low, high)) = self.frame_scratch.drawn.bounds(thing) {
            return Some(((low + high) * 0.5).with_y(high.y));
        }
        let shown = self.shown()?;
        let at = shown.place(thing)?;
        let high = shown.scene.outline(thing).map_or(2.5, |(_, high)| high);
        let mut ground = Ground::new(&shown.scene.world.nav.mesh, shown.scene.world.half_cm);
        Some(Vec3::new(at.x, ground.height(at.x, at.y) + high, at.y))
    }

    /// Sets out to the next nearest of a kind and shows what there is to say of it.
    fn find(&mut self, kind: Kind, now: f64) {
        let mut finder = std::mem::take(&mut self.finder);
        let here = self.looked_at();
        let found = self
            .shown()
            .and_then(|shown| finder.go(&shown, kind, &self.camera, here));
        self.finder = finder;
        if found.is_some() {
            self.camera.follow_lock = false;
            self.choose(found);
            self.marked = found.map(|thing| (thing, now + find::MARK_S));
        }
    }

    /// What the panels tell about.
    fn looked_at(&self) -> Option<Found> {
        self.chosen.or(self.followed_id.map(Found::Person))
    }

    /// Moves the camera on to what was found and keeps that in view.
    fn steer_to_found(&mut self, ui: &Ui) {
        let mut find = None;
        let mut group = None;
        if let Some(ss) = self.screenshot.as_mut().filter(|ss| ss.ff_done)
            && !ss.found
        {
            ss.found = true;
            find = ss.cfg.find;
            group = ss.cfg.group;
            self.finder.open |= ss.cfg.find_open;
        }
        let now = ui.input(|i| i.time);
        if let Some(camp) = group {
            self.go_to_group(camp);
        }
        if let Some((kind, times)) = find {
            for _ in 0..times {
                self.find(kind, now);
            }
            self.marked = self.marked.map(|(thing, _)| (thing, f64::INFINITY));
        }
        let dt = if self.screenshot.is_some() {
            0.1
        } else {
            ui.input(|i| i.stable_dt).min(0.1)
        };
        let mut finder = std::mem::take(&mut self.finder);
        let mut camera = self.camera;
        let arrived = self
            .shown()
            .and_then(|shown| finder.steer(&shown, &mut camera, dt));
        (self.finder, self.camera) = (finder, camera);
        if arrived.is_some() && self.screenshot.is_none() {
            self.marked = arrived.map(|thing| (thing, now + find::MARK_S));
        }
        if matches!(arrived, Some(Found::Person(_))) {
            self.camera.follow_lock = true;
        }
    }

    /// Where the pointer goes in a picture: onto what was found, or else the person nearest to the
    /// middle.
    fn place_to_point_at(&self, rect: Rect, found: bool) -> Option<Pos2> {
        let size = GVec2::new(rect.width(), rect.height());
        let snap = self.snap.as_ref()?;
        let people = snap.persons.iter().map(|p| Found::Person(p.id));
        let whom: Vec<Found> = match self.looked_at().filter(|_| found) {
            Some(thing) => vec![thing],
            None => people.collect(),
        };
        let places = whom.into_iter().filter_map(|who| {
            let (low, high) = self.frame_scratch.drawn.bounds(who)?;
            let (px, _) = self.camera.project_to_screen((low + high) * 0.5, size)?;
            Some(px)
        });
        let nearest = places.min_by(|a, b| {
            let off = |p: &GVec2| p.distance(size * 0.5);
            off(a).total_cmp(&off(b))
        })?;
        Some(rect.min + Vec2::new(nearest.x, nearest.y))
    }

    /// The list of what can be found, under the hint at the top left.
    fn draw_find_list(&mut self, ui: &Ui, rect: Rect, mini_rect: Rect) {
        if !self.finder.open {
            return;
        }
        let now = ui.input(|i| i.time);
        let mut finder = std::mem::take(&mut self.finder);
        let look = GVec2::new(self.camera.target.x, self.camera.target.z);
        let here = self.looked_at();
        if let Some(shown) = self.shown() {
            finder.refresh(&shown, look, here, now);
        }
        let from = Pos2::new(rect.left() + 12.0, rect.top() + 40.0);
        let mut picked = None;
        egui::Area::new(Id::unique("find-list"))
            .fixed_pos(from)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                UiFrame::new()
                    .fill(PLATE)
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(find::LIST_W - 16.0);
                        egui::ScrollArea::vertical()
                            .max_height((mini_rect.top() - from.y - 26.0).max(80.0))
                            .show(ui, |ui| picked = find::list(ui, &finder));
                    });
            });
        self.finder = finder;
        if let Some(kind) = picked {
            self.find(kind, now);
        }
    }

    /// People get their own panel and are followed, anything else a small one.
    fn choose(&mut self, found: Option<Found>) {
        if let Some(Found::Person(id)) = found {
            self.set_followed(Some(id));
            self.chosen = None;
        } else {
            self.chosen = found;
        }
    }

    /// Draws the outline of somebody as they are drawn, or a ring round them when they are tiny.
    fn draw_rim(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        who: Found,
        strong: bool,
        colour: Color32,
    ) {
        let size = GVec2::new(rect.width(), rect.height());
        let drawn = &self.frame_scratch.drawn;
        let place = |p: GVec2| rect.min + Vec2::new(p.x, p.y);
        let rim = drawn.rim(who, &self.camera, size);
        let mut around = Rect::NOTHING;
        for p in rim.iter().flatten() {
            around.extend_with(place(*p));
        }
        let width = if strong { 2.2 } else { 1.6 };
        if around.is_positive() && around.height().max(around.width()) >= 14.0 {
            for [a, b] in &rim {
                let line = [place(*a), place(*b)];
                painter.line_segment(
                    line,
                    Stroke::new(width + 2.0, Color32::from_black_alpha(90)),
                );
            }
            for [a, b] in &rim {
                painter.line_segment([place(*a), place(*b)], Stroke::new(width, colour));
            }
        } else if around.is_positive() {
            painter.circle_stroke(around.center(), 10.0, Stroke::new(width, colour));
        }
    }

    /// Outlines the thing under the pointer and the chosen one, and tells what is in them.
    fn draw_found(&self, ui: &Ui, rect: Rect) {
        let Some(scene) = self.scene() else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let size = GVec2::new(rect.width(), rect.height());
        let mut ground = Ground::new(&scene.world.nav.mesh, scene.world.half_cm);
        let now = ui.input(|i| i.time);
        let marked = self.marked.filter(|&(_, until)| now < until);
        let person = marked.map(|(t, _)| t).filter(|&t| Some(t) != self.chosen);
        for (thing, strong) in [(self.chosen, true), (person, true), (self.pointed, false)] {
            let Some(thing) = thing else {
                continue;
            };
            let Some((plot, _)) = scene.outline(thing) else {
                self.draw_rim(&painter, rect, thing, strong, FOUND);
                continue;
            };
            let rim: Option<Vec<Pos2>> = (plot.rounded(0.10).into_iter())
                .map(|p| {
                    let at = Vec3::new(p.x, ground.height(p.x, p.y) + 0.03, p.y);
                    let (px, _) = self.camera.project_to_screen(at, size)?;
                    Some(rect.min + Vec2::new(px.x, px.y))
                })
                .collect();
            if let Some(rim) = rim {
                let width = if strong { 2.5 } else { 1.8 };
                painter.add(egui::Shape::convex_polygon(
                    rim,
                    FOUND.gamma_multiply(0.16),
                    Stroke::new(width, FOUND),
                ));
            }
        }
        if let Some(at) = marked.and_then(|(thing, _)| self.top_of(thing))
            && let Some((px, _)) = self.camera.project_to_screen(at, size)
        {
            // An arrow over it, bobbing to catch the eye.
            let tip = rect.min + Vec2::new(px.x, px.y - 10.0 - 5.0 * (now * 5.0).sin() as f32);
            for (grow, colour) in [(3.0, Color32::from_black_alpha(170)), (0.0, FOUND)] {
                let (wide, high) = (11.0 + grow, 20.0 + grow);
                let points = vec![
                    tip + Vec2::new(0.0, grow * 1.6),
                    tip + Vec2::new(-wide, -high),
                    tip + Vec2::new(wide, -high),
                ];
                painter.add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
            }
        }
        if let Some(facts) = self.pointed.and_then(|t| scene.facts(t))
            && let Some(at) = self.pointer
        {
            let text = format!("{}: {}", facts.title, facts.short);
            let ink = painter.layout_no_wrap(text, FontId::proportional(13.0), INK_MAIN);
            let left = (at.x + 16.0).min(rect.right() - ink.size().x - 16.0);
            let from = Pos2::new(left, at.y + 14.0);
            let back = Rect::from_min_size(from, ink.size()).expand2(Vec2::new(8.0, 5.0));
            painter.rect_filled(back, CornerRadius::same(4), PLATE);
            painter.galley(from, ink, INK_MAIN);
        }
        if let Some(facts) = self.chosen.and_then(|t| scene.facts(t)) {
            let list = if self.finder.open {
                find::LIST_W + 10.0
            } else {
                0.0
            };
            let beside = rect.left() + 12.0 + list;
            egui::Area::new(Id::unique("chosen-thing"))
                .fixed_pos(Pos2::new(beside, rect.top() + 40.0))
                .order(egui::Order::Middle)
                .show(ui.ctx(), |ui| {
                    UiFrame::new()
                        .fill(PLATE)
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&facts.title).strong().color(INK_MAIN));
                            egui::Grid::new("chosen-lines")
                                .num_columns(2)
                                .spacing([14.0, 4.0])
                                .show(ui, |ui| {
                                    for (what, much) in &facts.lines {
                                        ui.label(RichText::new(what).color(INK_MUTED));
                                        ui.label(RichText::new(much).color(INK_MAIN));
                                        ui.end_row();
                                    }
                                });
                        });
                });
        }
    }

    /// The badges of what people have just invented, over their heads.
    fn draw_marks(&mut self, ui: &Ui, rect: Rect) {
        let Some(snap) = &self.snap else {
            return;
        };
        let now = ui.input(|i| i.time);
        // Days skipped in one go bring old news.
        let in_time = SPEED_PRESETS[self.speed_idx].1 * MARK_S;
        let oldest = snap.minute as f64 - in_time.max(MINUTES_PER_DAY as f64);
        self.marks
            .retain(|m| now - m.shown_s < MARK_S && m.minute as f64 >= oldest);
        let painter = ui.painter().with_clip_rect(rect);
        let size = GVec2::new(rect.width(), rect.height());
        for mark in &self.marks {
            let Some(p) = snap.persons.iter().find(|p| p.id == mark.forager_id) else {
                continue;
            };
            let feet = self.frame_scratch.drawn_pos(p.id);
            let feet = feet.unwrap_or(Vec3::from_array(p.world_pos));
            let head = feet + Vec3::Y * (p.height_cm as f32 * 0.01 + 0.1);
            if let Some((px, _)) = self.camera.project_to_screen(head, size) {
                let at = rect.min + Vec2::new(px.x, px.y);
                let near = self.camera.distance < 350.0;
                draw_mark(&painter, at, mark, now - mark.shown_s, near);
            }
        }
    }

    /// What happened lately, over the top right of the valley. Clicking an entry goes there.
    fn draw_feed(&mut self, ui: &mut Ui, rect: Rect) {
        if !self.show_feed {
            return;
        }
        let width = 310.0_f32.min(rect.width() * 0.4);
        let height = (rect.height() * 0.45).min(330.0);
        let mut go_to = None;
        egui::Area::new(Id::unique("event-feed"))
            .fixed_pos(Pos2::new(rect.right() - width - 12.0, rect.top() + 10.0))
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                UiFrame::new()
                    .fill(Color32::from_rgba_unmultiplied(16, 20, 26, 232))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Events").strong().color(INK_MAIN));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| ui.checkbox(&mut self.show_everyday, "Everyday events"),
                            );
                        });
                        let news = self.feed.latest(self.show_everyday);
                        if news.is_empty() {
                            ui.label(RichText::new("Nothing yet.").small().color(INK_MUTED));
                        }
                        egui::ScrollArea::vertical()
                            .max_height(height - 40.0)
                            .min_scrolled_height(height - 40.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let mut season = None;
                                for n in news {
                                    if season != Some(n.season) {
                                        season = Some(n.season);
                                        season_heading(ui, n.season);
                                    }
                                    if feed_row(ui, n).clicked() {
                                        go_to = Some((n.forager_id, n.place()));
                                    }
                                }
                            });
                    });
            });
        if let Some((id, place)) = go_to {
            let person = id.and_then(|id| {
                let snap = self.snap.as_ref()?;
                let p = snap.persons.iter().find(|p| p.id == id)?;
                let drawn = self.frame_scratch.drawn_pos(id);
                Some((id, drawn.unwrap_or(Vec3::from_array(p.world_pos))))
            });
            if let Some((id, _)) = person {
                self.set_followed(Some(id));
            } else if let Some(id) = id {
                // They have died since, or this is the news of it.
                self.set_followed(Some(id));
                self.open_story(Asked::Life(id));
            }
            if let Some(at) = person.map(|(_, at)| at).or(place) {
                self.camera.follow_lock = false;
                self.camera.focus_closeup(at);
            }
        }
    }

    fn draw_new_run_modal(&mut self, ctx: &egui::Context) {
        if !self.show_new_run_modal {
            return;
        }
        let mut open = true;
        egui::Window::new("New Simulation Run")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Grid::new("new-run-grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Seed");
                        ui.add(egui::DragValue::new(&mut self.draft_settings.seed).speed(1));
                        ui.end_row();

                        ui.label("Days / Year");
                        ui.add(egui::Slider::new(
                            &mut self.draft_settings.days_per_year,
                            8..=365,
                        ));
                        ui.end_row();

                        ui.label("World size (km)");
                        ui.add(egui::Slider::new(&mut self.draft_settings.world_km, 1..=10));
                        ui.end_row();

                        ui.label("Founders");
                        ui.add(egui::Slider::new(
                            &mut self.draft_settings.founders,
                            1..=100,
                        ));
                        ui.end_row();

                        ui.label("Scattered starts");
                        ui.checkbox(&mut self.draft_settings.scattered, "");
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.show_new_run_modal = false;
                    }
                    if ui.button(RichText::new("Start Run").strong()).clicked() {
                        let s = self.draft_settings.clamped();
                        self.active_settings = s;
                        self.show_new_run_modal = false;
                        self.sim.send(SimCommand::Start(s));
                    }
                });
            });
        if !open {
            self.show_new_run_modal = false;
        }
    }
}

impl eframe::App for ValleyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        self.last_frame_time = now;
        let inst_fps = 1.0 / dt;
        self.fps_ewma = 0.9 * self.fps_ewma + 0.1 * inst_fps;

        self.drain_sim_messages(&ctx);
        self.handle_screenshot_driver(&ctx);
        self.handle_shortcuts(&ctx, dt);

        let strip_dt = self.strip_tick(&ctx);
        let filming = strip_dt.is_some();
        let dt = strip_dt.unwrap_or(dt);
        // Shown minutes run smoothly between the simulation's whole ones.
        let speed = SPEED_PRESETS[self.speed_idx].1;
        self.tick.dt = 0.0;
        self.tick.pace = (speed / REAL_TIME).min(1e9) as f32;
        if !self.paused || filming {
            self.tick.dt = dt;
            self.scene_s += dt * scene_pace(speed);
        }
        if !self.paused && speed < MINUTES_PER_DAY as f64 && self.snap.is_some() {
            let (on, left) = clock_step(speed * f64::from(dt), self.behind_min, dt);
            self.display_minute += on;
            self.behind_min = left;
        }

        self.draw_top_bar(ui);
        self.draw_groups_panel(ui);
        self.draw_person_panel(ui);
        self.draw_analytics_panel(ui);

        CentralPanel::default()
            .frame(UiFrame::new().fill(PANEL_BG).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                self.draw_viewport(ui);
            });

        self.draw_new_run_modal(&ctx);

        if let (Some(world), Some(snap)) = (&self.world, &self.snap) {
            self.sound.hear(&sound::Scene {
                world,
                snap,
                people: &self.frame_scratch,
                camera: &self.camera,
                minute: self.display_minute,
                pace: self.tick.pace,
                dt,
                paused: self.paused,
            });
        }

        // Keep frame loop silky smooth for animations, lighting flicker, and camera motion.
        ctx.request_repaint();
    }
}

/// Whether the window has room for only one panel beside the valley.
fn narrow(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < groups::BOTH_FROM_W
}

/// The loudspeaker, which mutes, and beside it how loud.
fn draw_volume(ui: &mut Ui, sound: &mut SoundOutput) {
    ui.separator();
    ui.spacing_mut().slider_width = 64.0;
    let slider = egui::Slider::new(&mut sound.volume, 0.0..=1.0).show_value(false);
    if ui.add(slider).on_hover_text("Volume").changed() {
        sound.muted = false;
    }
    let silent = sound.muted || sound.volume <= 0.0;
    let label = if silent { "🔇" } else { "🔊" };
    if ui.button(label).on_hover_text("Sound on or off").clicked() {
        sound.muted = !sound.muted;
    }
}

pub const DEFAULT_PANEL_HEIGHT: f32 = 400.0;

fn analytics_panel(window_h: f32, default_h: f32) -> Panel {
    Panel::bottom("analytics-panel")
        .default_size(default_h)
        .size_range(140.0..=(window_h * 0.85).max(140.0))
        .resizable(true)
}

/// egui remembers a panel at the size its contents took up, so contents even a pixel short of the
/// dragged size shrink the panel again on every frame. Claim all of it first.
fn fill_panel(ui: &mut Ui) {
    ui.set_min_size(ui.available_size());
}

#[allow(clippy::too_many_arguments)]
fn draw_minimap(
    ui: &mut Ui,
    mini_rect: Rect,
    snap: &LiveSnapshot,
    minimap_tex: Option<&TextureHandle>,
    camera: &mut Camera,
    followed_id: Option<usize>,
    display_minute: f64,
    fast_mode: bool,
) {
    let painter = ui.painter();
    painter.rect_filled(
        mini_rect.expand(3.0),
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(16, 20, 26, 232),
    );
    if let Some(tex) = minimap_tex {
        painter.image(
            tex.id(),
            mini_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    for p in &snap.persons {
        let wp = interpolated_person_pos(p, &snap.persons, display_minute, !fast_mode);
        let uv = camera.world_to_uv(wp);
        let pos = Pos2::new(
            mini_rect.left() + uv.x * mini_rect.width(),
            mini_rect.top() + uv.y * mini_rect.height(),
        );
        let [r, g, b] = group_rgb_u8(p.group_id);
        let is_followed = followed_id == Some(p.id);
        painter.circle_filled(
            pos,
            if is_followed { 3.5 } else { 2.0 },
            if is_followed {
                Color32::from_rgb(255, 220, 72)
            } else {
                Color32::from_rgb(r, g, b)
            },
        );
    }
    let cam_uv = camera.world_to_uv(camera.target);
    let cp = Pos2::new(
        mini_rect.left() + cam_uv.x * mini_rect.width(),
        mini_rect.top() + cam_uv.y * mini_rect.height(),
    );
    painter.circle_stroke(cp, 5.5, Stroke::new(1.5, Color32::WHITE));
    painter.rect_stroke(
        mini_rect,
        CornerRadius::same(2),
        Stroke::new(1.0, BORDER_COL),
        StrokeKind::Outside,
    );

    let mini_resp = ui.interact(
        mini_rect,
        Id::unique("minimap-interact"),
        Sense::click_and_drag(),
    );
    if (mini_resp.clicked() || mini_resp.dragged())
        && let Some(pos) = mini_resp.interact_pointer_pos()
    {
        let u = ((pos.x - mini_rect.left()) / mini_rect.width()).clamp(0.0, 1.0);
        let v = ((pos.y - mini_rect.top()) / mini_rect.height()).clamp(0.0, 1.0);
        camera.follow_lock = false;
        camera.target = camera.uv_to_world_xz(u, v);
    }
}

/// How much faster than life water, wind and flames move. They only hint at the speed.
fn scene_pace(minutes_per_sec: f64) -> f32 {
    (minutes_per_sec / REAL_TIME).powf(0.125).clamp(1.0, 2.8) as f32
}

/// Minutes to move the shown clock on by, and how far behind the simulation it then still is. It
/// closes in over about a quarter of a second and never runs backwards, so nobody jumps back.
fn clock_step(on: f64, behind: f64, dt: f32) -> (f64, f64) {
    let make_up = (behind * f64::from(dt * 4.0).min(1.0)).max(-0.8 * on);
    (on + make_up, behind - make_up)
}

/// The middle of each picture, four to a row.
fn contact_sheet(pictures: &[Arc<ColorImage>]) -> ColorImage {
    let [w, h] = pictures[0].resolution();
    let (cw, ch) = (w / 3, h / 2);
    let cols = pictures.len().min(4);
    let rows = pictures.len().div_ceil(cols);
    let mut sheet = ColorImage::filled([cols * cw, rows * ch], Color32::BLACK);
    for (n, pic) in pictures.iter().enumerate() {
        let (left, top) = (n % cols * cw, n / cols * ch);
        for y in 0..ch - 4 {
            for x in 0..cw - 4 {
                sheet[(left + x, top + y)] = pic[(w / 2 - cw / 2 + x, h / 2 - ch / 2 + y)];
            }
        }
    }
    sheet
}

pub fn group_colour(group_id: Option<usize>) -> Color32 {
    let [r, g, b] = group_rgb_u8(group_id);
    Color32::from_rgb(r, g, b)
}

pub fn season_heading(ui: &mut Ui, (year, season): (i64, u8)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
    let text = ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        format!("{}, year {}", season_name(season), year + 1),
        FontId::proportional(11.5),
        INK_MUTED,
    );
    let line = (text.right() + 8.0)..=rect.right();
    ui.painter()
        .hline(line, rect.center().y, Stroke::new(1.0, BORDER_COL));
}

/// One event: a bar in the colours of the groups it happened to, an icon for what it was, the
/// text, and below it the group and the time.
fn feed_row(ui: &mut Ui, news: &News) -> egui::Response {
    const TEXT_LEFT: f32 = 36.0;
    const PAD: f32 = 3.0;
    let (name_col, say_col) = if news.everyday {
        (FEED_SAY, INK_MUTED)
    } else {
        (Color32::WHITE, FEED_SAY)
    };
    let icon_col = match news.icon {
        Icon::Baby if !news.everyday => ACCENT_MOSS,
        Icon::Starved | Icon::Thirst | Icon::StarvedAndThirst | Icon::Ill | Icon::Frozen => {
            ACCENT_RUST
        }
        _ if news.invented.is_some() => GOLD,
        _ => say_col,
    };
    let width = ui.available_width();
    let mut text = LayoutJob::default();
    text.wrap.max_width = width - TEXT_LEFT;
    let font = FontId::proportional(12.5);
    for part in &news.text {
        let (words, colour) = match part {
            Part::Say(words) => (words.clone(), say_col),
            Part::Name(name) => (name.clone(), name_col),
            Part::Camp(id) => (camp_name(Some(*id)), group_colour(Some(*id))),
        };
        text.append(&words, 0.0, TextFormat::simple(font.clone(), colour));
    }
    let mut below = LayoutJob::default();
    for (i, &camp) in news.camps_untold().iter().enumerate() {
        let mut add = |words: &str, colour| {
            below.append(
                words,
                0.0,
                TextFormat::simple(FontId::proportional(11.0), colour),
            );
        };
        if i > 0 {
            add(" and ", INK_MUTED);
        }
        add(
            &camp_name(camp),
            camp.map_or(INK_MUTED, |id| group_colour(Some(id))),
        );
    }
    let painter = ui.painter().clone();
    let text = painter.layout_job(text);
    let below = painter.layout_job(below);
    let time = painter.layout_no_wrap(news.time_label(), FontId::proportional(11.0), INK_MUTED);
    let height = text.size().y + time.size().y + 2.0 * PAD;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(3), CARD_INNER);
    }
    let part_h = (height - 2.0 * PAD) / news.camps.len().max(1) as f32;
    for (i, &camp) in news.camps.iter().enumerate() {
        let top = rect.top() + PAD + part_h * i as f32;
        let part = Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(4.0, part_h));
        painter.rect_filled(part, CornerRadius::ZERO, group_colour(camp));
    }
    let icon_at = Pos2::new(rect.left() + 12.0, rect.top() + PAD);
    let icon_rect = Rect::from_min_size(icon_at, Vec2::splat(ICON_SIZE));
    draw_icon(&painter, icon_rect, news.icon, icon_col);
    let text_at = Pos2::new(rect.left() + TEXT_LEFT, rect.top() + PAD);
    let below_y = text_at.y + text.size().y;
    let time_x = rect.right() - time.size().x - 8.0;
    painter.galley(text_at, text, say_col);
    painter.galley(Pos2::new(text_at.x, below_y), below, INK_MUTED);
    painter.galley(Pos2::new(time_x, below_y), time, INK_MUTED);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A sentence with its names in ink and its camps in their colours.
fn sentence(words: &[Part], size: f32) -> LayoutJob {
    let mut text = LayoutJob::default();
    for part in words {
        let (words, colour) = match part {
            Part::Say(words) => (words.clone(), INK_MUTED),
            Part::Name(name) => (name.clone(), INK_MAIN),
            Part::Camp(id) => (camp_name(Some(*id)), group_colour(Some(*id))),
        };
        let format = TextFormat::simple(FontId::proportional(size), colour);
        text.append(&words, 0.0, format);
    }
    text
}

pub fn camp_name(group_id: Option<usize>) -> String {
    group_id.map_or("No group".to_string(), |id| format!("Group {}", id + 1))
}

pub fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    UiFrame::new()
        .fill(CARD_INNER)
        .corner_radius(CornerRadius::same(4))
        .stroke(Stroke::new(1.0, BORDER_COL))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn kv_row(ui: &mut Ui, key: &str, val: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).color(INK_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(val).strong().color(INK_MAIN));
        });
    });
}

fn bar_row(ui: &mut Ui, label: &str, frac: f32, text: String, fill: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(INK_MUTED).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(text).color(INK_MAIN).small());
        });
    });
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(3), CARD_BG);
    let fill_w = r.width() * frac.clamp(0.0, 1.0);
    let fr = Rect::from_min_size(r.min, Vec2::new(fill_w, r.height()));
    ui.painter().rect_filled(fr, CornerRadius::same(3), fill);
    ui.add_space(3.0);
}

fn signed_bar_row(ui: &mut Ui, label: &str, val: f32) {
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(82.0, 12.0), |ui| {
            ui.label(RichText::new(label).color(INK_MUTED).small());
        });
        let (r, _) = ui.allocate_exact_size(
            Vec2::new((ui.available_width() - 36.0).max(40.0), 6.0),
            Sense::hover(),
        );
        ui.painter().rect_filled(r, CornerRadius::same(3), CARD_BG);
        let mid = r.center().x;
        let span = r.width() * 0.5 * val.clamp(-1.0, 1.0);
        let fr = if span >= 0.0 {
            Rect::from_min_max(Pos2::new(mid, r.top()), Pos2::new(mid + span, r.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(mid + span, r.top()), Pos2::new(mid, r.bottom()))
        };
        ui.painter().rect_filled(
            fr,
            CornerRadius::same(2),
            if val >= 0.0 {
                ACCENT_TEAL
            } else {
                ACCENT_TERRA
            },
        );
        ui.painter().line_segment(
            [
                Pos2::new(mid, r.top() - 1.0),
                Pos2::new(mid, r.bottom() + 1.0),
            ],
            Stroke::new(1.0, BORDER_COL),
        );
        ui.label(
            RichText::new(format!("{:+.1}", val * 3.0))
                .small()
                .color(INK_MUTED),
        );
    });
}

fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = PANEL_BG;
    style.visuals.window_fill = CARD_BG;
    style.visuals.window_stroke = Stroke::new(1.0, BORDER_COL);
    style.visuals.extreme_bg_color = Color32::from_rgb(16, 20, 26);
    style.visuals.faint_bg_color = Color32::from_rgb(38, 45, 56);
    style.visuals.widgets.noninteractive.bg_fill = CARD_BG;
    style.visuals.widgets.noninteractive.weak_bg_fill = CARD_BG;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_COL);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK_MAIN);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(40, 48, 60);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 48, 60);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_COL);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK_MAIN);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(56, 68, 84);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 68, 84);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.widgets.active.bg_fill = ACCENT_TEAL;
    style.visuals.widgets.active.weak_bg_fill = ACCENT_TEAL;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::from_rgb(12, 16, 20));
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(66, 188, 200, 96);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT_TEAL);
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Dark);
}

/// A hand moves the mouse a little while it clicks, and egui would take that for a drag.
fn forgive_clicks(ctx: &egui::Context) {
    ctx.options_mut(|o| {
        o.input_options.max_click_dist = 12.0;
        o.input_options.max_click_duration = 1.5;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_with_a_slightly_moving_hand_is_a_click_and_not_a_drag() {
        let click = |ctx: &egui::Context, moved: f32| {
            let at = Pos2::new(200.0, 200.0);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let to = at + Vec2::new(moved, 0.0);
            let mut told = (false, false);
            for events in [
                vec![],
                vec![egui::Event::PointerMoved(at)],
                vec![button(at, true)],
                vec![egui::Event::PointerMoved(to)],
                vec![button(to, false)],
            ] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
                    events,
                    ..Default::default()
                };
                let mut drawn = ctx.run_ui(input, |ui| {
                    let rect = ui.available_rect_before_wrap();
                    let view = ui.allocate_rect(rect, Sense::click_and_drag());
                    told = (told.0 || view.clicked(), told.1 || view.dragged());
                });
                drawn.textures_delta.clear();
            }
            told
        };
        // As egui comes, the click is lost.
        assert_eq!(click(&egui::Context::default(), 9.0), (false, true));
        let ctx = egui::Context::default();
        forgive_clicks(&ctx);
        assert_eq!(click(&ctx, 9.0), (true, false));
        assert_eq!(click(&ctx, 40.0), (false, true));
    }

    /// Runs one headless frame and returns the analytics panel's height.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> f32 {
        let mut height = 0.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut drawn = ctx.run_ui(input, |ui| {
            let shown =
                analytics_panel(ui.available_height(), DEFAULT_PANEL_HEIGHT).show(ui, |ui| {
                    fill_panel(ui);
                    // Contents that stop short of the bottom, as the charts did.
                    ui.allocate_space(ui.available_size() - Vec2::new(0.0, 6.0));
                });
            height = shown.response.rect.height();
        });
        // Nothing is painted here, and egui objects to textures nobody took.
        drawn.textures_delta.clear();
        height
    }

    #[test]
    fn the_shown_clock_catches_up_smoothly_and_never_runs_backwards() {
        let dt = 1.0 / 60.0;
        for speed in [REAL_TIME, 1.0, 10.0, 60.0] {
            for start in [-1.5, 1.5] {
                let mut behind = start;
                for _ in 0..600 {
                    let (on, left) = clock_step(speed * f64::from(dt), behind, dt);
                    assert!(on > 0.0 && left.abs() <= behind.abs());
                    behind = left;
                }
                // At real time a clock ahead can only wait for the simulation.
                assert!(behind.abs() < 0.01 || (speed == REAL_TIME && start < 0.0));
            }
        }
    }

    #[test]
    fn clicking_an_event_registers() {
        let ctx = egui::Context::default();
        let news = News {
            minute: 0,
            season: (0, 0),
            icon: Icon::Baby,
            everyday: false,
            text: vec![Part::Say("A girl was born".into())],
            camps: vec![Some(0)],
            forager_id: Some(1),
            invented: None,
            pos: None,
        };
        let run = |events| {
            let mut out = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
                events,
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| out = Some(feed_row(ui, &news)));
            });
            drawn.textures_delta.clear();
            out.unwrap()
        };
        let pos = run(vec![]).rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![egui::Event::PointerMoved(pos)]);
        run(vec![button(true)]);
        assert!(run(vec![button(false)]).clicked());
    }

    #[test]
    fn analytics_panel_keeps_the_height_it_was_dragged_to() {
        let ctx = egui::Context::default();
        let start = frame(&ctx, vec![]);
        frame(&ctx, vec![]);
        let edge = Pos2::new(700.0, 900.0 - start);
        let target = Pos2::new(700.0, 900.0 - 520.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(edge)]);
        frame(&ctx, vec![button(edge, true)]);
        frame(&ctx, vec![egui::Event::PointerMoved(target)]);
        frame(&ctx, vec![button(target, false)]);
        let dragged = frame(&ctx, vec![]);
        assert!((dragged - 520.0).abs() < 8.0, "dragged to {dragged}");
        for _ in 0..200 {
            frame(&ctx, vec![]);
        }
        assert_eq!(frame(&ctx, vec![]), dragged);
    }
}
