//! Native Windows 3D desktop viewer for Life-Engine (Life 19).
#![forbid(unsafe_code)]
// No console window beside the valley when it is opened from the desktop.
#![cfg_attr(feature = "desktop", windows_subsystem = "windows")]

mod badges;
mod bucket;
mod camera;
mod camp;
mod camp_care;
mod cape;
mod charts;
mod deer;
mod ducks;
mod evening;
mod feed;
mod fibre;
mod find;
mod flora;
mod following;
mod geometry;
mod goods;
mod graves;
mod grip;
mod ground;
mod groups;
mod hares;
mod hunt;
mod icons;
mod indoors;
mod inspect;
mod landscape;
mod living;
mod metrics;
mod people;
mod pick;
mod plants;
mod renderer;
mod roles;
mod ruin;
mod season;
mod sets;
mod settings;
mod shelter;
mod sim_thread;
mod sky_look;
mod snapshot;
mod snow;
mod sound;
mod story;
mod story_ui;
mod swimming;
mod traps;
mod tree;
mod ui;
mod wild;
mod work;
mod wound;

use std::path::PathBuf;

use clap::Parser;
use eframe::egui;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::PowerPreference;

use crate::settings::RunSettings;
use crate::ui::{AnalyticsTab, DEFAULT_PANEL_HEIGHT, InitialPanel, ScreenshotConfig, ValleyApp};

#[derive(Debug, Parser)]
#[command(
    name = "valley-app",
    about = "Life-Engine (Life 19) native 3D desktop viewer"
)]
struct Cli {
    #[arg(long)]
    seed: Option<u32>,
    #[arg(long)]
    days_per_year: Option<i32>,
    #[arg(long)]
    world_km: Option<u32>,
    #[arg(long)]
    founders: Option<i32>,
    #[arg(long)]
    scattered: Option<bool>,
    #[arg(long, default_value_t = 1440.0)]
    width: f32,
    #[arg(long, default_value_t = 900.0)]
    height: f32,
    /// Render N simulated days, save a PNG screenshot of the real native window/wgpu frame, and exit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Number of days to advance before taking `--screenshot`.
    #[arg(long, default_value_t = 0)]
    sim_days: u32,
    /// Optional hour of day (0..=23) to advance to for `--screenshot` (defaults to 12:00 daylight when omitted).
    #[arg(long)]
    hour: Option<u32>,
    /// Optional panel to open at startup (`macro`, `food`, `people`, `work`, `skills`, `inventions`,
    /// `person`, `story`, `dead` or `groups`).
    #[arg(long)]
    open_panel: Option<String>,
    /// Analytics pane height for `--screenshot`.
    #[arg(long, default_value_t = DEFAULT_PANEL_HEIGHT)]
    panel_height: f32,
    /// Optional playback speed preset index (0..=8, e.g. 0 = real time, 5 = `1 day/s`) for `--screenshot`.
    #[arg(long)]
    speed_idx: Option<usize>,
    /// Frame the active camp close-up when capturing `--screenshot`.
    #[arg(long, default_value_t = false)]
    camp_closeup: bool,
    /// Follow someone doing this task in `--screenshot` (e.g. `walking`, `berries`, `sleep`), waiting
    /// up to a day for it.
    #[arg(long)]
    watch: Option<String>,
    /// Whose story to open with `--open-panel story`, by the number they are shown with.
    #[arg(long, default_value_t = 1)]
    person: usize,
    /// The group to choose with `--open-panel groups`, by the number it is shown with, or 0 for
    /// those who live in none.
    #[arg(long)]
    group: Option<usize>,
    /// Camera distance in metres for `--screenshot`.
    #[arg(long)]
    distance: Option<f32>,
    /// Camera pitch in radians for `--screenshot`.
    #[arg(long)]
    pitch: Option<f32>,
    /// Let the run play for this many frames before taking `--screenshot`.
    #[arg(long, default_value_t = 0)]
    play_frames: u32,
    /// Take this many pictures of one run and save the middles of them as one sheet.
    #[arg(long, default_value_t = 1)]
    frames: u32,
    /// Seconds of watching between the pictures of a sheet.
    #[arg(long, default_value_t = 0.25)]
    frame_step: f32,
    /// Show everyday events in the events list too.
    #[arg(long, default_value_t = false)]
    everyday: bool,
    /// Go to the nearest of a kind of the find list in `--screenshot`, such as `hare`, `red deer` or
    /// `shelter`, or with `hare:3` to the third.
    #[arg(long)]
    find: Option<String>,
    /// Open the find list in `--screenshot`.
    #[arg(long, default_value_t = false)]
    find_open: bool,
    /// Put the pointer on what was found, or on the person nearest to the middle of the view.
    #[arg(long, default_value_t = false)]
    point: bool,
}

