// Prevent console window in addition to Slint window in Windows release builds when, e.g., starting the app via file manager. Ignored on other platforms.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ModelRc, VecModel};
use std::cell::RefCell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

type MonitorHandle = winit::monitor::MonitorHandle;

#[derive(Clone, Debug, PartialEq)]
struct ScoreboardConfig {
    max_points: i32,
    ippon_points: i32,
    waza_ari_points: i32,
    yuko_points: i32,
    osaekomi_limit_sec: i32,
    match_time_min: f32,
    tournament: String,
}

#[derive(Clone, Debug, PartialEq)]
struct ScoreboardPreset {
    name: String,
    config: ScoreboardConfig,
}

impl Default for ScoreboardConfig {
    fn default() -> Self {
        Self {
            max_points: 10,
            ippon_points: 3,
            waza_ari_points: 2,
            yuko_points: 1,
            osaekomi_limit_sec: 20,
            match_time_min: 2.0,
            tournament: String::new(),
        }
    }
}

impl ScoreboardConfig {
    fn from_ui(ui: &JudoScoreboard) -> Self {
        Self {
            max_points: ui.get_max_points(),
            ippon_points: ui.get_ippon_points(),
            waza_ari_points: ui.get_waza_ari_points(),
            yuko_points: ui.get_yuko_points(),
            osaekomi_limit_sec: ui.get_osaekomi_limit_sec(),
            match_time_min: ui.get_match_time_min(),
            tournament: ui.get_tournament().to_string(),
        }
    }

    fn apply_to_ui(&self, ui: &JudoScoreboard) {
        ui.set_max_points(self.max_points);
        ui.set_ippon_points(self.ippon_points);
        ui.set_waza_ari_points(self.waza_ari_points);
        ui.set_yuko_points(self.yuko_points);
        ui.set_osaekomi_limit_sec(self.osaekomi_limit_sec);
        ui.set_match_time_min(self.match_time_min);
        ui.set_tournament(self.tournament.clone().into());
        ui.set_max_points_input(self.max_points.to_string().into());
        ui.set_ippon_points_input(self.ippon_points.to_string().into());
        ui.set_waza_ari_points_input(self.waza_ari_points.to_string().into());
        ui.set_yuko_points_input(self.yuko_points.to_string().into());
        ui.set_osaekomi_limit_sec_input(self.osaekomi_limit_sec.to_string().into());
        ui.set_match_time_min_input(self.match_time_min.to_string().into());
    }

    fn parse(contents: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for (line_number, line) in contents.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("Invalid config entry on line {}", line_number + 1))?;
            let key = key.trim();
            let value = value.trim();
            let parse_error = || format!("Invalid value for '{key}' on line {}", line_number + 1);
            match key {
                "max_points" => config.max_points = value.parse().map_err(|_| parse_error())?,
                "ippon_points" => config.ippon_points = value.parse().map_err(|_| parse_error())?,
                "waza_ari_points" => {
                    config.waza_ari_points = value.parse().map_err(|_| parse_error())?
                }
                "yuko_points" => config.yuko_points = value.parse().map_err(|_| parse_error())?,
                "osaekomi_limit_sec" => {
                    config.osaekomi_limit_sec = value.parse().map_err(|_| parse_error())?
                }
                "match_time_min" => {
                    config.match_time_min = value.parse().map_err(|_| parse_error())?
                }
                "tournament_hex" => {
                    config.tournament = decode_text(value).map_err(|_| parse_error())?
                }
                _ => {}
            }
        }
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.max_points < 0
            || self.ippon_points < 0
            || self.waza_ari_points < 0
            || self.yuko_points < 0
            || self.osaekomi_limit_sec < 0
            || !self.match_time_min.is_finite()
            || self.match_time_min < 0.0
        {
            return Err("Konfigurationswerte dürfen nicht negativ sein.".into());
        }
        Ok(())
    }

    fn serialize(&self) -> String {
        format!(
            "max_points={}\nippon_points={}\nwaza_ari_points={}\nyuko_points={}\nosaekomi_limit_sec={}\nmatch_time_min={}\ntournament_hex={}\n",
            self.max_points,
            self.ippon_points,
            self.waza_ari_points,
            self.yuko_points,
            self.osaekomi_limit_sec,
            self.match_time_min,
            encode_text(&self.tournament)
        )
    }
}

fn validate_preset_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Bitte einen Namen für das Preset eingeben.".into());
    }
    if name.chars().count() > 64 {
        return Err("Presetnamen dürfen höchstens 64 Zeichen lang sein.".into());
    }
    if name.chars().any(char::is_control) {
        return Err("Der Presetname enthält ungültige Steuerzeichen.".into());
    }
    Ok(())
}

fn encode_text(text: &str) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(text.len() * 2);
    for byte in text.as_bytes() {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn decode_text(encoded: &str) -> Result<String, String> {
    fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    let bytes = encoded.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err("Ungültige Hex-Kodierung.".into());
    }
    let mut decoded = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = digit(pair[0]).ok_or_else(|| "Ungültige Hex-Kodierung.".to_owned())?;
        let low = digit(pair[1]).ok_or_else(|| "Ungültige Hex-Kodierung.".to_owned())?;
        decoded.push((high << 4) | low);
    }
    String::from_utf8(decoded).map_err(|_| "Ungültige Hex-Kodierung.".to_owned())
}

fn validate_presets(presets: &[ScoreboardPreset]) -> Result<(), String> {
    for (index, preset) in presets.iter().enumerate() {
        validate_preset_name(&preset.name)?;
        preset.config.validate()?;
        let normalized_name = preset.name.to_lowercase();
        if presets[..index]
            .iter()
            .any(|existing| existing.name.to_lowercase() == normalized_name)
        {
            return Err(format!(
                "Das Preset '{}' ist mehrfach vorhanden.",
                preset.name
            ));
        }
    }
    Ok(())
}

fn parse_presets(contents: &str) -> Result<Vec<ScoreboardPreset>, String> {
    let mut presets = Vec::new();
    for (line_number, line) in contents.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<_> = line.split('|').collect();
        if fields.len() != 7 && fields.len() != 8 {
            return Err(format!(
                "Ungültiger Preseteintrag in Zeile {}.",
                line_number + 1
            ));
        }
        let parse_integer = |field: &str, name: &str| {
            field
                .parse::<i32>()
                .map_err(|_| format!("Ungültiger Wert für {name} in Zeile {}.", line_number + 1))
        };
        let config = ScoreboardConfig {
            max_points: parse_integer(fields[1], "max_points")?,
            ippon_points: parse_integer(fields[2], "ippon_points")?,
            waza_ari_points: parse_integer(fields[3], "waza_ari_points")?,
            yuko_points: parse_integer(fields[4], "yuko_points")?,
            osaekomi_limit_sec: parse_integer(fields[5], "osaekomi_limit_sec")?,
            match_time_min: fields[6]
                .parse()
                .map_err(|_| format!("Ungültige Kampfzeit in Zeile {}.", line_number + 1))?,
            tournament: if fields.len() == 8 {
                decode_text(fields[7]).map_err(|error| {
                    format!("Ungültiges Turnier in Zeile {}: {error}", line_number + 1)
                })?
            } else {
                String::new()
            },
        };
        config.validate()?;
        presets.push(ScoreboardPreset {
            name: decode_text(fields[0])?,
            config,
        });
    }
    validate_presets(&presets)?;
    Ok(presets)
}

fn serialize_presets(presets: &[ScoreboardPreset]) -> String {
    presets
        .iter()
        .map(|preset| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}",
                encode_text(&preset.name),
                preset.config.max_points,
                preset.config.ippon_points,
                preset.config.waza_ari_points,
                preset.config.yuko_points,
                preset.config.osaekomi_limit_sec,
                preset.config.match_time_min,
                encode_text(&preset.config.tournament)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn config_file_path() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let config_root = env::var_os("APPDATA").map(PathBuf::from).ok_or_else(|| {
        "Der Windows-Ordner für Benutzereinstellungen ist nicht verfügbar.".to_owned()
    })?;

    #[cfg(target_os = "macos")]
    let config_root = env::var_os("HOME")
        .map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
        })
        .ok_or_else(|| "Der Benutzerordner ist nicht verfügbar.".to_owned())?;

    #[cfg(all(unix, not(target_os = "macos")))]
    let config_root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "Der Benutzerordner für Einstellungen ist nicht verfügbar.".to_owned())?;

    #[cfg(not(any(windows, unix)))]
    let config_root = env::current_exe()
        .map_err(|error| format!("Anwendungspfad kann nicht ermittelt werden: {error}"))?
        .parent()
        .ok_or_else(|| "Anwendungsordner kann nicht ermittelt werden.".to_owned())?
        .to_path_buf();

    Ok(config_root.join("Judo-Scoreboard").join("settings.cfg"))
}

fn presets_file_path() -> Result<PathBuf, String> {
    let mut path = config_file_path()?;
    path.set_file_name("presets.cfg");
    Ok(path)
}

fn load_config() -> Result<ScoreboardConfig, String> {
    load_config_at(&config_file_path()?)
}

fn load_config_at(path: &Path) -> Result<ScoreboardConfig, String> {
    match fs::read_to_string(path) {
        Ok(contents) => ScoreboardConfig::parse(&contents)
            .map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(ScoreboardConfig::default())
        }
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn save_config(config: &ScoreboardConfig) -> Result<(), String> {
    save_config_at(&config_file_path()?, config)
}

fn save_config_at(path: &Path, config: &ScoreboardConfig) -> Result<(), String> {
    config.validate()?;
    let parent = path
        .parent()
        .ok_or_else(|| "Der Konfigurationsordner kann nicht ermittelt werden.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Konfigurationsordner {}: {error}", parent.display()))?;
    fs::write(&path, config.serialize())
        .map_err(|error| format!("Konfigurationsdatei {}: {error}", path.display()))
}

fn load_presets() -> Result<Vec<ScoreboardPreset>, String> {
    load_presets_at(&presets_file_path()?)
}