fn main() -> eframe::Result<()> {
    let cli = Cli::parse();
    let mut settings = RunSettings::default();
    if let Some(seed) = cli.seed {
        settings.seed = seed;
    }
    if let Some(dpy) = cli.days_per_year {
        settings.days_per_year = dpy;
    }
    if let Some(km) = cli.world_km {
        settings.world_km = km;
    }
    if let Some(f) = cli.founders {
        settings.founders = f;
    }
    if let Some(sc) = cli.scattered {
        settings.scattered = sc;
    }
    settings = settings.clamped();

    let open_panel = match cli.open_panel.as_deref() {
        Some("macro") => InitialPanel::Analytics(AnalyticsTab::Macroeconomy),
        Some("food") => InitialPanel::Analytics(AnalyticsTab::FoodSurvival),
        Some("people") => InitialPanel::Analytics(AnalyticsTab::Demographics),
        Some("work") => InitialPanel::Analytics(AnalyticsTab::WorkTime),
        Some("skills") => InitialPanel::Analytics(AnalyticsTab::SkillsRelations),
        Some("inventions") => InitialPanel::Analytics(AnalyticsTab::Inventions),
        Some("person") => InitialPanel::Person,
        Some("story") => InitialPanel::Story,
        Some("dead") => InitialPanel::Dead,
        Some("groups") => InitialPanel::Groups,
        _ => InitialPanel::None,
    };

    let find = cli.find.as_deref().and_then(|find| {
        let (name, times) = find.split_once(':').unwrap_or((find, "1"));
        let kind = find::Kind::named(name);
        if kind.is_none() {
            eprintln!("There is no '{name}' in the find list");
        }
        Some((kind?, times.parse().unwrap_or(1)))
    });
    let screenshot = cli.screenshot.map(|path| ScreenshotConfig {
        path,
        sim_days: cli.sim_days,
        hour: cli.hour,
        open_panel,
        panel_height: cli.panel_height,
        speed_idx: cli.speed_idx,
        camp_closeup: cli.camp_closeup,
        watch: cli.watch,
        person: cli.person.saturating_sub(1),
        group: cli.group.map(|n| n.checked_sub(1)),
        distance: cli.distance,
        pitch: cli.pitch,
        play_frames: cli.play_frames,
        frames: cli.frames,
        frame_step: cli.frame_step,
        everyday: cli.everyday,
        find,
        find_open: cli.find_open,
        point: cli.point,
    });

    let mut wgpu_cfg = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(ref mut create_new) = wgpu_cfg.wgpu_setup {
        create_new.power_preference = PowerPreference::HighPerformance;
    } else {
        let mut create_new = WgpuSetupCreateNew::without_display_handle();
        create_new.power_preference = PowerPreference::HighPerformance;
        wgpu_cfg.wgpu_setup = WgpuSetup::CreateNew(create_new);
    }

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is a valid picture");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([cli.width.max(640.0), cli.height.max(480.0)])
            .with_min_inner_size([800.0, 560.0])
            .with_active(screenshot.is_none())
            .with_icon(icon)
            .with_title("Life Engine"),
        wgpu_options: wgpu_cfg,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Life Engine",
        options,
        Box::new(move |cc| Ok(Box::new(ValleyApp::new(cc, settings, screenshot)))),
    )
}