fn load_presets_at(path: &Path) -> Result<Vec<ScoreboardPreset>, String> {
    match fs::read_to_string(path) {
        Ok(contents) => {
            parse_presets(&contents).map_err(|error| format!("{}: {error}", path.display()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn save_presets(presets: &[ScoreboardPreset]) -> Result<(), String> {
    save_presets_at(&presets_file_path()?, presets)
}

fn save_presets_at(path: &Path, presets: &[ScoreboardPreset]) -> Result<(), String> {
    validate_presets(presets)?;
    let parent = path
        .parent()
        .ok_or_else(|| "Der Presetordner kann nicht ermittelt werden.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Presetordner {}: {error}", parent.display()))?;
    fs::write(path, serialize_presets(presets))
        .map_err(|error| format!("Presetdatei {}: {error}", path.display()))
}

fn delete_preset(
    index: usize,
    presets: &[ScoreboardPreset],
) -> Result<Vec<ScoreboardPreset>, String> {
    delete_preset_at(&presets_file_path()?, index, presets)
}

fn delete_preset_at(
    path: &Path,
    index: usize,
    presets: &[ScoreboardPreset],
) -> Result<Vec<ScoreboardPreset>, String> {
    if index >= presets.len() {
        return Err("Das ausgewählte Preset ist nicht verfügbar.".into());
    }
    let mut updated_presets = presets.to_vec();
    updated_presets.remove(index);
    save_presets_at(path, &updated_presets)?;
    Ok(updated_presets)
}

fn update_preset_names(ui: &JudoScoreboard, presets: &[ScoreboardPreset]) {
    let names = presets
        .iter()
        .map(|preset| preset.name.clone().into())
        .collect::<Vec<slint::SharedString>>();
    ui.set_preset_names(ModelRc::new(VecModel::from(names)));
}

fn match_duration_from_minutes(minutes: f32) -> Duration {
    Duration::from_secs((minutes.max(0.0) * 60.0).round() as u64)
}

struct MatchTimers {
    last_update: Instant,
    match_remaining: Duration,
    match_running: bool,
    white_osaekomi_elapsed: Duration,
    white_osaekomi_running: bool,
    blue_osaekomi_elapsed: Duration,
    blue_osaekomi_running: bool,
}

impl MatchTimers {
    fn new(match_time_min: f32) -> Self {
        Self {
            last_update: Instant::now(),
            match_remaining: match_duration_from_minutes(match_time_min),
            match_running: false,
            white_osaekomi_elapsed: Duration::ZERO,
            white_osaekomi_running: false,
            blue_osaekomi_elapsed: Duration::ZERO,
            blue_osaekomi_running: false,
        }
    }

    fn pause_osaekomi(&mut self) {
        self.white_osaekomi_running = false;
        self.blue_osaekomi_running = false;
    }

    fn reset_osaekomi(&mut self) {
        self.white_osaekomi_elapsed = Duration::ZERO;
        self.white_osaekomi_running = false;
        self.blue_osaekomi_elapsed = Duration::ZERO;
        self.blue_osaekomi_running = false;
    }

    fn advance(&mut self, now: Instant, osaekomi_limit: Duration) {
        let elapsed = now.duration_since(self.last_update);
        self.last_update = now;
        let mut osaekomi_elapsed = elapsed;

        let match_expired = if self.match_running {
            let remaining_before_update = self.match_remaining;
            self.match_remaining = self.match_remaining.saturating_sub(elapsed);
            if self.match_remaining.is_zero() {
                self.match_running = false;
                osaekomi_elapsed = elapsed.min(remaining_before_update);
                true
            } else {
                false
            }
        } else {
            false
        };

        advance_osaekomi(
            &mut self.white_osaekomi_elapsed,
            &mut self.white_osaekomi_running,
            osaekomi_elapsed,
            osaekomi_limit,
        );
        advance_osaekomi(
            &mut self.blue_osaekomi_elapsed,
            &mut self.blue_osaekomi_running,
            osaekomi_elapsed,
            osaekomi_limit,
        );

        if match_expired {
            self.pause_osaekomi();
        }
    }
}

fn advance_osaekomi(elapsed: &mut Duration, running: &mut bool, delta: Duration, limit: Duration) {
    if *running {
        *elapsed = elapsed.saturating_add(delta).min(limit);
        if *elapsed >= limit {
            *running = false;
        }
    }
}

fn format_countdown(remaining: Duration) -> String {
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn update_ui(ui: &JudoScoreboard, timers: &MatchTimers) {
    ui.set_countdown_text(format_countdown(timers.match_remaining).into());
    ui.set_match_timer_running(timers.match_running);
    ui.set_match_timer_reset_enabled(
        timers.match_running
            || timers.match_remaining != match_duration_from_minutes(ui.get_match_time_min()),
    );
    ui.set_osaekomi_white(timers.white_osaekomi_elapsed.as_secs() as i32);
    ui.set_osaekomi_white_running(timers.white_osaekomi_running);
    ui.set_osaekomi_blue(timers.blue_osaekomi_elapsed.as_secs() as i32);
    ui.set_osaekomi_blue_running(timers.blue_osaekomi_running);
}

fn match_result_reached(
    max_points: i32,
    points_white: i32,
    points_blue: i32,
    osaekomi_limit_sec: i32,
    osaekomi_white: Duration,
    osaekomi_blue: Duration,
    shido_white: i32,
    shido_blue: i32,
) -> bool {
    (max_points > 0 && (points_white >= max_points || points_blue >= max_points))
        || (osaekomi_limit_sec > 0
            && (osaekomi_white >= Duration::from_secs(osaekomi_limit_sec as u64)
                || osaekomi_blue >= Duration::from_secs(osaekomi_limit_sec as u64)))
        || shido_white >= 3
        || shido_blue >= 3
}

fn refresh_ui(ui: &JudoScoreboard, timers: &mut MatchTimers) {
    let result_reached = match_result_reached(
        ui.get_max_points(),
        ui.get_points_white(),
        ui.get_points_blue(),
        ui.get_osaekomi_limit_sec(),
        timers.white_osaekomi_elapsed,
        timers.blue_osaekomi_elapsed,
        ui.get_shido_white(),
        ui.get_shido_blue(),
    );
    if result_reached {
        timers.match_running = false;
        timers.pause_osaekomi();
    }
    ui.set_match_result_reached(result_reached);
    update_ui(ui, timers);
}

fn start_match_timer_if_needed(timers: &mut MatchTimers, result_reached: bool) {
    if !result_reached && !timers.match_remaining.is_zero() {
        timers.match_running = true;
    }
}

fn update_spectator_ui(ui: &JudoScoreboard, spectator: &SpectatorWindow) {
    spectator.set_tournament(ui.get_tournament());
    spectator.set_weight_class(ui.get_weight_class());
    spectator.set_countdown_text(ui.get_countdown_text());

    spectator.set_name_white(ui.get_name_white());
    spectator.set_points_white(ui.get_points_white());
    spectator.set_ippon_white(ui.get_ippon_white());
    spectator.set_waza_ari_white(ui.get_waza_ari_white());
    spectator.set_yuko_white(ui.get_yuko_white());
    spectator.set_osaekomi_white(ui.get_osaekomi_white());
    spectator.set_shido_white(ui.get_shido_white());

    spectator.set_name_blue(ui.get_name_blue());
    spectator.set_points_blue(ui.get_points_blue());
    spectator.set_ippon_blue(ui.get_ippon_blue());
    spectator.set_waza_ari_blue(ui.get_waza_ari_blue());
    spectator.set_yuko_blue(ui.get_yuko_blue());
    spectator.set_osaekomi_blue(ui.get_osaekomi_blue());
    spectator.set_shido_blue(ui.get_shido_blue());
}

fn move_spectator_to_monitor(
    spectator: &SpectatorWindow,
    monitors: &[MonitorHandle],
    monitor_index: i32,
) {
    let Ok(index) = usize::try_from(monitor_index) else {
        eprintln!("Invalid spectator monitor index: {monitor_index}");
        return;
    };
    let Some(monitor) = monitors.get(index).cloned() else {
        eprintln!("Spectator monitor index {monitor_index} is unavailable");
        return;
    };
    let moved = spectator.window().with_winit_window(|window| {
        window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(Some(monitor))));
    });
    if moved.is_none() {
        eprintln!("Could not access the spectator window to select its monitor");
    }
}

fn next_monitor_index(current_index: usize, monitor_count: usize) -> usize {
    if monitor_count == 0 {
        return 0;
    }
    (current_index + 1) % monitor_count
}

fn spectator_monitor_index(
    control_index: Option<usize>,
    previous_index: Option<usize>,
    monitor_count: usize,
) -> usize {
    let default_index = next_monitor_index(control_index.unwrap_or(0), monitor_count);
    previous_index
        .filter(|&index| index < monitor_count && Some(index) != control_index)
        .unwrap_or(default_index)
}

fn monitor_names(
    monitors: &[MonitorHandle],
    control_index: Option<usize>,
) -> Vec<slint::SharedString> {
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let size = monitor.size();
            let screen_number = index + 1;
            if control_index == Some(index) {
                format!(
                    "Bildschirm {screen_number} - Steuerung ({} x {})",
                    size.width, size.height
                )
            } else {
                format!(
                    "Bildschirm {screen_number} ({} x {})",
                    size.width, size.height
                )
            }
            .into()
        })
        .collect()
}

fn main() -> Result<(), slint::PlatformError> {
    let mut startup_errors = Vec::new();
    let config = match load_config() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Could not load scoreboard settings: {error}");
            startup_errors.push(error);
            ScoreboardConfig::default()
        }
    };
    let presets = match load_presets() {
        Ok(presets) => presets,
        Err(error) => {
            eprintln!("Could not load scoreboard presets: {error}");
            startup_errors.push(error);
            Vec::new()
        }
    };
    let ui = JudoScoreboard::new()?;
    config.apply_to_ui(&ui);
    ui.set_config_error(startup_errors.join("\n").into());
    update_preset_names(&ui, &presets);
    ui.set_preset_index(if presets.is_empty() { -1 } else { 0 });
    let presets = Rc::new(RefCell::new(presets));
    let ui_weak = ui.as_weak();
    slint::invoke_from_event_loop(move || ui_weak.unwrap().window().set_maximized(true)).unwrap();

    let spectator = Rc::new(SpectatorWindow::new()?);
    let monitors = Rc::new(RefCell::new(Vec::<MonitorHandle>::new()));
    let selected_monitor = Rc::new(RefCell::new(None::<MonitorHandle>));
    let control_monitor = Rc::new(RefCell::new(None::<MonitorHandle>));
    let spectator_weak_ui = ui.as_weak();
    let spectator_for_close = Rc::clone(&spectator);
    spectator.window().on_close_requested({
        move || {
            if let Some(ui) = spectator_weak_ui.upgrade() {
                ui.set_spectator_open(false);
                ui.set_multi_monitor(false);
            }
            spectator_for_close.window().set_fullscreen(false);
            slint::CloseRequestResponse::HideWindow
        }
    });
    let spectator_for_control_close = Rc::clone(&spectator);
    ui.window().on_close_requested(move || {
        spectator_for_control_close.window().set_fullscreen(false);
        if let Err(error) = spectator_for_control_close.hide() {
            eprintln!("Could not close the spectator window with the control window: {error}");
        }
        slint::CloseRequestResponse::HideWindow
    });

    let monitor_handles = Rc::clone(&monitors);
    let preferred_monitor = Rc::clone(&selected_monitor);
    let last_control_monitor = Rc::clone(&control_monitor);
    let spectator_for_button = Rc::clone(&spectator);
    let ui_weak = ui.as_weak();
    ui.on_mirror_clicked(move || {
        let Some(ui) = ui_weak.upgrade() else {
            return;
        };

        if ui.get_spectator_open() {
            ui.set_spectator_open(false);
            ui.set_multi_monitor(false);
            spectator_for_button.window().set_fullscreen(false);
            if let Err(error) = spectator_for_button.hide() {
                eprintln!("Could not close the spectator window: {error}");
            }
            return;
        }

        let previous_selection = preferred_monitor.borrow().clone();
        let display_info = ui.window().with_winit_window(|window| {
            let monitors: Vec<_> = window.available_monitors().collect();
            let control_index = window
                .current_monitor()
                .as_ref()
                .and_then(|current| monitors.iter().position(|monitor| monitor == current));
            let control_monitor = window.current_monitor();
            let previous_index = previous_selection
                .as_ref()
                .and_then(|selected| monitors.iter().position(|monitor| monitor == selected));
            let preferred_index =
                spectator_monitor_index(control_index, previous_index, monitors.len());
            let names = monitor_names(&monitors, control_index);
            (monitors, names, preferred_index, control_monitor)
        });
        let Some((available_monitors, names, preferred_index, current_control_monitor)) =
            display_info
        else {
            eprintln!("Could not enumerate displays for the spectator window");
            return;
        };

        *monitor_handles.borrow_mut() = available_monitors;
        *last_control_monitor.borrow_mut() = current_control_monitor;
        *preferred_monitor.borrow_mut() = monitor_handles.borrow().get(preferred_index).cloned();
        ui.set_monitor_names(ModelRc::new(VecModel::from(names)));
        ui.set_monitor_index(preferred_index as i32);
        ui.set_multi_monitor(monitor_handles.borrow().len() > 1);
        ui.set_spectator_open(true);
        update_spectator_ui(&ui, &spectator_for_button);
        spectator_for_button.window().set_fullscreen(false);

        if let Err(error) = spectator_for_button.show() {
            ui.set_spectator_open(false);
            ui.set_multi_monitor(false);
            eprintln!("Could not open the spectator window: {error}");
            return;
        }

        if ui.get_multi_monitor() {
            move_spectator_to_monitor(
                &spectator_for_button,
                &monitor_handles.borrow(),
                ui.get_monitor_index(),
            );
        }
    });

    let monitor_handles = Rc::clone(&monitors);
    let preferred_monitor = Rc::clone(&selected_monitor);
    let spectator_for_selection = Rc::clone(&spectator);
    let ui_weak = ui.as_weak();
    ui.on_monitor_selected(move || {
        let Some(ui) = ui_weak.upgrade() else {
            return;
        };
        if let Ok(index) = usize::try_from(ui.get_monitor_index()) {
            if let Some(monitor) = monitor_handles.borrow().get(index).cloned() {
                *preferred_monitor.borrow_mut() = Some(monitor);
            }
        }
        move_spectator_to_monitor(
            &spectator_for_selection,
            &monitor_handles.borrow(),
            ui.get_monitor_index(),
        );
    });

    let timers = Rc::new(RefCell::new(MatchTimers::new(ui.get_match_time_min())));
    refresh_ui(&ui, &mut timers.borrow_mut());

    let timer_state = Rc::clone(&timers);
    let ui_weak = ui.as_weak();
    ui.on_scores_changed(move |_| {
        if let Some(ui) = ui_weak.upgrade() {
            let mut timers = timer_state.borrow_mut();
            timers.advance(
                Instant::now(),
                Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
            );
            refresh_ui(&ui, &mut timers);
        }
    });

    let ui_weak = ui.as_weak();
    let timer_state = Rc::clone(&timers);
    ui.on_match_timer_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
                );
                refresh_ui(&ui, &mut timers);
                if !timers.match_remaining.is_zero() && !ui.get_match_result_reached() {
                    let was_running = timers.match_running;
                    timers.match_running = !was_running;
                    if was_running {
                        timers.pause_osaekomi();
                    }
                }
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_match_timer_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
                );
                timers.match_remaining = match_duration_from_minutes(ui.get_match_time_min());
                timers.match_running = false;
                timers.reset_osaekomi();
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_save_config({
        let ui_weak = ui_weak.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return false;
            };
            if let Err(error) = save_config(&ScoreboardConfig::from_ui(&ui)) {
                eprintln!("Could not save scoreboard settings: {error}");
                ui.set_config_error(error.into());
                return false;
            }
            ui.set_config_error("".into());
            let mut timers = timer_state.borrow_mut();
            timers.advance(
                Instant::now(),
                Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
            );
            timers.match_remaining = match_duration_from_minutes(ui.get_match_time_min());
            timers.match_running = false;
            timers.reset_osaekomi();
            refresh_ui(&ui, &mut timers);
            true
        }
    });

    let preset_store = Rc::clone(&presets);
    ui.on_save_preset({
        let ui_weak = ui_weak.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return false;
            };
            let name = ui.get_preset_name().trim().to_owned();
            if let Err(error) = validate_preset_name(&name) {
                ui.set_config_error(error.into());
                return false;
            }

            let preset = ScoreboardPreset {
                name: name.clone(),
                config: ScoreboardConfig::from_ui(&ui),
            };
            let mut updated_presets = preset_store.borrow().clone();
            let name_key = name.to_lowercase();
            let index = if let Some(index) = updated_presets
                .iter()
                .position(|existing| existing.name.to_lowercase() == name_key)
            {
                updated_presets[index] = preset;
                index
            } else {
                updated_presets.push(preset);
                updated_presets.len() - 1
            };
            let Ok(index_value) = i32::try_from(index) else {
                ui.set_config_error("Zu viele Presets.".into());
                return false;
            };
            if let Err(error) = save_presets(&updated_presets) {
                eprintln!("Could not save scoreboard presets: {error}");
                ui.set_config_error(error.into());
                return false;
            }

            *preset_store.borrow_mut() = updated_presets;
            update_preset_names(&ui, &preset_store.borrow());
            ui.set_preset_index(index_value);
            ui.set_preset_name(name.into());
            ui.set_config_error("".into());
            true
        }
    });

    let preset_store = Rc::clone(&presets);
    let timer_state = Rc::clone(&timers);
    ui.on_load_preset({
        let ui_weak = ui_weak.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return false;
            };
            let Some(index) = usize::try_from(ui.get_preset_index()).ok() else {
                ui.set_config_error("Bitte zuerst ein Preset auswählen.".into());
                return false;
            };
            let Some(preset) = preset_store.borrow().get(index).cloned() else {
                ui.set_config_error("Das ausgewählte Preset ist nicht verfügbar.".into());
                return false;
            };
            if let Err(error) = save_config(&preset.config) {
                eprintln!("Could not activate scoreboard preset: {error}");
                ui.set_config_error(error.into());
                return false;
            }

            let mut timers = timer_state.borrow_mut();
            timers.advance(
                Instant::now(),
                Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
            );
            preset.config.apply_to_ui(&ui);
            timers.match_remaining = match_duration_from_minutes(preset.config.match_time_min);
            timers.match_running = false;
            timers.reset_osaekomi();
            refresh_ui(&ui, &mut timers);
            ui.set_preset_name(preset.name.into());
            ui.set_config_error("".into());
            true
        }
    });

    let preset_store = Rc::clone(&presets);
    ui.on_delete_preset({
        let ui_weak = ui_weak.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return false;
            };
            let Some(index) = usize::try_from(ui.get_preset_index()).ok() else {
                ui.set_config_error("Bitte zuerst ein Preset auswählen.".into());
                return false;
            };
            let updated_presets = match delete_preset(index, &preset_store.borrow()) {
                Ok(presets) => presets,
                Err(error) => {
                    ui.set_config_error(error.into());
                    return false;
                }
            };

            let selected_index = if updated_presets.is_empty() {
                -1
            } else {
                index.min(updated_presets.len() - 1) as i32
            };
            *preset_store.borrow_mut() = updated_presets;
            update_preset_names(&ui, &preset_store.borrow());
            ui.set_preset_index(selected_index);
            ui.set_preset_name("".into());
            ui.set_config_error("".into());
            true
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_osaekomi_white_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                let limit = Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64);
                timers.advance(Instant::now(), limit);
                if timers.white_osaekomi_elapsed < limit {
                    let starting = !timers.white_osaekomi_running;
                    timers.white_osaekomi_running = starting;
                    if starting {
                        start_match_timer_if_needed(&mut timers, ui.get_match_result_reached());
                    }
                }
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_osaekomi_white_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
                );
                timers.white_osaekomi_elapsed = Duration::ZERO;
                timers.white_osaekomi_running = false;
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_osaekomi_blue_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                let limit = Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64);
                timers.advance(Instant::now(), limit);
                if timers.blue_osaekomi_elapsed < limit {
                    let starting = !timers.blue_osaekomi_running;
                    timers.blue_osaekomi_running = starting;
                    if starting {
                        start_match_timer_if_needed(&mut timers, ui.get_match_result_reached());
                    }
                }
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_osaekomi_blue_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
                );
                timers.blue_osaekomi_elapsed = Duration::ZERO;
                timers.blue_osaekomi_running = false;
                refresh_ui(&ui, &mut timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    let timer = slint::Timer::default();
    let spectator_for_timer = Rc::clone(&spectator);
    let last_control_monitor_for_timer = Rc::clone(&control_monitor);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut timers = timer_state.borrow_mut();
            timers.advance(
                Instant::now(),
                Duration::from_secs(ui.get_osaekomi_limit_sec().max(0) as u64),
            );
            refresh_ui(&ui, &mut timers);
            if ui.get_spectator_open() {
                let display_info = ui.window().with_winit_window(|window| {
                    let monitors: Vec<_> = window.available_monitors().collect();
                    let control_monitor = window.current_monitor();
                    let control_index = control_monitor
                        .as_ref()
                        .and_then(|current| monitors.iter().position(|monitor| monitor == current));
                    (monitors, control_monitor, control_index)
                });
                if let Some((available_monitors, current_control_monitor, control_index)) =
                    display_info
                {
                    let control_monitor_changed =
                        *last_control_monitor_for_timer.borrow() != current_control_monitor;
                    if control_monitor_changed {
                        let names = monitor_names(&available_monitors, control_index);
                        *last_control_monitor_for_timer.borrow_mut() = current_control_monitor;
                        ui.set_monitor_names(ModelRc::new(VecModel::from(names)));
                    }
                }
                update_spectator_ui(&ui, &spectator_for_timer);
            }
        },
    );

    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_fractional_match_time_and_all_scoring_values() {
        let config = ScoreboardConfig {
            max_points: 12,
            ippon_points: 4,
            waza_ari_points: 2,
            yuko_points: 1,
            osaekomi_limit_sec: 25,
            match_time_min: 2.5,
            tournament: "Landesmeisterschaft".into(),
        };

        assert_eq!(
            ScoreboardConfig::parse(&config.serialize()).unwrap(),
            config
        );
    }

    #[test]
    fn config_is_saved_and_loaded_from_disk() {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "judo-scoreboard-config-{}-{timestamp}.cfg",
            std::process::id()
        ));
        let config = ScoreboardConfig {
            max_points: 12,
            ippon_points: 4,
            waza_ari_points: 2,
            yuko_points: 1,
            osaekomi_limit_sec: 25,
            match_time_min: 2.5,
            tournament: "Landesmeisterschaft".into(),
        };

        let result = save_config_at(&path, &config)
            .and_then(|()| load_config_at(&path))
            .map(|loaded| assert_eq!(loaded, config));
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        result.unwrap();
    }

    #[test]
    fn config_rejects_negative_values() {
        let config = "max_points=-1";

        assert!(ScoreboardConfig::parse(config).is_err());
    }

    #[test]
    fn old_config_and_preset_files_load_without_tournament_values() {
        let config = ScoreboardConfig::parse(
            "max_points=10\nippon_points=3\nwaza_ari_points=2\nyuko_points=1\nosaekomi_limit_sec=20\nmatch_time_min=2\n",
        )
        .unwrap();
        let presets = parse_presets("7374616e64617264|10|3|2|1|20|2").unwrap();

        assert!(config.tournament.is_empty());
        assert_eq!(presets.len(), 1);
        assert!(presets[0].config.tournament.is_empty());
    }

    #[test]
    fn presets_round_trip_names_and_fractional_settings() {
        let presets = vec![
            ScoreboardPreset {
                name: "Standard".into(),
                config: ScoreboardConfig::default(),
            },
            ScoreboardPreset {
                name: "Turnier | U18".into(),
                config: ScoreboardConfig {
                    max_points: 12,
                    ippon_points: 4,
                    waza_ari_points: 2,
                    yuko_points: 1,
                    osaekomi_limit_sec: 25,
                    match_time_min: 2.5,
                    tournament: "U18 | Judo".into(),
                },
            },
        ];

        assert_eq!(
            parse_presets(&serialize_presets(&presets)).unwrap(),
            presets
        );
    }

    #[test]
    fn presets_reject_duplicate_names_case_insensitively() {
        let presets = vec![
            ScoreboardPreset {
                name: "Standard".into(),
                config: ScoreboardConfig::default(),
            },
            ScoreboardPreset {
                name: "standard".into(),
                config: ScoreboardConfig::default(),
            },
        ];

        assert!(validate_presets(&presets).is_err());
    }

    #[test]
    fn presets_are_saved_and_loaded_from_disk() {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "judo-scoreboard-presets-{}-{timestamp}.cfg",
            std::process::id()
        ));
        let presets = vec![ScoreboardPreset {
            name: "Turnier ü18".into(),
            config: ScoreboardConfig {
                max_points: 12,
                ippon_points: 4,
                waza_ari_points: 2,
                yuko_points: 1,
                osaekomi_limit_sec: 25,
                match_time_min: 2.5,
                tournament: "Turnier 2026".into(),
            },
        }];

        let result = save_presets_at(&path, &presets)
            .and_then(|()| load_presets_at(&path))
            .map(|loaded| assert_eq!(loaded, presets));
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        result.unwrap();
    }

    #[test]
    fn deleting_preset_removes_it_from_persistent_storage() {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "judo-scoreboard-preset-delete-{}-{timestamp}.cfg",
            std::process::id()
        ));
        let presets = vec![
            ScoreboardPreset {
                name: "Standard".into(),
                config: ScoreboardConfig::default(),
            },
            ScoreboardPreset {
                name: "Turnier".into(),
                config: ScoreboardConfig {
                    max_points: 12,
                    ..ScoreboardConfig::default()
                },
            },
        ];
        let result = save_presets_at(&path, &presets).and_then(|()| {
            let remaining = delete_preset_at(&path, 0, &presets)?;
            assert_eq!(remaining, vec![presets[1].clone()]);
            assert_eq!(load_presets_at(&path)?, remaining);
            Ok(())
        });
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        result.unwrap();
    }

    #[test]
    fn match_countdown_stops_at_zero() {
        let start = Instant::now();
        let mut timers = MatchTimers::new(1.0);
        timers.last_update = start;
        timers.match_running = true;

        timers.advance(start + Duration::from_secs(61), Duration::from_secs(20));

        assert!(timers.match_remaining.is_zero());
        assert!(!timers.match_running);
    }

    #[test]
    fn match_time_accepts_fractional_minutes() {
        let timers = MatchTimers::new(2.5);

        assert_eq!(timers.match_remaining, Duration::from_secs(150));
        assert_eq!(format_countdown(timers.match_remaining), "02:30");
    }

    #[test]
    fn match_expiration_pauses_osaekomi_at_the_match_end() {
        let start = Instant::now();
        let mut timers = MatchTimers::new(1.0);
        timers.last_update = start;
        timers.match_remaining = Duration::from_secs(2);
        timers.match_running = true;
        timers.white_osaekomi_running = true;
        timers.blue_osaekomi_running = true;

        timers.advance(start + Duration::from_secs(5), Duration::from_secs(20));

        assert!(timers.match_remaining.is_zero());
        assert_eq!(timers.white_osaekomi_elapsed, Duration::from_secs(2));
        assert_eq!(timers.blue_osaekomi_elapsed, Duration::from_secs(2));
        assert!(!timers.white_osaekomi_running);
        assert!(!timers.blue_osaekomi_running);
    }

    #[test]
    fn pausing_osaekomi_preserves_elapsed_time() {
        let mut timers = MatchTimers::new(1.0);
        timers.white_osaekomi_elapsed = Duration::from_secs(5);
        timers.blue_osaekomi_elapsed = Duration::from_secs(8);
        timers.white_osaekomi_running = true;
        timers.blue_osaekomi_running = true;

        timers.pause_osaekomi();

        assert_eq!(timers.white_osaekomi_elapsed, Duration::from_secs(5));
        assert_eq!(timers.blue_osaekomi_elapsed, Duration::from_secs(8));
        assert!(!timers.white_osaekomi_running);
        assert!(!timers.blue_osaekomi_running);
    }

    #[test]
    fn resetting_osaekomi_clears_both_timers() {
        let mut timers = MatchTimers::new(1.0);
        timers.white_osaekomi_elapsed = Duration::from_secs(5);
        timers.blue_osaekomi_elapsed = Duration::from_secs(8);
        timers.white_osaekomi_running = true;
        timers.blue_osaekomi_running = true;

        timers.reset_osaekomi();

        assert_eq!(timers.white_osaekomi_elapsed, Duration::ZERO);
        assert_eq!(timers.blue_osaekomi_elapsed, Duration::ZERO);
        assert!(!timers.white_osaekomi_running);
        assert!(!timers.blue_osaekomi_running);
    }

    #[test]
    fn starting_osaekomi_starts_match_timer_if_time_remains_and_no_result_exists() {
        let mut timers = MatchTimers::new(2.0);

        start_match_timer_if_needed(&mut timers, false);

        assert!(timers.match_running);
    }

    #[test]
    fn starting_osaekomi_does_not_start_a_finished_match_timer() {
        let mut timers = MatchTimers::new(2.0);
        start_match_timer_if_needed(&mut timers, true);
        assert!(!timers.match_running);

        let mut expired_timers = MatchTimers::new(0.0);
        start_match_timer_if_needed(&mut expired_timers, false);
        assert!(!expired_timers.match_running);
    }

    #[test]
    fn fighter_osaekomi_timers_run_independently_and_respect_limit() {
        let start = Instant::now();
        let mut timers = MatchTimers::new(2.0);
        timers.last_update = start;
        timers.white_osaekomi_running = true;

        timers.advance(start + Duration::from_secs(25), Duration::from_secs(20));

        assert_eq!(timers.white_osaekomi_elapsed, Duration::from_secs(20));
        assert!(!timers.white_osaekomi_running);
        assert_eq!(timers.blue_osaekomi_elapsed, Duration::ZERO);
        assert!(!timers.blue_osaekomi_running);
    }

    #[test]
    fn match_result_is_reached_when_either_fighter_hits_max_points() {
        let no_osaekomi = Duration::ZERO;
        assert!(match_result_reached(
            10,
            10,
            0,
            20,
            no_osaekomi,
            no_osaekomi,
            0,
            0
        ));
        assert!(match_result_reached(
            10,
            0,
            10,
            20,
            no_osaekomi,
            no_osaekomi,
            0,
            0
        ));
        assert!(!match_result_reached(
            10,
            9,
            0,
            20,
            no_osaekomi,
            no_osaekomi,
            0,
            0
        ));
    }

    #[test]
    fn match_result_is_reached_at_max_osaekomi_time() {
        assert!(match_result_reached(
            10,
            0,
            0,
            20,
            Duration::from_secs(20),
            Duration::ZERO,
            0,
            0,
        ));
        assert!(!match_result_reached(
            10,
            0,
            0,
            20,
            Duration::from_secs(19),
            Duration::ZERO,
            0,
            0,
        ));
    }

    #[test]
    fn match_result_is_reached_at_three_shidos() {
        let no_osaekomi = Duration::ZERO;
        assert!(match_result_reached(
            10,
            0,
            0,
            20,
            no_osaekomi,
            no_osaekomi,
            3,
            0
        ));
        assert!(match_result_reached(
            10,
            0,
            0,
            20,
            no_osaekomi,
            no_osaekomi,
            0,
            3
        ));
        assert!(!match_result_reached(
            10,
            0,
            0,
            20,
            no_osaekomi,
            no_osaekomi,
            2,
            0
        ));
    }

    #[test]
    fn countdown_rounds_up_until_the_last_fractional_second() {
        assert_eq!(format_countdown(Duration::from_millis(1001)), "00:02");
        assert_eq!(format_countdown(Duration::ZERO), "00:00");
    }

    #[test]
    fn next_monitor_selection_advances_and_wraps() {
        assert_eq!(next_monitor_index(0, 3), 1);
        assert_eq!(next_monitor_index(2, 3), 0);
        assert_eq!(next_monitor_index(0, 1), 0);
        assert_eq!(next_monitor_index(0, 0), 0);
    }

    #[test]
    fn spectator_monitor_is_not_the_control_monitor_when_previous_selection_matches() {
        assert_eq!(spectator_monitor_index(Some(1), Some(1), 3), 2);
        assert_eq!(spectator_monitor_index(Some(2), Some(1), 3), 1);
        assert_eq!(spectator_monitor_index(Some(2), Some(3), 3), 0);
    }
}
