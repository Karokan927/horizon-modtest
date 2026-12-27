use horizon_client::hud::HudBatch;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAP_PIXELS: usize = 1024;
const MIN_VIEW_BLOCKS: f32 = 32.0;
const MAX_VIEW_BLOCKS: f32 = 768.0;
const DEFAULT_VIEW_BLOCKS: f32 = 512.0;
const ZOOM_WHEEL_FACTOR: f32 = 1.15;
const POINTER_REFERENCE_VIEW: f32 = 64.0;
const SAMPLE_RADIUS: i32 = 512;
const MAP_RECENTER_DISTANCE: i32 = 128;
const MAP_REBUILD_DISTANCE: i32 = 64;
const MAP_REBUILD_INTERVAL: Duration = Duration::from_secs(5);
const SAMPLE_SCAN_BUDGET: Duration = Duration::from_millis(1);
const SAMPLE_SCAN_COOLDOWN: Duration = Duration::from_millis(8);
const MAP_TILE_FLUSH_INTERVAL: Duration = Duration::from_secs(2);
const MAP_DIR_NAME: &str = "recipes";
const MAP_FILE_NAME: &str = "minimap.bin";
const MAP_FILE_MAGIC: &[u8; 8] = b"RCPMAP01";
const MARKS_FILE_NAME: &str = "marks.bin";
const MARKS_FILE_MAGIC: &[u8; 8] = b"RCPMRK01";
const MAX_SAVED_MARKS: u32 = 100_000;
const SETTINGS_FILE_KEY: &str = "minimap.cfg";
const SETTINGS_SAVE_INTERVAL: Duration = Duration::from_millis(350);
const CAVE_CHECK_INTERVAL: Duration = Duration::from_millis(250);
const CAVE_VERTICAL_RADIUS: i32 = 20;
const CAVE_Y_BAND_STEP: i32 = 4;
const CAVE_SCAN_BUDGET: Duration = Duration::from_millis(2);
const CAVE_TILE_FLUSH_INTERVAL: Duration = Duration::from_millis(500);
const CAVE_SOLID_COLOR: u32 = 0xFF000000;
const CAVE_OPEN_AIR_COLOR: u32 = 0xFF14181F;
const CHUNK_PIXELS: usize = 16 * 16;
const HUD_SIZE: f32 = 96.0;
const MOD_ID: &str = "recipes";
const MOD_IMAGE_SPRITE: &str = "horizon/modimage";
const SPRITE_MARKER: &str = "recipes:gui/minimap/marker";
const SPRITE_MARKS_BUTTON: &str = "recipes:gui/minimap/marks_button";
const SPRITE_PASSIVE_MOBS: &str = "recipes:gui/minimap/passive_mobs_button";
const SPRITE_HOSTILE_MOBS: &str = "recipes:gui/minimap/hostile_mobs_button";
const SPRITE_POINTER: &str = "recipes:gui/minimap/pointer";
const SPRITE_SETTINGS: &str = "recipes:gui/minimap/settings";
const SPRITE_CUSTOMIZE: &str = "recipes:gui/minimap/customize_btn";
const SPRITE_CAVE_BUTTON: &str = "recipes:gui/minimap/cave_btn";
const BUTTON_TINT_DEFAULT_HUE: f32 = 210.0;
const BUTTON_TINT_MAX_SATURATION: f32 = 0.8;
const ICON_BUTTON_SIZE: f32 = 24.0;
const MAX_MOB_LIMIT: usize = 64;
const DEFAULT_MOB_LIMIT: usize = 10;
const ZOOM_SLIDER_CX: f32 = 20.0;
const ZOOM_SLIDER_PAD: f32 = 24.0;
const UNLOADED_RGBA: [u8; 4] = [88, 92, 96, 255];
const UNLOADED_ARGB: u32 = 0xFF585C60;
const MARK_BUTTON_LABEL: &str = "Поставить метку";
const MARKS_BUTTON_LABEL: &str = "Метки";
const SETTINGS_LABEL: &str = "Настройки";
const SETTINGS_PASSIVE_MOBS_LABEL: &str = "Мирные мобы на карте";
const SETTINGS_HOSTILE_MOBS_LABEL: &str = "Враждебные мобы на карте";
const SETTINGS_HINT_1: &str = "Введите число от 0 до 64.";
const SETTINGS_HINT_2: &str = "Мобы сверх лимита не рисуются на карте.";
const SETTINGS_MINIMAP_HEADING: &str = "Мини карта";
const SETTINGS_POSITION_LABEL: &str = "Положение";
const SETTINGS_SHAPE_LABEL: &str = "Форма";
const MINIMAP_POS_TL_LABEL: &str = "Слева сверху";
const MINIMAP_POS_TR_LABEL: &str = "Справа сверху";
const MINIMAP_POS_BL_LABEL: &str = "Слева снизу";
const MINIMAP_SHAPE_ROUND_LABEL: &str = "Круглая";
const MINIMAP_SHAPE_SQUARE_LABEL: &str = "Квадратная";
const CUSTOMIZE_LABEL: &str = "Персонализация";
const CUSTOMIZE_HUE_LABEL: &str = "Оттенок";
const CUSTOMIZE_SATURATION_LABEL: &str = "Насыщенность";
const CUSTOMIZE_HINT: &str = "Оттенок применяется ко всем кнопкам карты";
const CUSTOMIZE_HUE_MAX: f32 = 360.0;
const CUSTOMIZE_SATURATION_STEP: f32 = 60.0;
const MARK_FIND_LABEL: &str = "Найти";
const MARK_TELEPORT_LABEL: &str = "Телепорт";
const MARK_DELETE_LABEL: &str = "Удалить";
const MARK_DIALOG_TITLE: &str = "Название метки";
const MARK_DIALOG_PLACEHOLDER: &str = "Введите название...";
const MARK_DIALOG_HINT: &str = "Enter — сохранить";
const MARK_CONFIRM_LABEL: &str = "Создать";
const MARK_CANCEL_LABEL: &str = "Отмена";
const MARK_DEFAULT_NAME: &str = "Метка";
const MARK_NAME_MAX_CHARS: usize = 32;
const CHEATS_DISABLED_TOOLTIP: &str = "Телепорт недоступен: нужны читы или права оператора";
const MOB_PASSIVE_LABEL: &str = "Мирные";
const MOB_HOSTILE_LABEL: &str = "Враждебные";
const CAVE_MODE_LABEL: &str = "Пещеры";
const CAVE_MODE_COLOR: u32 = 0xFF9C6BFF;
const MOB_PASSIVE_COLOR: u32 = 0xFF2ECC40;
const MOB_HOSTILE_COLOR: u32 = 0xFFE53935;
const MOB_OUTLINE_COLOR: u32 = 0xDD000000;
const FULLMAP_TOP: f32 = 32.0;
const FULLMAP_BOTTOM: f32 = 28.0;
const BOTTOM_BAR_HEIGHT: f32 = 26.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MinimapPosition {
    TopLeft,
    TopRight,
    BottomLeft,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MinimapShape {
    Round,
    Square,
}

#[derive(Clone)]
struct MapMark {
    x: f64,
    z: f64,
    surface_y: Option<f64>,
    dimension: String,
    name: String,
    color: u32,
}

struct MarkDraft {
    x: f64,
    z: f64,
    surface_y: Option<f64>,
    dimension: &'static str,
    name: String,
}

#[derive(Clone, Copy)]
struct ContextMenu {
    world_x: f64,
    world_z: f64,
    button_x: f32,
    button_y: f32,
    button_w: f32,
    button_h: f32,
}

#[derive(Clone, PartialEq, Eq)]
struct ChunkTile {
    colors: [u32; CHUNK_PIXELS],
    heights: [i16; CHUNK_PIXELS],
}

impl ChunkTile {
    fn empty() -> Self {
        Self {
            colors: [0; CHUNK_PIXELS],
            heights: [0; CHUNK_PIXELS],
        }
    }
}

struct MapImage {
    origin_x: i32,
    origin_z: i32,
    center_x: i32,
    center_z: i32,
    dimension: String,
    pixels: Vec<u8>,
    version: u64,
    tiles_revision: u64,
    cave: bool,
    cave_y: i32,
}

struct MinimapState {
    map: Option<MapImage>,
    tiles: HashMap<String, HashMap<[i32; 2], ChunkTile>>,
    tiles_revision: u64,
    cache_dirty: bool,
    map_path: Option<PathBuf>,
    last_sample: Option<Instant>,
    last_sample_pos: (i32, i32),
    last_sample_work: Option<Instant>,
    sample_snapshot: Option<crate::mod_api::NativeClientChunks>,
    sample_dimension: String,
    sample_from: [i32; 2],
    sample_to: [i32; 2],
    sample_pending: VecDeque<[i32; 2]>,
    tiles_changed: bool,
    last_tile_flush: Option<Instant>,
    cave_tiles: HashMap<String, HashMap<[i32; 2], ChunkTile>>,
    cave_revision: u64,
    cave_band_y: Option<i32>,
    cave_pending: VecDeque<[i32; 2]>,
    cave_snapshot: Option<crate::mod_api::NativeClientChunks>,
    cave_dimension: String,
    cave_from: [i32; 2],
    cave_to: [i32; 2],
    cave_last_sample: Option<Instant>,
    cave_last_sample_pos: (i32, i32),
    cave_last_work: Option<Instant>,
    cave_tiles_changed: bool,
    cave_last_flush: Option<Instant>,
    cave_mode_served: bool,
    fullmap_open: bool,
    view_blocks: f32,
    pan_x: f64,
    pan_z: f64,
    marks: Vec<MapMark>,
    marks_dirty: bool,
    marks_path: Option<PathBuf>,
    mark_draft: Option<MarkDraft>,
    marks_panel_open: bool,
    settings_panel_open: bool,
    customize_panel_open: bool,
    customize_dragging: Option<usize>,
    button_hue: f32,
    button_tint_strength: f32,
    settings_focus_hostile: bool,
    passive_mob_limit: usize,
    passive_mob_input: String,
    hostile_mob_limit: usize,
    hostile_mob_input: String,
    show_passive_mobs: bool,
    show_hostile_mobs: bool,
    cave_mode_active: bool,
    last_cave_check: Option<Instant>,
    pending_chat: Option<String>,
    pending_screen_close: bool,
    context_menu: Option<ContextMenu>,
    drag_suppressed: bool,
    slider_dragging: bool,
    minimap_position: MinimapPosition,
    minimap_shape: MinimapShape,
    settings_dirty: bool,
    last_settings_save: Option<Instant>,
    uploaded_version: u64,
}

impl Default for MinimapState {
    fn default() -> Self {
        Self {
            map: None,
            tiles: HashMap::new(),
            tiles_revision: 0,
            cache_dirty: false,
            map_path: None,
            last_sample: None,
            last_sample_pos: (0, 0),
            last_sample_work: None,
            sample_snapshot: None,
            sample_dimension: String::new(),
            sample_from: [0, 0],
            sample_to: [0, 0],
            sample_pending: VecDeque::new(),
            tiles_changed: false,
            last_tile_flush: None,
            cave_tiles: HashMap::new(),
            cave_revision: 0,
            cave_band_y: None,
            cave_pending: VecDeque::new(),
            cave_snapshot: None,
            cave_dimension: String::new(),
            cave_from: [0, 0],
            cave_to: [0, 0],
            cave_last_sample: None,
            cave_last_sample_pos: (0, 0),
            cave_last_work: None,
            cave_tiles_changed: false,
            cave_last_flush: None,
            cave_mode_served: false,
            fullmap_open: false,
            view_blocks: DEFAULT_VIEW_BLOCKS,
            pan_x: 0.0,
            pan_z: 0.0,
            marks: Vec::new(),
            marks_dirty: false,
            marks_path: None,
            mark_draft: None,
            marks_panel_open: false,
            settings_panel_open: false,
            customize_panel_open: false,
            customize_dragging: None,
            button_hue: BUTTON_TINT_DEFAULT_HUE,
            button_tint_strength: 0.0,
            settings_focus_hostile: false,
            passive_mob_limit: DEFAULT_MOB_LIMIT,
            passive_mob_input: DEFAULT_MOB_LIMIT.to_string(),
            hostile_mob_limit: DEFAULT_MOB_LIMIT,
            hostile_mob_input: DEFAULT_MOB_LIMIT.to_string(),
            show_passive_mobs: true,
            show_hostile_mobs: true,
            cave_mode_active: false,
            last_cave_check: None,
            pending_chat: None,
            pending_screen_close: false,
            context_menu: None,
            drag_suppressed: false,
            slider_dragging: false,
            minimap_position: MinimapPosition::TopRight,
            minimap_shape: MinimapShape::Square,
            settings_dirty: false,
            last_settings_save: None,
            uploaded_version: 0,
        }
    }
}

static STATE: LazyLock<Mutex<MinimapState>> = LazyLock::new(|| Mutex::new(MinimapState::default()));
static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);
static MARK_COLOR_COUNTER: AtomicU64 = AtomicU64::new(0);

fn state() -> MutexGuard<'static, MinimapState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Permission level the window's client was told it has. The server sends the
/// local player's level (0..=4) as an entity event; singleplayer's owner gets 4
/// while the world allows commands. `game.allow_commands()` reads the server's
/// `level.allow_commands`, which the window's copy does not hold.
fn can_use_commands(game: &crate::game::Game<'_>) -> bool {
    game.ui.registries.permission >= 2
}

fn position_key(position: MinimapPosition) -> &'static str {
    match position {
        MinimapPosition::TopLeft => "topleft",
        MinimapPosition::TopRight => "topright",
        MinimapPosition::BottomLeft => "bottomleft",
    }
}

fn shape_key(shape: MinimapShape) -> &'static str {
    match shape {
        MinimapShape::Round => "round",
        MinimapShape::Square => "square",
    }
}

fn serialize_map_settings(st: &MinimapState) -> String {
    format!(
        "version=1\nposition={}\nshape={}\npassive_limit={}\nhostile_limit={}\nshow_passive={}\nshow_hostile={}\nhue={:.4}\ntint_strength={:.4}\nview_blocks={:.4}\n",
        position_key(st.minimap_position),
        shape_key(st.minimap_shape),
        st.passive_mob_limit.min(MAX_MOB_LIMIT),
        st.hostile_mob_limit.min(MAX_MOB_LIMIT),
        if st.show_passive_mobs { 1 } else { 0 },
        if st.show_hostile_mobs { 1 } else { 0 },
        st.button_hue,
        st.button_tint_strength,
        st.view_blocks,
    )
}

fn apply_map_settings(st: &mut MinimapState, text: &str) {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "position" => match value {
                "topleft" => st.minimap_position = MinimapPosition::TopLeft,
                "topright" => st.minimap_position = MinimapPosition::TopRight,
                "bottomleft" => st.minimap_position = MinimapPosition::BottomLeft,
                _ => {}
            },
            "shape" => match value {
                "round" => st.minimap_shape = MinimapShape::Round,
                "square" => st.minimap_shape = MinimapShape::Square,
                _ => {}
            },
            "passive_limit" => {
                if let Ok(limit) = value.parse::<usize>() {
                    let limit = limit.min(MAX_MOB_LIMIT);
                    st.passive_mob_limit = limit;
                    st.passive_mob_input = limit.to_string();
                }
            }
            "hostile_limit" => {
                if let Ok(limit) = value.parse::<usize>() {
                    let limit = limit.min(MAX_MOB_LIMIT);
                    st.hostile_mob_limit = limit;
                    st.hostile_mob_input = limit.to_string();
                }
            }
            "show_passive" => {
                if matches!(value, "0" | "1") {
                    st.show_passive_mobs = value == "1";
                }
            }
            "show_hostile" => {
                if matches!(value, "0" | "1") {
                    st.show_hostile_mobs = value == "1";
                }
            }
            "hue" => {
                if let Ok(hue) = value.parse::<f32>() {
                    if hue.is_finite() {
                        st.button_hue = hue.rem_euclid(CUSTOMIZE_HUE_MAX);
                    }
                }
            }
            "tint_strength" => {
                if let Ok(strength) = value.parse::<f32>() {
                    if strength.is_finite() {
                        st.button_tint_strength = strength.clamp(0.0, 100.0);
                    }
                }
            }
            "view_blocks" => {
                if let Ok(view) = value.parse::<f32>() {
                    if view.is_finite() {
                        st.view_blocks = clamp_view_blocks(view);
                    }
                }
            }
            _ => {}
        }
    }
}

fn save_map_settings(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    let text = serialize_map_settings(st);
    game.native_set_setting(MOD_ID, SETTINGS_FILE_KEY, &text);
    st.settings_dirty = false;
    st.last_settings_save = Some(Instant::now());
}

fn load_map_settings(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    if let Some(text) = game.native_setting(MOD_ID, SETTINGS_FILE_KEY) {
        apply_map_settings(st, &text);
    }
    st.settings_dirty = false;
    st.last_settings_save = None;
}

fn flush_map_settings(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    if !st.settings_dirty {
        return;
    }
    let due = st
        .last_settings_save
        .map_or(true, |last| last.elapsed() >= SETTINGS_SAVE_INTERVAL);
    if due {
        save_map_settings(game, st);
    }
}

fn reset_map_ui(st: &mut MinimapState) {
    st.map = None;
    st.fullmap_open = false;
    st.uploaded_version = 0;
    st.view_blocks = DEFAULT_VIEW_BLOCKS;
    st.pan_x = 0.0;
    st.pan_z = 0.0;
    st.marks.clear();
    st.mark_draft = None;
    st.marks_panel_open = false;
    st.settings_panel_open = false;
    st.customize_panel_open = false;
    st.customize_dragging = None;
    st.settings_focus_hostile = false;
    st.pending_chat = None;
    st.pending_screen_close = false;
    st.context_menu = None;
    st.drag_suppressed = false;
    st.slider_dragging = false;
    st.last_sample = None;
    st.last_sample_pos = (0, 0);
    st.last_sample_work = None;
    st.sample_snapshot = None;
    st.sample_dimension.clear();
    st.sample_from = [0, 0];
    st.sample_to = [0, 0];
    st.sample_pending.clear();
    st.tiles_changed = false;
    st.last_tile_flush = None;
    st.last_settings_save = None;
    st.cave_mode_active = false;
    st.last_cave_check = None;
    st.cave_tiles.clear();
    st.cave_revision = 0;
    st.cave_band_y = None;
    st.cave_pending.clear();
    st.cave_snapshot = None;
    st.cave_dimension.clear();
    st.cave_from = [0, 0];
    st.cave_to = [0, 0];
    st.cave_last_sample = None;
    st.cave_last_sample_pos = (0, 0);
    st.cave_last_work = None;
    st.cave_tiles_changed = false;
    st.cave_last_flush = None;
    st.cave_mode_served = false;
}

fn clear_world_state(st: &mut MinimapState) {
    reset_map_ui(st);
    st.tiles.clear();
    st.tiles_revision = 0;
    st.cache_dirty = false;
    st.map_path = None;
    st.marks_dirty = false;
    st.marks_path = None;
}

pub fn on_world_lifecycle(game: &mut crate::game::Game<'_>, phase: crate::mod_api::WorldPhase) {
    use crate::mod_api::WorldPhase;
    if phase == WorldPhase::WorldOpenReady {
        let world_dir = game.native_world_dir();
        let path = world_dir
            .as_ref()
            .map(|dir| dir.join(MAP_DIR_NAME).join(MAP_FILE_NAME));
        let marks_path = world_dir
            .as_ref()
            .map(|dir| dir.join(MAP_DIR_NAME).join(MARKS_FILE_NAME));
        let tiles = match &path {
            Some(file) => load_map_cache(file),
            None => HashMap::new(),
        };
        let marks = match &marks_path {
            Some(file) => load_marks_file(file),
            None => Vec::new(),
        };
        let mut st = state();
        reset_map_ui(&mut st);
        load_map_settings(game, &mut st);
        st.tiles_revision = if tiles.is_empty() { 0 } else { 1 };
        st.tiles = tiles;
        st.cache_dirty = false;
        st.map_path = path;
        st.marks = marks;
        st.marks_dirty = false;
        st.marks_path = marks_path;
        st.last_sample = None;
        st.last_sample_pos = (0, 0);
        return;
    }
    if phase == WorldPhase::WorldCloseFinal || phase == WorldPhase::WorldCloseFailed {
        let mut st = state();
        if st.cache_dirty {
            let path = st.map_path.clone().or_else(|| {
                game.native_world_dir()
                    .map(|dir| dir.join(MAP_DIR_NAME).join(MAP_FILE_NAME))
            });
            if let Some(file) = path {
                if save_map_cache(&file, &st.tiles) {
                    st.cache_dirty = false;
                }
            }
        }
        save_map_settings(game, &mut st);
        if st.marks_dirty && st.marks_path.is_none() {
            st.marks_path = game
                .native_world_dir()
                .map(|dir| dir.join(MAP_DIR_NAME).join(MARKS_FILE_NAME));
        }
        flush_marks(&mut st);
        clear_world_state(&mut st);
        return;
    }
    let mut st = state();
    clear_world_state(&mut st);
}

pub fn on_world_save(game: &crate::game::Game<'_>) {
    let mut st = state();
    if st.settings_dirty {
        save_map_settings(game, &mut st);
    }
    if st.marks_dirty && st.marks_path.is_none() {
        st.marks_path = game
            .native_world_dir()
            .map(|dir| dir.join(MAP_DIR_NAME).join(MARKS_FILE_NAME));
    }
    flush_marks(&mut st);
    if !st.cache_dirty {
        return;
    }
    let path = st.map_path.clone().or_else(|| {
        game.native_world_dir()
            .map(|dir| dir.join(MAP_DIR_NAME).join(MAP_FILE_NAME))
    });
    let Some(file) = path else {
        return;
    };
    if save_map_cache(&file, &st.tiles) {
        st.cache_dirty = false;
        if st.map_path.is_none() {
            st.map_path = Some(file);
        }
    }
}

pub fn on_key(game: &mut crate::game::Game<'_>, key: &str, pressed: bool) {
    if !pressed {
        return;
    }
    if key == "key.keyboard.escape" {
        // Экран `Screen::Mod` движок закроет сам; здесь только снимаем флаг.
        let mut st = state();
        st.fullmap_open = false;
        st.marks_panel_open = false;
        st.settings_panel_open = false;
        st.customize_panel_open = false;
        st.customize_dragging = None;
        st.settings_focus_hostile = false;
        st.mark_draft = None;
        st.context_menu = None;
        st.slider_dragging = false;
        return;
    }
    if game.native_mod_screen() == Some(MOD_ID) {
        if key == "key.keyboard.backspace" {
            let mut st = state();
            if st.settings_panel_open {
                edit_active_mob_limit_backspace(&mut st);
            } else if st.mark_draft.is_some() {
                edit_mark_draft_backspace(&mut st);
            }
            return;
        }
        if key == "key.keyboard.enter" || key == "key.keyboard.keypad.enter" {
            let mut st = state();
            if st.mark_draft.is_some() {
                confirm_mark_draft(&mut st);
            }
            return;
        }
        if let Some(digit) = key_digit(key) {
            let mut st = state();
            if st.settings_panel_open {
                edit_active_mob_limit_digit(&mut st, digit);
            }
            return;
        }
    }
    if key != "key.keyboard.m" {
        return;
    }
    if game.native_mod_screen() == Some(MOD_ID) {
        let mut st = state();
        st.fullmap_open = false;
        st.settings_panel_open = false;
        st.customize_panel_open = false;
        st.customize_dragging = None;
        st.settings_focus_hostile = false;
        st.mark_draft = None;
        st.context_menu = None;
        st.slider_dragging = false;
        drop(st);
        game.native_mod_screen_close(MOD_ID);
        return;
    }
    if !game.native_playing() {
        return;
    }
    let mut st = state();
    ensure_map(game, &mut st);
    ensure_uploaded(game, &mut st);
    if game.native_mod_screen_open(MOD_ID) {
        st.fullmap_open = true;
        st.cave_mode_active = player_is_in_cave(game);
        st.last_cave_check = Some(Instant::now());
        st.pan_x = 0.0;
        st.pan_z = 0.0;
        st.marks_panel_open = false;
        st.settings_panel_open = false;
        st.customize_panel_open = false;
        st.customize_dragging = None;
        st.settings_focus_hostile = false;
        st.context_menu = None;
        st.drag_suppressed = false;
        st.slider_dragging = false;
    }
}

fn key_digit(key: &str) -> Option<u8> {
    let rest = key.strip_prefix("key.keyboard.")?;
    let rest = rest.strip_prefix("keypad.").unwrap_or(rest);
    let bytes = rest.as_bytes();
    (bytes.len() == 1 && bytes[0].is_ascii_digit()).then(|| bytes[0] - b'0')
}

fn edit_active_mob_limit_digit(st: &mut MinimapState, digit: u8) {
    let hostile = st.settings_focus_hostile;
    let current = if hostile {
        st.hostile_mob_input.clone()
    } else {
        st.passive_mob_input.clone()
    };
    let candidate = if current == "0" {
        digit.to_string()
    } else {
        format!("{}{}", current, digit)
    };
    if let Ok(value) = candidate.parse::<usize>() {
        if value <= MAX_MOB_LIMIT {
            if hostile {
                st.hostile_mob_input = candidate;
                st.hostile_mob_limit = value;
            } else {
                st.passive_mob_input = candidate;
                st.passive_mob_limit = value;
            }
            st.settings_dirty = true;
        }
    }
}

fn edit_active_mob_limit_backspace(st: &mut MinimapState) {
    let hostile = st.settings_focus_hostile;
    let mut text = if hostile {
        st.hostile_mob_input.clone()
    } else {
        st.passive_mob_input.clone()
    };
    text.pop();
    if text.is_empty() {
        text.push('0');
    }
    let value = text.parse::<usize>().unwrap_or(0).min(MAX_MOB_LIMIT);
    if hostile {
        st.hostile_mob_input = text;
        st.hostile_mob_limit = value;
    } else {
        st.passive_mob_input = text;
        st.passive_mob_limit = value;
    }
    st.settings_dirty = true;
}

fn edit_mark_draft_backspace(st: &mut MinimapState) {
    if let Some(draft) = st.mark_draft.as_mut() {
        draft.name.pop();
    }
}

fn confirm_mark_draft(st: &mut MinimapState) {
    let Some(draft) = st.mark_draft.take() else {
        return;
    };
    let trimmed = draft.name.trim();
    let name = if trimmed.is_empty() {
        MARK_DEFAULT_NAME.to_string()
    } else {
        trimmed.chars().take(MARK_NAME_MAX_CHARS).collect()
    };
    let color = next_mark_color();
    st.marks.push(MapMark {
        x: draft.x,
        z: draft.z,
        surface_y: draft.surface_y,
        dimension: draft.dimension.to_string(),
        name,
        color,
    });
    st.marks_dirty = true;
}

fn next_mark_color() -> u32 {
    // SplitMix64 over time + counter gives a fresh randomized hue per mark.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = MARK_COLOR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut z = nanos
        .wrapping_add(counter.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let hue = (z % 360) as f32;
    hsv_to_rgb(hue, 0.74, 0.98) | 0xFF00_0000
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> u32 {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to_u8 = |value: f32| ((value + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (to_u8(r) << 16) | (to_u8(g) << 8) | to_u8(b)
}

pub fn on_char(game: &crate::game::Game<'_>, c: char, canceled: &mut bool) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let mut st = state();
    if let Some(draft) = st.mark_draft.as_mut() {
        // Let the name dialog own all printable input; control characters are
        // handled as keys (Backspace/Enter) through `on_key`.
        if !c.is_control() && draft.name.chars().count() < MARK_NAME_MAX_CHARS {
            draft.name.push(c);
        }
        *canceled = true;
    }
}

pub fn on_screen_key_pre(game: &crate::game::Game<'_>, key: &str, canceled: &mut bool) {
    if key != "key.keyboard.escape" || game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let mut st = state();
    if st.mark_draft.take().is_some() {
        // Esc closes only the name dialog; keep the full map open.
        st.context_menu = None;
        st.drag_suppressed = false;
        *canceled = true;
        return;
    }
    if st.marks_panel_open
        || st.settings_panel_open
        || st.customize_panel_open
        || st.context_menu.is_some()
    {
        // Esc closes the open map menu first; a second Esc closes the map.
        st.marks_panel_open = false;
        st.settings_panel_open = false;
        st.customize_panel_open = false;
        st.customize_dragging = None;
        st.settings_focus_hostile = false;
        st.context_menu = None;
        st.drag_suppressed = false;
        *canceled = true;
    }
}

pub fn on_tick(game: &mut crate::game::Game<'_>) {
    // Server-side Game (singleplayer integrated server): UI state belongs to
    // the window's Game, so its tick must not clear the context menu or eat
    // the queued chat command.
    if !game.native_window() {
        return;
    }
    let mut st = state();
    if let Some(command) = st.pending_chat.take() {
        let _ = game.native_send_chat(&command);
    }
    if st.pending_screen_close {
        st.pending_screen_close = false;
        st.fullmap_open = false;
        st.marks_panel_open = false;
        st.settings_panel_open = false;
        st.customize_panel_open = false;
        st.customize_dragging = None;
        st.settings_focus_hostile = false;
        st.mark_draft = None;
        st.context_menu = None;
        st.slider_dragging = false;
        drop(st);
        game.native_mod_screen_close(MOD_ID);
        return;
    }
    flush_map_settings(game, &mut st);
    flush_marks(&mut st);
    if st
        .last_cave_check
        .map_or(true, |last| last.elapsed() >= CAVE_CHECK_INTERVAL)
    {
        st.cave_mode_active = player_is_in_cave(game);
        st.last_cave_check = Some(Instant::now());
    }
    if game.native_mod_screen() != Some(MOD_ID) {
        st.context_menu = None;
        st.mark_draft = None;
        st.customize_dragging = None;
        st.drag_suppressed = false;
        st.slider_dragging = false;
        return;
    }
    ensure_map(game, &mut st);
    ensure_uploaded(game, &mut st);
}

pub fn on_wheel(game: &mut crate::game::Game<'_>, steps: f32, claimed: &mut bool) {
    if steps == 0.0 || game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let mut st = state();
    if st.mark_draft.is_some() {
        *claimed = true;
        return;
    }
    apply_zoom_steps(&mut st.view_blocks, steps);
    st.settings_dirty = true;
    *claimed = true;
}

pub fn on_screen_scroll(game: &crate::game::Game<'_>, scroll: [f64; 2], canceled: &mut bool) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let dy = scroll[1];
    if dy == 0.0 {
        return;
    }
    let mut st = state();
    if st.mark_draft.is_some() {
        *canceled = true;
        return;
    }
    apply_zoom_steps(&mut st.view_blocks, dy as f32);
    st.settings_dirty = true;
    st.context_menu = None;
    *canceled = true;
}

pub fn on_screen_press(
    game: &crate::game::Game<'_>,
    rect: [f32; 4],
    mouse: [f32; 2],
    button: i32,
    canceled: &mut bool,
) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let w = rect[2].max(1.0);
    let h = rect[3].max(1.0);
    let map_y = FULLMAP_TOP;
    let map_h = (h - FULLMAP_TOP - FULLMAP_BOTTOM).max(1.0);
    let mx = mouse[0];
    let my = mouse[1];

    if button == 1 {
        let mut st = state();
        st.context_menu = None;
        if st.mark_draft.is_some() {
            *canceled = true;
            return;
        }
        if mx < 0.0 || mx > w || my < map_y || my > map_y + map_h || zoom_slider_hit([mx, my], h) {
            *canceled = true;
            return;
        }
        let Some(player) = game.native_player() else {
            *canceled = true;
            return;
        };
        let zoom = clamp_view_blocks(st.view_blocks);
        let (view_w, view_h) = fullmap_view(zoom, w, map_h);
        let scale_x = (w / view_w).max(0.0001);
        let scale_y = (map_h / view_h).max(0.0001);
        let world_left = player.x + st.pan_x - view_w as f64 * 0.5;
        let world_top = player.z + st.pan_z - view_h as f64 * 0.5;
        let world_x = world_left + mx as f64 / scale_x as f64;
        let world_z = world_top + (my - map_y) as f64 / scale_y as f64;
        let text_w = game.native_text_width(MARK_BUTTON_LABEL);
        let button_w = text_w + 24.0;
        let button_h = 24.0;
        let button_x = (mx + 4.0).min(w - button_w - 4.0).max(4.0);
        let button_y = (my + 4.0).min(h - button_h - 4.0).max(4.0);
        st.context_menu = Some(ContextMenu {
            world_x,
            world_z,
            button_x,
            button_y,
            button_w,
            button_h,
        });
        *canceled = true;
        return;
    }

    if button == 0 {
        let mut st = state();
        if st.mark_draft.is_some() {
            let dialog = mark_dialog_rect(0.0, FULLMAP_TOP, w, map_h);
            let (cancel_rect, confirm_rect) = mark_dialog_button_rects(dialog);
            if point_in_rect([mx, my], confirm_rect) {
                confirm_mark_draft(&mut st);
            } else if point_in_rect([mx, my], cancel_rect) {
                st.mark_draft = None;
            }
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        if st.customize_panel_open {
            let panel = customize_panel_rect(0.0, FULLMAP_TOP, w, map_h);
            if point_in_rect([mx, my], panel) {
                for row in 0..2 {
                    let track = customize_slider_track(panel, row);
                    let hit = [
                        track[0] - 8.0,
                        track[1] - 8.0,
                        track[2] + 16.0,
                        track[3] + 16.0,
                    ];
                    if point_in_rect([mx, my], hit) {
                        st.customize_dragging = Some(row);
                        set_customize_slider(&mut st, row, mx, track);
                        break;
                    }
                }
                st.context_menu = None;
                st.drag_suppressed = true;
                *canceled = true;
                return;
            }
        }
        if zoom_slider_hit([mx, my], h) {
            st.view_blocks = zoom_slider_view(my, map_y, map_h);
            st.settings_dirty = true;
            st.slider_dragging = true;
            st.drag_suppressed = true;
            st.context_menu = None;
            *canceled = true;
            return;
        }
        let (passive_btn, hostile_btn, cave_btn) = top_toggle_rects(game, w);
        if point_in_rect([mx, my], passive_btn) {
            st.show_passive_mobs = !st.show_passive_mobs;
            st.settings_dirty = true;
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        if point_in_rect([mx, my], hostile_btn) {
            st.show_hostile_mobs = !st.show_hostile_mobs;
            st.settings_dirty = true;
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        if point_in_rect([mx, my], cave_btn) {
            // Кнопка режима пещер пока без функционала; её состояние
            // определяется положением игрока (пещера/поверхность).
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        if let Some(menu) = st.context_menu {
            let inside = mx >= menu.button_x
                && mx <= menu.button_x + menu.button_w
                && my >= menu.button_y
                && my <= menu.button_y + menu.button_h;
            st.context_menu = None;
            if inside {
                if let Some(player) = game.native_player() {
                    let surface_y = surface_y_at(
                        game,
                        menu.world_x.floor() as i32,
                        menu.world_z.floor() as i32,
                    );
                    st.mark_draft = Some(MarkDraft {
                        x: menu.world_x,
                        z: menu.world_z,
                        surface_y,
                        dimension: player.dimension,
                        name: String::new(),
                    });
                    st.marks_panel_open = false;
                    st.settings_panel_open = false;
                    st.customize_panel_open = false;
                    st.settings_focus_hostile = false;
                }
                st.drag_suppressed = true;
                *canceled = true;
                return;
            }
        }
        if st.settings_panel_open {
            let panel = settings_panel_rect(0.0, FULLMAP_TOP, w, map_h);
            if point_in_rect([mx, my], panel) {
                let passive_input = settings_input_rect(panel[0], panel[1], panel[2], 0);
                let hostile_input = settings_input_rect(panel[0], panel[1], panel[2], 1);
                if point_in_rect([mx, my], passive_input) {
                    st.settings_focus_hostile = false;
                } else if point_in_rect([mx, my], hostile_input) {
                    st.settings_focus_hostile = true;
                }
                let pos_rects = settings_position_button_rects(panel[0], panel[1], panel[2]);
                let positions = [
                    MinimapPosition::TopLeft,
                    MinimapPosition::TopRight,
                    MinimapPosition::BottomLeft,
                ];
                for (rect, position) in pos_rects.into_iter().zip(positions) {
                    if point_in_rect([mx, my], rect) && st.minimap_position != position {
                        st.minimap_position = position;
                        st.settings_dirty = true;
                    }
                }
                let shape_rects = settings_shape_button_rects(panel[0], panel[1], panel[2]);
                let shapes = [MinimapShape::Round, MinimapShape::Square];
                for (rect, shape) in shape_rects.into_iter().zip(shapes) {
                    if point_in_rect([mx, my], rect) && st.minimap_shape != shape {
                        st.minimap_shape = shape;
                        st.settings_dirty = true;
                    }
                }
                st.context_menu = None;
                st.drag_suppressed = true;
                *canceled = true;
                return;
            }
        }
        if st.marks_panel_open {
            let panel = marks_panel_rect(0.0, FULLMAP_TOP, w, map_h);
            if point_in_rect([mx, my], panel) {
                *canceled = true;
                st.drag_suppressed = true;
                if let Some(player) = game.native_player() {
                    let matching: Vec<usize> = st
                        .marks
                        .iter()
                        .enumerate()
                        .filter(|(_, mark)| mark.dimension == player.dimension)
                        .map(|(idx, _)| idx)
                        .collect();
                    let max_rows = marks_max_rows(panel[3]);
                    let mut find_idx: Option<usize> = None;
                    let mut teleport_idx: Option<usize> = None;
                    let mut delete_idx: Option<usize> = None;
                    for row in 0..matching.len().min(max_rows) {
                        let row_y = marks_row_y(panel[1], row);
                        let (find_rect, teleport_rect, delete_rect) =
                            marks_row_button_rects(game, panel[0], panel[2], row_y);
                        if point_in_rect([mx, my], find_rect) {
                            find_idx = Some(matching[row]);
                            break;
                        }
                        if point_in_rect([mx, my], teleport_rect) {
                            teleport_idx = Some(matching[row]);
                            break;
                        }
                        if point_in_rect([mx, my], delete_rect) {
                            delete_idx = Some(matching[row]);
                            break;
                        }
                    }
                    if let Some(idx) = find_idx {
                        let mark = st.marks[idx].clone();
                        st.marks_panel_open = false;
                        st.context_menu = None;
                        st.pan_x = mark.x - player.x;
                        st.pan_z = mark.z - player.z;
                    } else if let Some(idx) = teleport_idx {
                        if can_use_commands(game) {
                            let mark = st.marks[idx].clone();
                            let surface_y = mark.surface_y.or_else(|| {
                                surface_y_at(game, mark.x.floor() as i32, mark.z.floor() as i32)
                            });
                            let y = surface_y.unwrap_or(player.y);
                            let command = format!("/tp @s {:.2} {:.2} {:.2}", mark.x, y, mark.z);
                            // `native_send_chat` требует `&mut self`, а press-хук даёт только `&Game`;
                            // команда отправится из `on_tick`, где доступен `&mut Game`.
                            st.pending_chat = Some(command);
                            st.pending_screen_close = true;
                            st.marks_panel_open = false;
                        }
                    } else if let Some(idx) = delete_idx {
                        st.marks.remove(idx);
                        st.marks_dirty = true;
                    }
                }
                return;
            }
        }
        let settings_btn = settings_button_rect(h);
        if point_in_rect([mx, my], settings_btn) {
            st.settings_panel_open = !st.settings_panel_open;
            if st.settings_panel_open {
                st.marks_panel_open = false;
                st.customize_panel_open = false;
                st.settings_focus_hostile = false;
            }
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        let customize_btn = customize_button_rect(h);
        if point_in_rect([mx, my], customize_btn) {
            st.customize_panel_open = !st.customize_panel_open;
            if st.customize_panel_open {
                st.marks_panel_open = false;
                st.settings_panel_open = false;
                st.settings_focus_hostile = false;
            } else {
                st.customize_dragging = None;
            }
            st.context_menu = None;
            st.drag_suppressed = true;
            *canceled = true;
            return;
        }
        let btn = marks_button_rect(h);
        if mx >= btn[0] && mx <= btn[0] + btn[2] && my >= btn[1] && my <= btn[1] + btn[3] {
            st.marks_panel_open = !st.marks_panel_open;
            if st.marks_panel_open {
                st.settings_panel_open = false;
                st.customize_panel_open = false;
                st.settings_focus_hostile = false;
            }
            st.drag_suppressed = true;
            *canceled = true;
        }
    }
}

pub fn on_screen_release(game: &crate::game::Game<'_>, button: i32) {
    if game.native_mod_screen() != Some(MOD_ID) || button != 0 {
        return;
    }
    let mut st = state();
    st.drag_suppressed = false;
    st.slider_dragging = false;
    st.customize_dragging = None;
}

pub fn on_screen_drag(
    game: &crate::game::Game<'_>,
    rect: [f32; 4],
    mouse: [f32; 2],
    button: i32,
    delta: [f32; 2],
    canceled: &mut bool,
) {
    if game.native_mod_screen() != Some(MOD_ID) || button != 0 {
        return;
    }
    let map_w = rect[2].max(1.0);
    let map_h = (rect[3] - FULLMAP_TOP - FULLMAP_BOTTOM).max(1.0);
    let mut st = state();
    if let Some(row) = st.customize_dragging {
        let panel = customize_panel_rect(0.0, FULLMAP_TOP, map_w, map_h);
        let track = customize_slider_track(panel, row);
        set_customize_slider(&mut st, row, mouse[0], track);
        st.context_menu = None;
        *canceled = true;
        return;
    }
    if st.mark_draft.is_some() {
        *canceled = true;
        return;
    }
    if st.slider_dragging {
        st.view_blocks = zoom_slider_view(mouse[1], FULLMAP_TOP, map_h);
        st.settings_dirty = true;
        st.context_menu = None;
        *canceled = true;
        return;
    }
    if st.drag_suppressed {
        *canceled = true;
        return;
    }
    let (dx, dy) = (delta[0], delta[1]);
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    st.context_menu = None;
    let zoom = clamp_view_blocks(st.view_blocks);
    let (view_w, _) = fullmap_view(zoom, map_w, map_h);
    let scale = (map_w / view_w).max(0.0001);
    st.pan_x -= dx as f64 / scale as f64;
    st.pan_z -= dy as f64 / scale as f64;
    *canceled = true;
}

pub fn on_screen_render_post(game: &crate::game::Game<'_>, batch: &mut HudBatch) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let st = state();
    draw_full_map(game, batch, &st);
}

pub fn on_gui_layer_post(game: &mut crate::game::Game<'_>, layer: &str, batch: &mut HudBatch) {
    if !game.native_playing() || layer != "minecraft:hotbar" {
        return;
    }
    let mut st = state();
    st.fullmap_open = false;
    ensure_map(game, &mut st);
    ensure_uploaded(game, &mut st);
    draw_hud_map(game, batch, &st);
}

fn player_is_in_cave(game: &crate::game::Game<'_>) -> bool {
    let Some(player) = game.native_player() else {
        return false;
    };
    let px = player.x.floor() as i32;
    let pz = player.z.floor() as i32;
    let chunk = [px >> 4, pz >> 4];
    let Ok(chunks) = game.native_client_chunks(chunk, chunk) else {
        return false;
    };
    if !chunks.loaded([px, pz]) {
        return false;
    }
    let height = chunks.height();
    let min_y = height.start;
    let max_y = height.end - 1;
    if min_y > max_y {
        return false;
    }
    let air = chunks.block([px, height.end, pz]);
    let top = (chunks.section_top([px, pz]) - 1).clamp(min_y, max_y);
    let mut wy = top;
    while wy >= min_y {
        let block = chunks.block([px, wy, pz]);
        if block != air {
            if let Some((id, _)) = game.native_block_map_color(block) {
                // Foliage/plants (id 7) are not a cave roof over the player.
                if id != 0 && id != 7 {
                    let surface_y = (wy + 1) as f64;
                    return player.y + 3.0 < surface_y;
                }
            }
        }
        wy -= 1;
    }
    false
}

fn surface_y_at(game: &crate::game::Game<'_>, bx: i32, bz: i32) -> Option<f64> {
    let chunk = [bx >> 4, bz >> 4];
    let chunks = game.native_client_chunks(chunk, chunk).ok()?;
    if !chunks.loaded([bx, bz]) {
        return None;
    }
    let height = chunks.height();
    let min_y = height.start;
    let max_y = height.end - 1;
    if min_y > max_y {
        return None;
    }
    let air = chunks.block([bx, height.end, bz]);
    let top = (chunks.section_top([bx, bz]) - 1).clamp(min_y, max_y);
    let mut fallback = None;
    let mut wy = top;
    while wy >= min_y {
        let block = chunks.block([bx, wy, bz]);
        if block != air {
            if fallback.is_none() {
                fallback = Some(wy);
            }
            if let Some((id, _)) = game.native_block_map_color(block) {
                if id != 0 {
                    return Some((wy + 1) as f64);
                }
            }
        }
        wy -= 1;
    }
    fallback.map(|y| (y + 1) as f64)
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_u32(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let end = pos.checked_add(4)?;
    let slice = bytes.get(*pos..end)?;
    let value = u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
    *pos = end;
    Some(value)
}

fn read_i32(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    read_u32(bytes, pos).map(|value| value as i32)
}

fn read_i16(bytes: &[u8], pos: &mut usize) -> Option<i16> {
    let end = pos.checked_add(2)?;
    let slice = bytes.get(*pos..end)?;
    let value = i16::from_le_bytes([slice[0], slice[1]]);
    *pos = end;
    Some(value)
}

fn read_f64(bytes: &[u8], pos: &mut usize) -> Option<f64> {
    let end = pos.checked_add(8)?;
    let slice = bytes.get(*pos..end)?;
    let value = f64::from_le_bytes(slice.try_into().ok()?);
    *pos = end;
    Some(value)
}

fn read_string(bytes: &[u8], pos: &mut usize, max_len: usize) -> Option<String> {
    let len = read_u32(bytes, pos)? as usize;
    if len > max_len {
        return None;
    }
    let end = pos.checked_add(len)?;
    let slice = bytes.get(*pos..end)?;
    *pos = end;
    String::from_utf8(slice.to_vec()).ok()
}

fn save_marks_file(path: &Path, marks: &[MapMark]) -> bool {
    let mut out = Vec::new();
    out.extend_from_slice(MARKS_FILE_MAGIC);
    push_u32(&mut out, marks.len() as u32);
    for mark in marks {
        out.extend_from_slice(&mark.x.to_le_bytes());
        out.extend_from_slice(&mark.z.to_le_bytes());
        match mark.surface_y {
            Some(y) => {
                out.push(1);
                out.extend_from_slice(&y.to_le_bytes());
            }
            None => out.push(0),
        }
        push_u32(&mut out, mark.color);
        let dimension = mark.dimension.as_bytes();
        push_u32(&mut out, dimension.len() as u32);
        out.extend_from_slice(dimension);
        let name = mark.name.as_bytes();
        push_u32(&mut out, name.len() as u32);
        out.extend_from_slice(name);
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    fs::write(path, &out).is_ok()
}

fn load_marks_file(path: &Path) -> Vec<MapMark> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    parse_marks_file(&bytes).unwrap_or_default()
}

fn parse_marks_file(bytes: &[u8]) -> Option<Vec<MapMark>> {
    if bytes.len() < 12 || &bytes[0..8] != MARKS_FILE_MAGIC {
        return None;
    }
    let mut pos = 8usize;
    let count = read_u32(bytes, &mut pos)?;
    if count > MAX_SAVED_MARKS {
        return None;
    }
    let mut marks = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let x = read_f64(bytes, &mut pos)?;
        let z = read_f64(bytes, &mut pos)?;
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let has_surface = *bytes.get(pos)?;
        pos += 1;
        let surface_y = match has_surface {
            0 => None,
            1 => {
                let y = read_f64(bytes, &mut pos)?;
                if !y.is_finite() {
                    return None;
                }
                Some(y)
            }
            _ => return None,
        };
        let color = read_u32(bytes, &mut pos)?;
        let dimension = read_string(bytes, &mut pos, 256)?;
        let name = read_string(bytes, &mut pos, MARK_NAME_MAX_CHARS * 4)?;
        marks.push(MapMark {
            x,
            z,
            surface_y,
            dimension,
            name,
            color,
        });
    }
    Some(marks)
}

fn flush_marks(st: &mut MinimapState) {
    if !st.marks_dirty {
        return;
    }
    let Some(path) = st.marks_path.clone() else {
        return;
    };
    if save_marks_file(&path, &st.marks) {
        st.marks_dirty = false;
    }
}

fn save_map_cache(path: &Path, dimensions: &HashMap<String, HashMap<[i32; 2], ChunkTile>>) -> bool {
    let total_chunks: usize = dimensions.values().map(HashMap::len).sum();
    let mut out =
        Vec::with_capacity(16 + total_chunks * (8 + CHUNK_PIXELS * 6) + dimensions.len() * 16);
    out.extend_from_slice(MAP_FILE_MAGIC);
    push_u32(&mut out, dimensions.len() as u32);
    for (dimension, chunks) in dimensions {
        let name = dimension.as_bytes();
        push_u32(&mut out, name.len() as u32);
        out.extend_from_slice(name);
        push_u32(&mut out, chunks.len() as u32);
        for (key, tile) in chunks {
            push_i32(&mut out, key[0]);
            push_i32(&mut out, key[1]);
            for &color in &tile.colors {
                push_u32(&mut out, color);
            }
            for &height in &tile.heights {
                out.extend_from_slice(&height.to_le_bytes());
            }
        }
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    fs::write(path, &out).is_ok()
}

fn load_map_cache(path: &Path) -> HashMap<String, HashMap<[i32; 2], ChunkTile>> {
    let Ok(bytes) = fs::read(path) else {
        return HashMap::new();
    };
    parse_map_cache(&bytes).unwrap_or_default()
}

fn parse_map_cache(bytes: &[u8]) -> Option<HashMap<String, HashMap<[i32; 2], ChunkTile>>> {
    if bytes.len() < 12 || &bytes[0..8] != MAP_FILE_MAGIC {
        return None;
    }
    let mut pos = 8usize;
    let dim_count = read_u32(bytes, &mut pos)?;
    if dim_count > 1024 {
        return None;
    }
    let mut dimensions = HashMap::new();
    for _ in 0..dim_count {
        let name_len = read_u32(bytes, &mut pos)? as usize;
        if name_len > 1024 {
            return None;
        }
        let name_end = pos.checked_add(name_len)?;
        let name_bytes = bytes.get(pos..name_end)?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        pos = name_end;
        let chunk_count = read_u32(bytes, &mut pos)?;
        if chunk_count > 2_000_000 {
            return None;
        }
        let mut chunks = HashMap::new();
        for _ in 0..chunk_count {
            let cx = read_i32(bytes, &mut pos)?;
            let cz = read_i32(bytes, &mut pos)?;
            let tile_end = pos.checked_add(CHUNK_PIXELS * 6)?;
            if tile_end > bytes.len() {
                return None;
            }
            let mut tile = ChunkTile::empty();
            for color in &mut tile.colors {
                *color = read_u32(bytes, &mut pos)?;
            }
            for height in &mut tile.heights {
                *height = read_i16(bytes, &mut pos)?;
            }
            chunks.insert([cx, cz], tile);
        }
        dimensions.insert(name, chunks);
    }
    Some(dimensions)
}

fn start_sample_scan(
    game: &crate::game::Game<'_>,
    st: &mut MinimapState,
    px: i32,
    pz: i32,
    dimension: &str,
) -> bool {
    let from = [((px - SAMPLE_RADIUS) >> 4), ((pz - SAMPLE_RADIUS) >> 4)];
    let to = [((px + SAMPLE_RADIUS) >> 4), ((pz + SAMPLE_RADIUS) >> 4)];
    let Ok(snapshot) = game.native_client_chunks(from, to) else {
        st.sample_dimension.clear();
        st.sample_dimension.push_str(dimension);
        return false;
    };
    let old_snapshot = st.sample_snapshot.take();
    let old_dimension = std::mem::take(&mut st.sample_dimension);
    let old_from = st.sample_from;
    let old_to = st.sample_to;
    let mut pending = VecDeque::new();
    if let (Some(old), true) = (old_snapshot, old_dimension == dimension) {
        // Only chunks whose client state changed since the last snapshot need a
        // full 16x16 resample; the snapshot shares chunk allocations with the
        // world, so this diff is just pointer comparisons.
        for coord in game.native_client_chunks_changed(&old) {
            if coord[0] < from[0] || coord[0] > to[0] || coord[1] < from[1] || coord[1] > to[1] {
                continue;
            }
            if snapshot.loaded([coord[0] << 4, coord[1] << 4]) {
                pending.push_back(coord);
            }
        }
        // Moving the sample area can expose loaded chunks outside the old
        // rectangle; queue only that new part.
        for cz in from[1]..=to[1] {
            for cx in from[0]..=to[0] {
                if cx >= old_from[0] && cx <= old_to[0] && cz >= old_from[1] && cz <= old_to[1] {
                    continue;
                }
                if snapshot.loaded([cx << 4, cz << 4]) {
                    pending.push_back([cx, cz]);
                }
            }
        }
    } else {
        for cz in from[1]..=to[1] {
            for cx in from[0]..=to[0] {
                if snapshot.loaded([cx << 4, cz << 4]) {
                    pending.push_back([cx, cz]);
                }
            }
        }
    }
    st.sample_snapshot = Some(snapshot);
    st.sample_dimension.clear();
    st.sample_dimension.push_str(dimension);
    st.sample_from = from;
    st.sample_to = to;
    st.sample_pending = pending;
    true
}

fn sample_chunk(
    game: &crate::game::Game<'_>,
    chunks: &crate::mod_api::NativeClientChunks,
    biomes: Option<&crate::mod_api::NativeClientBiomes>,
    cx: i32,
    cz: i32,
) -> Option<ChunkTile> {
    let base_x = cx << 4;
    let base_z = cz << 4;
    if !chunks.loaded([base_x, base_z]) {
        return None;
    }
    let height = chunks.height();
    let min_y = height.start;
    let max_y = height.end - 1;
    if min_y > max_y {
        return None;
    }
    let air = chunks.block([base_x, height.end, base_z]);
    let mut tile = ChunkTile::empty();
    for lz in 0..16 {
        let wz = base_z + lz as i32;
        for lx in 0..16 {
            let wx = base_x + lx as i32;
            let top = (chunks.section_top([wx, wz]) - 1).clamp(min_y, max_y);
            let mut chosen: Option<(i32, u32)> = None;
            let mut wy = top;
            while wy >= min_y {
                let block = chunks.block([wx, wy, wz]);
                if block != air {
                    if let Some((id, base)) = game.native_block_map_color(block) {
                        if id != 0 {
                            let rgb = if matches!(id, 1 | 7 | 12) {
                                let tint = chunks.biome([wx, wy, wz]).and_then(|biome| {
                                    biomes.map(|table| (biome, table.colors(biome, [wx, wz])))
                                });
                                match (id, tint) {
                                    (1, Some((_, colors))) => colors.grass,
                                    (7, Some((_, colors))) => colors.foliage,
                                    (12, Some((_, colors))) => colors.water,
                                    _ => base,
                                }
                            } else {
                                base
                            };
                            chosen = Some((wy, rgb));
                            break;
                        }
                    }
                }
                wy -= 1;
            }
            if let Some((wy, rgb)) = chosen {
                let idx = lz * 16 + lx;
                tile.colors[idx] = 0xFF00_0000 | (rgb & 0x00FF_FFFF);
                tile.heights[idx] = wy.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
        }
    }
    Some(tile)
}

fn advance_sample_scan(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    if st.sample_pending.is_empty() {
        return;
    }
    let Some(chunks) = st.sample_snapshot.take() else {
        st.sample_pending.clear();
        return;
    };
    let mut pending = std::mem::take(&mut st.sample_pending);
    let dimension = std::mem::take(&mut st.sample_dimension);
    let biomes = game.native_client_biomes();
    let started = Instant::now();
    let mut changed = false;
    {
        let dim_chunks = st.tiles.entry(dimension.clone()).or_default();
        while let Some(coord) = pending.pop_front() {
            if let Some(tile) = sample_chunk(game, &chunks, biomes.as_ref(), coord[0], coord[1]) {
                let same = dim_chunks.get(&coord).map_or(false, |old| *old == tile);
                if !same {
                    dim_chunks.insert(coord, tile);
                    changed = true;
                }
            }
            if started.elapsed() >= SAMPLE_SCAN_BUDGET {
                break;
            }
        }
    }
    if changed {
        st.tiles_changed = true;
        st.cache_dirty = true;
    }
    st.sample_snapshot = Some(chunks);
    st.sample_dimension = dimension;
    st.sample_pending = pending;
}

fn ensure_map(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    let Some(player) = game.native_player() else {
        return;
    };
    let px = player.x.floor() as i32;
    let pz = player.z.floor() as i32;
    let now = Instant::now();
    let sample_due = st.sample_pending.is_empty()
        && (st.sample_dimension != player.dimension
            || match st.last_sample {
                None => true,
                Some(last) => {
                    now.duration_since(last) >= MAP_REBUILD_INTERVAL
                        || (st.last_sample_pos.0 - px).abs() > MAP_REBUILD_DISTANCE
                        || (st.last_sample_pos.1 - pz).abs() > MAP_REBUILD_DISTANCE
                }
            });
    if sample_due {
        start_sample_scan(game, st, px, pz, player.dimension);
        st.last_sample = Some(now);
        st.last_sample_pos = (px, pz);
    }
    // Spread chunk resampling over frames instead of scanning the whole
    // radius in one tick (which caused periodic FPS drops).
    let work_due = st.last_sample_work.map_or(true, |last| {
        now.duration_since(last) >= SAMPLE_SCAN_COOLDOWN
    });
    if !st.sample_pending.is_empty() && work_due {
        st.last_sample_work = Some(now);
        advance_sample_scan(game, st);
    }
    let flush_due = st.last_tile_flush.map_or(true, |last| {
        now.duration_since(last) >= MAP_TILE_FLUSH_INTERVAL
    });
    if st.tiles_changed && (st.map.is_none() || st.sample_pending.is_empty() || flush_due) {
        st.tiles_revision = st.tiles_revision.wrapping_add(1);
        st.tiles_changed = false;
        st.last_tile_flush = Some(now);
    }
    let (target_x_f, target_z_f) = if game.native_mod_screen() == Some(MOD_ID) {
        (player.x + st.pan_x, player.z + st.pan_z)
    } else {
        (player.x, player.z)
    };
    let target_x = target_x_f.floor() as i32;
    let target_z = target_z_f.floor() as i32;
    let need = match &st.map {
        Some(map) => {
            map.dimension.as_str() != player.dimension
                || map.tiles_revision != st.tiles_revision
                || (map.center_x - target_x).abs() > MAP_RECENTER_DISTANCE
                || (map.center_z - target_z).abs() > MAP_RECENTER_DISTANCE
        }
        None => true,
    };
    if !need {
        return;
    }
    let map = build_map(
        target_x,
        target_z,
        player.dimension,
        st.tiles.get(player.dimension),
        st.tiles_revision,
    );
    st.map = Some(map);
    if st.last_tile_flush.is_none() {
        st.last_tile_flush = Some(now);
    }
}

fn ensure_uploaded(game: &mut crate::game::Game<'_>, st: &mut MinimapState) {
    let (version, ok) = match st.map.as_ref() {
        Some(map) if st.uploaded_version != map.version => {
            let ok = game.native_mod_image(MAP_PIXELS as u32, MAP_PIXELS as u32, &map.pixels);
            (map.version, ok)
        }
        _ => return,
    };
    if ok {
        st.uploaded_version = version;
    }
}

fn build_map(
    center_x: i32,
    center_z: i32,
    dimension: &str,
    chunks: Option<&HashMap<[i32; 2], ChunkTile>>,
    tiles_revision: u64,
) -> MapImage {
    let half = (MAP_PIXELS / 2) as i32;
    let origin_x = center_x - half;
    let origin_z = center_z - half;
    let count = MAP_PIXELS * MAP_PIXELS;
    let mut pixels = vec![0u8; count * 4];
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&UNLOADED_RGBA);
    }
    if let Some(chunks) = chunks {
        let cx0 = origin_x.div_euclid(16);
        let cx1 = (origin_x + MAP_PIXELS as i32 - 1).div_euclid(16);
        let cz0 = origin_z.div_euclid(16);
        let cz1 = (origin_z + MAP_PIXELS as i32 - 1).div_euclid(16);
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                let Some(tile) = chunks.get(&[cx, cz]) else {
                    continue;
                };
                let east = chunks.get(&[cx + 1, cz]);
                let south = chunks.get(&[cx, cz + 1]);
                let base_x = cx << 4;
                let base_z = cz << 4;
                for lz in 0..16usize {
                    let pz = base_z + lz as i32 - origin_z;
                    if pz < 0 || pz >= MAP_PIXELS as i32 {
                        continue;
                    }
                    for lx in 0..16usize {
                        let idx = lz * 16 + lx;
                        let color = tile.colors[idx];
                        if color == 0 {
                            continue;
                        }
                        let px = base_x + lx as i32 - origin_x;
                        if px < 0 || px >= MAP_PIXELS as i32 {
                            continue;
                        }
                        let h = tile.heights[idx] as i32;
                        let right = if lx + 1 < 16 {
                            let other = idx + 1;
                            if tile.colors[other] != 0 {
                                tile.heights[other] as i32
                            } else {
                                h
                            }
                        } else if let Some(east) = east {
                            let other = lz * 16;
                            if east.colors[other] != 0 {
                                east.heights[other] as i32
                            } else {
                                h
                            }
                        } else {
                            h
                        };
                        let down = if lz + 1 < 16 {
                            let other = idx + 16;
                            if tile.colors[other] != 0 {
                                tile.heights[other] as i32
                            } else {
                                h
                            }
                        } else if let Some(south) = south {
                            let other = lx;
                            if south.colors[other] != 0 {
                                south.heights[other] as i32
                            } else {
                                h
                            }
                        } else {
                            h
                        };
                        let diff = (h - right) + (h - down);
                        let factor = (1.0_f32 + diff as f32 * 0.03).clamp(0.78, 1.22);
                        let r = ((color >> 16) & 0xFF) as f32;
                        let g = ((color >> 8) & 0xFF) as f32;
                        let b = (color & 0xFF) as f32;
                        let o = (pz as usize * MAP_PIXELS + px as usize) * 4;
                        pixels[o] = (r * factor).round().clamp(0.0, 255.0) as u8;
                        pixels[o + 1] = (g * factor).round().clamp(0.0, 255.0) as u8;
                        pixels[o + 2] = (b * factor).round().clamp(0.0, 255.0) as u8;
                        pixels[o + 3] = 0xFF;
                    }
                }
            }
        }
    }
    MapImage {
        origin_x,
        origin_z,
        center_x,
        center_z,
        dimension: dimension.to_string(),
        pixels,
        version: NEXT_VERSION.fetch_add(1, Ordering::Relaxed),
        tiles_revision,
        cave: false,
        cave_y: 0,
    }
}

fn draw_gui_sprite(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    sprite: &str,
    dst: [f32; 4],
) -> bool {
    let Some([w, h]) = game.native_sprite_size(sprite) else {
        return false;
    };
    game.native_sprite(batch, sprite, [0.0, 0.0, w, h], dst)
}

fn batch_tint(argb: u32) -> u32 {
    let [a, r, g, b] = argb.to_be_bytes();
    u32::from_le_bytes([r, g, b, a])
}

fn button_tint(st: &MinimapState) -> u32 {
    let strength = (st.button_tint_strength / 100.0).clamp(0.0, 1.0);
    if strength <= 0.001 {
        return 0xFFFF_FFFF;
    }
    let saturation = (strength * BUTTON_TINT_MAX_SATURATION).clamp(0.0, 0.95);
    hsv_to_rgb(st.button_hue, saturation, 1.0) | 0xFF00_0000
}

fn apply_tint(color: u32, tint: u32) -> u32 {
    let alpha = (color >> 24) & 0xFF;
    if alpha == 0 || tint == 0xFFFF_FFFF {
        return color;
    }
    let scale = |shift: u32| -> u32 {
        let base = (color >> shift) & 0xFF;
        let factor = (tint >> shift) & 0xFF;
        (base * factor + 127) / 255
    };
    (alpha << 24) | (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

fn icon_action_tint(tint: u32, active: bool, hovered: bool) -> u32 {
    let factor = if hovered || active {
        0xFFFF_FFFF
    } else {
        0xFFD8_D8D8
    };
    apply_tint(tint, factor)
}

fn icon_toggle_tint(tint: u32, active: bool, hovered: bool) -> u32 {
    let factor = match (active, hovered) {
        (true, true) => 0xFFFF_FFFF,
        (true, false) => 0xFFD8_D8D8,
        (false, true) => 0xFFB8_B8B8,
        (false, false) => 0xFF808080,
    };
    apply_tint(tint, factor)
}

fn draw_gui_sprite_tinted_rect(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    sprite: &str,
    rect: [f32; 4],
    tint: u32,
) -> bool {
    draw_gui_sprite_tinted(
        game,
        batch,
        sprite,
        rect[0] + rect[2] * 0.5,
        rect[1] + rect[3] * 0.5,
        rect[2].min(rect[3]),
        batch_tint(tint),
    )
}

fn draw_gui_sprite_rotated(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    sprite: &str,
    cx: f32,
    cy: f32,
    size: f32,
    yaw: f32,
    tint: u32,
) -> bool {
    let Some(s) = game.gui.atlas.sprites.get(sprite).copied() else {
        return false;
    };
    let rad = (yaw as f64).to_radians();
    let dir_x = -rad.sin() as f32;
    let dir_y = rad.cos() as f32;
    // The pointer texture points up (north). Rotate it so its tip points
    // along the entity's facing `(dir_x, dir_y)` in map coordinates.
    let sin_t = dir_x;
    let cos_t = -dir_y;
    let h = size * 0.5;
    let corner = |lx: f32, ly: f32| -> [f32; 2] {
        [cx + lx * cos_t - ly * sin_t, cy + lx * sin_t + ly * cos_t]
    };
    batch.quad(
        [corner(-h, -h), corner(h, -h), corner(h, h), corner(-h, h)],
        [[s.u0, s.v0], [s.u1, s.v0], [s.u1, s.v1], [s.u0, s.v1]],
        tint,
    );
    true
}

fn draw_disc(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    cx: f32,
    cy: f32,
    radius: f32,
    color: u32,
) {
    if radius <= 0.0 {
        return;
    }
    let rows = (radius * 2.0).round().max(4.0) as i32;
    let row_h = radius * 2.0 / rows as f32;
    for row in 0..rows {
        let y = cy - radius + row as f32 * row_h;
        let dy = (y + row_h * 0.5 - cy) / radius;
        let half = (1.0 - dy * dy).max(0.0).sqrt() * radius;
        if half > 0.15 {
            game.native_fill(batch, [cx - half, y, half * 2.0, row_h + 0.2], color);
        }
    }
}

fn draw_circular_sprite(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    sprite: &str,
    src: [f32; 4],
    dst: [f32; 4],
) {
    let [dx, dy, dw, dh] = dst;
    let [sx, sy, sw, sh] = src;
    if dw <= 0.0 || dh <= 0.0 || sw <= 0.0 || sh <= 0.0 {
        return;
    }
    let radius = dw.min(dh) * 0.5;
    let cx = dx + dw * 0.5;
    let cy = dy + dh * 0.5;
    let rows = dh.round().max(4.0) as i32;
    let row_h = dh / rows as f32;
    for row in 0..rows {
        let y = dy + row as f32 * row_h;
        let dy_norm = (y + row_h * 0.5 - cy) / radius;
        let half = (1.0 - dy_norm * dy_norm).max(0.0).sqrt() * radius;
        if half <= 0.15 {
            continue;
        }
        let x = cx - half;
        let w = half * 2.0;
        let src_x = sx + (x - dx) / dw * sw;
        let src_y = sy + (y - dy) / dh * sh;
        let src_w = w / dw * sw;
        let src_h = row_h / dh * sh;
        let _ = game.native_sprite(
            batch,
            sprite,
            [src_x, src_y, src_w, src_h],
            [x, y, w, row_h],
        );
    }
}

fn point_in_map_shape(
    x: f32,
    y: f32,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
    circular: bool,
) -> bool {
    if circular {
        let cx = map_x + map_w * 0.5;
        let cy = map_y + map_h * 0.5;
        let radius = map_w.min(map_h) * 0.5;
        let dx = x - cx;
        let dy = y - cy;
        dx * dx + dy * dy <= radius * radius
    } else {
        x >= map_x && x <= map_x + map_w && y >= map_y && y <= map_y + map_h
    }
}

fn draw_mob_pointer(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    cx: f32,
    cy: f32,
    radius: f32,
    yaw: f32,
    color: u32,
    pointer_scale: f32,
) {
    let size = ((radius * 3.5).max(6.0) * pointer_scale).max(1.0);
    if !draw_gui_sprite_rotated(
        game,
        batch,
        SPRITE_POINTER,
        cx,
        cy,
        size,
        yaw,
        batch_tint(color),
    ) {
        let scale = pointer_scale.max(0.01);
        draw_disc(
            game,
            batch,
            cx,
            cy,
            (radius + 1.2) * scale,
            MOB_OUTLINE_COLOR,
        );
        draw_disc(game, batch, cx, cy, radius * scale, color);
    }
}

fn draw_map_mobs(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
    world_left: f64,
    world_top: f64,
    scale_x: f32,
    scale_y: f32,
    radius: f32,
    circular: bool,
    pointer_scale: f32,
) {
    if !st.show_passive_mobs && !st.show_hostile_mobs {
        return;
    }
    let passive_limit = st.passive_mob_limit.min(MAX_MOB_LIMIT);
    let hostile_limit = st.hostile_mob_limit.min(MAX_MOB_LIMIT);
    let Some(player) = game.native_player() else {
        return;
    };
    // Limits pick the visible mobs nearest to the player, not to the map view
    // center: panning the full map does not favor mobs near the screen center.
    let center_x = player.x;
    let center_z = player.z;
    let mut passive_mobs: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut hostile_mobs: Vec<(f32, f32, f32, f32)> = Vec::new();
    for mob in game.mobs.iter() {
        if mob.removed {
            continue;
        }
        let hostile = mob.hostile();
        if hostile {
            if !st.show_hostile_mobs || hostile_limit == 0 {
                continue;
            }
        } else if !st.show_passive_mobs || passive_limit == 0 {
            continue;
        }
        let mx = map_x + ((mob.position.x - world_left) as f32) * scale_x;
        let my = map_y + ((mob.position.z - world_top) as f32) * scale_y;
        if !point_in_map_shape(mx, my, map_x, map_y, map_w, map_h, circular) {
            continue;
        }
        let yaw = if mob.yaw.is_finite() { mob.yaw } else { 0.0 };
        let dx = mob.position.x - center_x;
        let dz = mob.position.z - center_z;
        let dist2 = dx * dx + dz * dz;
        if hostile {
            hostile_mobs.push((dist2 as f32, mx, my, yaw));
        } else {
            passive_mobs.push((dist2 as f32, mx, my, yaw));
        }
    }
    passive_mobs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, mx, my, yaw) in passive_mobs.into_iter().take(passive_limit) {
        draw_mob_pointer(
            game,
            batch,
            mx,
            my,
            radius,
            yaw,
            MOB_PASSIVE_COLOR,
            pointer_scale,
        );
    }
    hostile_mobs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, mx, my, yaw) in hostile_mobs.into_iter().take(hostile_limit) {
        draw_mob_pointer(
            game,
            batch,
            mx,
            my,
            radius,
            yaw,
            MOB_HOSTILE_COLOR,
            pointer_scale,
        );
    }
}

fn top_toggle_rects(game: &crate::game::Game<'_>, w: f32) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let title_w = game.native_text_width("Карта мира");
    let size = ICON_BUTTON_SIZE;
    let gap = 6.0;
    let total = size * 3.0 + gap * 2.0;
    let y = (FULLMAP_TOP - size) * 0.5;
    let x = (12.0 + title_w + 16.0).min((w - total - 12.0).max(12.0));
    (
        [x, y, size, size],
        [x + size + gap, y, size, size],
        [x + (size + gap) * 2.0, y, size, size],
    )
}

fn draw_mob_toggle(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    rect: [f32; 4],
    sprite: &str,
    active: bool,
    accent: u32,
    cursor: [f32; 2],
    tint: u32,
) {
    let hovered = point_in_rect(cursor, rect);
    let sprite_tint = icon_toggle_tint(tint, active, hovered);
    if !draw_gui_sprite_tinted_rect(game, batch, sprite, rect, sprite_tint) {
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        draw_disc(
            game,
            batch,
            cx,
            cy,
            rect[2] * 0.32,
            apply_tint(if active { accent } else { 0xFF6B747E }, sprite_tint),
        );
    }
}

fn draw_player_marker(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    x: f32,
    y: f32,
    yaw: f32,
    scale: f32,
) {
    let size = 14.0 * scale;
    let yaw = if yaw.is_finite() { yaw } else { 0.0 };
    if draw_gui_sprite_rotated(game, batch, SPRITE_POINTER, x, y, size, yaw, u32::MAX) {
        return;
    }
    let rad = (yaw as f64).to_radians();
    let dir_x = -rad.sin() as f32;
    let dir_y = rad.cos() as f32;
    let r = 3.0 * scale;
    game.native_fill(
        batch,
        [x - r - 1.0, y - r - 1.0, (r + 1.0) * 2.0, (r + 1.0) * 2.0],
        0xCC000000,
    );
    game.native_fill(batch, [x - r, y - r, r * 2.0, r * 2.0], 0xFFFFFFFF);
    game.native_fill(
        batch,
        [x - r * 0.55, y - r * 0.55, r * 1.1, r * 1.1],
        0xFFE53935,
    );
    for (i, step) in [7.0_f32, 11.0, 15.0].into_iter().enumerate() {
        let px = x + dir_x * step * scale;
        let py = y + dir_y * step * scale;
        let size = if i == 2 { 3.0 * scale } else { 2.0 * scale };
        game.native_fill(
            batch,
            [
                px - size * 0.5 - 1.0,
                py - size * 0.5 - 1.0,
                size + 2.0,
                size + 2.0,
            ],
            0xAA000000,
        );
        game.native_fill(
            batch,
            [px - size * 0.5, py - size * 0.5, size, size],
            0xFFFFEB3B,
        );
    }
}

fn draw_gui_sprite_tinted(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    sprite: &str,
    cx: f32,
    cy: f32,
    size: f32,
    tint: u32,
) -> bool {
    let Some(s) = game.gui.atlas.sprites.get(sprite).copied() else {
        return false;
    };
    let h = size * 0.5;
    batch.quad(
        [
            [cx - h, cy - h],
            [cx + h, cy - h],
            [cx + h, cy + h],
            [cx - h, cy + h],
        ],
        [[s.u0, s.v0], [s.u1, s.v0], [s.u1, s.v1], [s.u0, s.v1]],
        tint,
    );
    true
}

fn draw_mark_icon(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    x: f32,
    y: f32,
    scale: f32,
    color: u32,
) -> f32 {
    let size = (12.0 / 1.3) * scale;
    if draw_gui_sprite_tinted(game, batch, SPRITE_MARKER, x, y, size, batch_tint(color)) {
        return size;
    }
    let r = (4.0 / 1.3) * scale;
    let outline = 1.5 / 1.3 * scale;
    game.native_fill(
        batch,
        [
            x - r - outline,
            y - r - outline,
            (r + outline) * 2.0,
            (r + outline) * 2.0,
        ],
        0xCC000000,
    );
    game.native_fill(batch, [x - r, y - r, r * 2.0, r * 2.0], color);
    game.native_fill(
        batch,
        [x - r * 0.4, y - r * 0.4, r * 0.8, r * 0.8],
        0xFFFFFFFF,
    );
    size
}

fn fit_text(game: &crate::game::Game<'_>, text: &str, max_w: f32) -> String {
    if max_w <= 0.0 || text.is_empty() {
        return String::new();
    }
    if game.native_text_width(text) <= max_w {
        return text.to_string();
    }
    if game.native_text_width("…") > max_w {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push('…');
        if game.native_text_width(&candidate) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn draw_map_mark(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    x: f32,
    y: f32,
    scale: f32,
    color: u32,
    name: &str,
    max_label_w: f32,
    label_bounds: (f32, f32),
) -> f32 {
    let size = draw_mark_icon(game, batch, x, y, scale, color);
    if name.is_empty() || max_label_w <= 0.0 {
        return size;
    }
    let text = fit_text(game, name, max_label_w);
    if text.is_empty() {
        return size;
    }
    let tw = game.native_text_width(&text);
    let (min_x, max_x) = label_bounds;
    let mut tx = x - tw * 0.5;
    if tx < min_x {
        tx = min_x;
    }
    if tx + tw > max_x {
        tx = (max_x - tw).max(min_x);
    }
    let ty = y - size * 0.5 - 11.0;
    game.native_text(batch, &text, [tx, ty], color | 0xFF00_0000, true);
    size
}

fn draw_chunk_grid(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
    world_left: f32,
    world_top: f32,
    view_w: f32,
    view_h: f32,
    color: u32,
    circular: bool,
) {
    if view_w <= 0.0 || view_h <= 0.0 || map_w <= 0.0 || map_h <= 0.0 {
        return;
    }
    let world_right = world_left + view_w;
    let world_bottom = world_top + view_h;
    let scale_x = map_w / view_w;
    let scale_y = map_h / view_h;
    let thickness = if map_w.min(map_h) >= 320.0 { 2.0 } else { 1.0 };
    let center_x = map_x + map_w * 0.5;
    let center_y = map_y + map_h * 0.5;
    let radius = map_w.min(map_h) * 0.5;

    let mut chunk_x = (world_left / 16.0).floor() as i32 * 16;
    while (chunk_x as f32) <= world_right {
        let gx = map_x + (chunk_x as f32 - world_left) * scale_x;
        if gx >= map_x && gx < map_x + map_w {
            if circular {
                let dx = gx + thickness * 0.5 - center_x;
                if dx.abs() < radius {
                    let half = (radius * radius - dx * dx).sqrt();
                    let y0 = (center_y - half).max(map_y);
                    let y1 = (center_y + half).min(map_y + map_h);
                    if y1 > y0 {
                        game.native_fill(batch, [gx, y0, thickness, y1 - y0], color);
                    }
                }
            } else {
                game.native_fill(batch, [gx, map_y, thickness, map_h], color);
            }
        }
        chunk_x += 16;
    }

    let mut chunk_z = (world_top / 16.0).floor() as i32 * 16;
    while (chunk_z as f32) <= world_bottom {
        let gz = map_y + (chunk_z as f32 - world_top) * scale_y;
        if gz >= map_y && gz < map_y + map_h {
            if circular {
                let dy = gz + thickness * 0.5 - center_y;
                if dy.abs() < radius {
                    let half = (radius * radius - dy * dy).sqrt();
                    let x0 = (center_x - half).max(map_x);
                    let x1 = (center_x + half).min(map_x + map_w);
                    if x1 > x0 {
                        game.native_fill(batch, [x0, gz, x1 - x0, thickness], color);
                    }
                }
            } else {
                game.native_fill(batch, [map_x, gz, map_w, thickness], color);
            }
        }
        chunk_z += 16;
    }
}

fn clamp_view_blocks(view: f32) -> f32 {
    if view.is_finite() {
        view.clamp(MIN_VIEW_BLOCKS, MAX_VIEW_BLOCKS)
    } else {
        DEFAULT_VIEW_BLOCKS
    }
}

fn apply_zoom_steps(view: &mut f32, steps: f32) {
    if !steps.is_finite() || steps == 0.0 {
        return;
    }
    let factor = ZOOM_WHEEL_FACTOR.powf(-steps.clamp(-12.0, 12.0));
    *view = clamp_view_blocks(*view * factor);
}

fn view_to_slider_frac(view: f32) -> f32 {
    let view = clamp_view_blocks(view);
    let log_min = MIN_VIEW_BLOCKS.ln();
    let log_max = MAX_VIEW_BLOCKS.ln();
    ((view.ln() - log_min) / (log_max - log_min)).clamp(0.0, 1.0)
}

fn slider_frac_to_view(frac: f32) -> f32 {
    let t = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let log_min = MIN_VIEW_BLOCKS.ln();
    let log_max = MAX_VIEW_BLOCKS.ln();
    (log_min + t * (log_max - log_min)).exp()
}

fn zoom_slider_geometry(map_y: f32, map_h: f32) -> (f32, f32) {
    let top = map_y + ZOOM_SLIDER_PAD;
    let bottom = (map_y + map_h - ZOOM_SLIDER_PAD).max(top + 1.0);
    (top, bottom)
}

fn zoom_slider_hit(mouse: [f32; 2], h: f32) -> bool {
    let map_y = FULLMAP_TOP;
    let map_h = (h - FULLMAP_TOP - FULLMAP_BOTTOM).max(1.0);
    mouse[0] >= ZOOM_SLIDER_CX - 12.0
        && mouse[0] <= ZOOM_SLIDER_CX + 12.0
        && mouse[1] >= map_y + 4.0
        && mouse[1] <= map_y + map_h - 4.0
}

fn zoom_slider_view(mouse_y: f32, map_y: f32, map_h: f32) -> f32 {
    let (top, bottom) = zoom_slider_geometry(map_y, map_h);
    let t = ((mouse_y - top) / (bottom - top).max(0.001)).clamp(0.0, 1.0);
    slider_frac_to_view(t)
}

fn draw_zoom_slider(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_y: f32,
    map_h: f32,
) {
    let (top, bottom) = zoom_slider_geometry(map_y, map_h);
    let strip_top = map_y + 4.0;
    let strip_h = (map_h - 8.0).max(16.0);
    game.native_fill(
        batch,
        [ZOOM_SLIDER_CX - 12.0, strip_top, 24.0, strip_h],
        0x66101820,
    );
    game.native_fill(
        batch,
        [ZOOM_SLIDER_CX - 2.0, top, 4.0, bottom - top],
        0xCC3A4A5C,
    );
    let frac = view_to_slider_frac(st.view_blocks);
    let knob_y = top + (bottom - top) * frac;
    if knob_y > top {
        game.native_fill(
            batch,
            [ZOOM_SLIDER_CX - 2.0, top, 4.0, knob_y - top],
            0xFF5DA9E9,
        );
    }
    draw_disc(game, batch, ZOOM_SLIDER_CX, knob_y, 7.5, 0xDD000000);
    draw_disc(game, batch, ZOOM_SLIDER_CX, knob_y, 5.5, 0xFFE8EEF5);
    game.native_text(
        batch,
        "+",
        [ZOOM_SLIDER_CX - 3.0, map_y + 7.0],
        0xFFB8C7D9,
        true,
    );
    game.native_text(
        batch,
        "-",
        [ZOOM_SLIDER_CX - 2.0, bottom + 8.0],
        0xFFB8C7D9,
        true,
    );
}

fn fullmap_view(view: f32, map_w: f32, map_h: f32) -> (f32, f32) {
    let mut view_w = view;
    let mut view_h = view * (map_h / map_w.max(1.0));
    if view_h > MAX_VIEW_BLOCKS {
        let k = MAX_VIEW_BLOCKS / view_h;
        view_h *= k;
        view_w *= k;
    }
    (view_w, view_h)
}

fn hud_map_origin(st: &MinimapState, batch: &HudBatch) -> [f32; 2] {
    let size = HUD_SIZE;
    let margin = 8.0;
    let x = match st.minimap_position {
        MinimapPosition::TopLeft | MinimapPosition::BottomLeft => margin,
        MinimapPosition::TopRight => batch.width - size - margin,
    };
    let y = match st.minimap_position {
        MinimapPosition::TopLeft | MinimapPosition::TopRight => margin,
        MinimapPosition::BottomLeft => (batch.height - size - 22.0).max(margin),
    };
    [x, y]
}

fn draw_hud_map(game: &crate::game::Game<'_>, batch: &mut HudBatch, st: &MinimapState) {
    let Some(map) = st.map.as_ref() else {
        return;
    };
    let Some(player) = game.native_player() else {
        return;
    };
    if batch.width < 140.0 || batch.height < 110.0 {
        return;
    }
    let size = HUD_SIZE;
    let [x, y] = hud_map_origin(st, batch);
    let circular = st.minimap_shape == MinimapShape::Round;

    if circular {
        let cx = x + size * 0.5;
        let cy = y + size * 0.5;
        draw_disc(game, batch, cx, cy, size * 0.5 + 2.0, 0xE6000000);
        draw_disc(game, batch, cx, cy, size * 0.5 + 1.0, 0xFF8FA3B8);
        draw_disc(game, batch, cx, cy, size * 0.5, 0xFF101820);
    } else {
        game.native_fill(
            batch,
            [x - 2.0, y - 2.0, size + 4.0, size + 4.0],
            0xE6000000,
        );
        game.native_fill(
            batch,
            [x - 1.0, y - 1.0, size + 2.0, size + 2.0],
            0xFF8FA3B8,
        );
        game.native_fill(batch, [x, y, size, size], 0xFF101820);
    }

    let view = size;
    let max_src = (MAP_PIXELS as f32 - view).max(0.0);
    let pimg_x = (player.x - map.origin_x as f64) as f32;
    let pimg_z = (player.z - map.origin_z as f64) as f32;
    let sx = (pimg_x - view * 0.5).clamp(0.0, max_src);
    let sy = (pimg_z - view * 0.5).clamp(0.0, max_src);
    if circular {
        draw_circular_sprite(
            game,
            batch,
            MOD_IMAGE_SPRITE,
            [sx, sy, view, view],
            [x, y, size, size],
        );
    } else {
        let _ = game.native_sprite(
            batch,
            MOD_IMAGE_SPRITE,
            [sx, sy, view, view],
            [x, y, size, size],
        );
    }
    draw_chunk_grid(
        game,
        batch,
        x,
        y,
        size,
        size,
        map.origin_x as f32 + sx,
        map.origin_z as f32 + sy,
        view,
        view,
        0x66FFFFFF,
        circular,
    );
    let world_left_hud = map.origin_x as f64 + sx as f64;
    let world_top_hud = map.origin_z as f64 + sy as f64;
    draw_map_mobs(
        game,
        batch,
        st,
        x,
        y,
        size,
        size,
        world_left_hud,
        world_top_hud,
        size / view,
        size / view,
        3.0,
        circular,
        0.5,
    );
    for mark in st
        .marks
        .iter()
        .filter(|mark| mark.dimension == player.dimension)
    {
        let mx = x + ((mark.x - world_left_hud) as f32) * (size / view);
        let my = y + ((mark.z - world_top_hud) as f32) * (size / view);
        if point_in_map_shape(mx, my, x, y, size, size, circular) {
            draw_map_mark(
                game,
                batch,
                mx,
                my,
                0.7,
                mark.color,
                &mark.name,
                size - 4.0,
                (x + 2.0, x + size - 2.0),
            );
        }
    }
    let marker_x = x + (pimg_x - sx).clamp(0.0, view) * (size / view);
    let marker_y = y + (pimg_z - sy).clamp(0.0, view) * (size / view);
    draw_player_marker(game, batch, marker_x, marker_y, player.yaw, 0.45);

    if circular {
        let n_width = game.native_text_width("N");
        game.native_text(
            batch,
            "N",
            [x + (size - n_width) * 0.5, y + 2.0],
            0xFFFFFFFF,
            true,
        );
    } else {
        game.native_text(batch, "N", [x + 3.0, y + 3.0], 0xFFFFFFFF, true);
    }
    let coords = format!("{}  {}", player.x.floor() as i32, player.z.floor() as i32);
    let text_width = game.native_text_width(&coords);
    game.native_text(
        batch,
        &coords,
        [x + size - text_width, y + size + 5.0],
        0xFFFFFFFF,
        true,
    );
}

fn marks_button_rect(h: f32) -> [f32; 4] {
    let y = h - BOTTOM_BAR_HEIGHT + (BOTTOM_BAR_HEIGHT - ICON_BUTTON_SIZE) * 0.5;
    [12.0, y, ICON_BUTTON_SIZE, ICON_BUTTON_SIZE]
}

fn settings_button_rect(h: f32) -> [f32; 4] {
    let marks = marks_button_rect(h);
    [
        marks[0] + marks[2] + 6.0,
        marks[1],
        ICON_BUTTON_SIZE,
        ICON_BUTTON_SIZE,
    ]
}

fn customize_button_rect(h: f32) -> [f32; 4] {
    let settings = settings_button_rect(h);
    [
        settings[0] + settings[2] + 6.0,
        settings[1],
        ICON_BUTTON_SIZE,
        ICON_BUTTON_SIZE,
    ]
}

fn settings_input_rect(panel_x: f32, panel_y: f32, panel_w: f32, row: usize) -> [f32; 4] {
    [
        panel_x + panel_w - 86.0,
        panel_y + 36.0 + row as f32 * 34.0,
        72.0,
        24.0,
    ]
}

fn settings_position_button_rects(panel_x: f32, panel_y: f32, panel_w: f32) -> [[f32; 4]; 3] {
    let inner_x = panel_x + 14.0;
    let inner_w = (panel_w - 28.0).max(1.0);
    let gap = 6.0;
    let button_w = ((inner_w - gap * 2.0) / 3.0).max(1.0);
    let y = panel_y + 174.0;
    [
        [inner_x, y, button_w, 22.0],
        [inner_x + button_w + gap, y, button_w, 22.0],
        [inner_x + (button_w + gap) * 2.0, y, button_w, 22.0],
    ]
}

fn settings_shape_button_rects(panel_x: f32, panel_y: f32, panel_w: f32) -> [[f32; 4]; 2] {
    let inner_x = panel_x + 14.0;
    let inner_w = (panel_w - 28.0).max(1.0);
    let gap = 6.0;
    let button_w = ((inner_w - gap) / 2.0).max(1.0);
    let y = panel_y + 220.0;
    [
        [inner_x, y, button_w, 22.0],
        [inner_x + button_w + gap, y, button_w, 22.0],
    ]
}

fn settings_panel_rect(map_x: f32, map_y: f32, map_w: f32, map_h: f32) -> [f32; 4] {
    let panel_w = (map_w * 0.5)
        .clamp(360.0, 520.0)
        .min((map_w - 24.0).max(160.0));
    let panel_h = (map_h * 0.78)
        .clamp(270.0, 290.0)
        .min((map_h - 24.0).max(160.0));
    let px = map_x + (map_w - panel_w) * 0.5;
    let py = map_y + (map_h - panel_h) * 0.5;
    [px, py, panel_w, panel_h]
}

fn marks_panel_rect(map_x: f32, map_y: f32, map_w: f32, map_h: f32) -> [f32; 4] {
    let panel_w = (map_w * 0.5)
        .clamp(360.0, 520.0)
        .min((map_w - 24.0).max(160.0));
    let panel_h = (map_h * 0.62)
        .clamp(170.0, 320.0)
        .min((map_h - 24.0).max(110.0));
    let px = map_x + (map_w - panel_w) * 0.5;
    let py = map_y + (map_h - panel_h) * 0.5;
    [px, py, panel_w, panel_h]
}

fn customize_panel_rect(map_x: f32, map_y: f32, map_w: f32, map_h: f32) -> [f32; 4] {
    let panel_w = (map_w * 0.5)
        .clamp(360.0, 520.0)
        .min((map_w - 24.0).max(160.0));
    let panel_h = 192.0_f32.min((map_h - 24.0).max(140.0));
    let px = map_x + (map_w - panel_w) * 0.5;
    let py = map_y + (map_h - panel_h) * 0.5;
    [px, py, panel_w, panel_h]
}

fn customize_slider_track(panel: [f32; 4], row: usize) -> [f32; 4] {
    [
        panel[0] + 20.0,
        panel[1] + 62.0 + row as f32 * 56.0,
        (panel[2] - 40.0).max(1.0),
        10.0,
    ]
}

fn set_customize_slider(st: &mut MinimapState, row: usize, mx: f32, track: [f32; 4]) {
    let frac = ((mx - track[0]) / track[2].max(1.0)).clamp(0.0, 1.0);
    if row == 0 {
        st.button_hue = frac * CUSTOMIZE_HUE_MAX;
        if st.button_tint_strength <= 0.001 {
            st.button_tint_strength = CUSTOMIZE_SATURATION_STEP;
        }
    } else {
        st.button_tint_strength = frac * 100.0;
    }
    st.settings_dirty = true;
}

fn marks_max_rows(panel_h: f32) -> usize {
    ((panel_h - 42.0) / 24.0).floor().max(1.0) as usize
}

fn marks_row_y(panel_y: f32, row: usize) -> f32 {
    panel_y + 32.0 + row as f32 * 24.0
}

fn marks_row_button_rects(
    game: &crate::game::Game<'_>,
    panel_x: f32,
    panel_w: f32,
    row_y: f32,
) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let find_w = (game.native_text_width(MARK_FIND_LABEL) + 14.0).max(46.0);
    let teleport_w = (game.native_text_width(MARK_TELEPORT_LABEL) + 14.0).max(62.0);
    let delete_w = (game.native_text_width(MARK_DELETE_LABEL) + 14.0).max(54.0);
    let button_h = 16.0;
    let button_y = row_y + (24.0 - button_h) * 0.5;
    let delete_x = panel_x + panel_w - 10.0 - delete_w;
    let teleport_x = delete_x - 5.0 - teleport_w;
    let find_x = teleport_x - 5.0 - find_w;
    (
        [find_x, button_y, find_w, button_h],
        [teleport_x, button_y, teleport_w, button_h],
        [delete_x, button_y, delete_w, button_h],
    )
}

fn point_in_rect(point: [f32; 2], rect: [f32; 4]) -> bool {
    point[0] >= rect[0]
        && point[0] <= rect[0] + rect[2]
        && point[1] >= rect[1]
        && point[1] <= rect[1] + rect[3]
}

fn draw_small_button(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    rect: [f32; 4],
    label: &str,
    cursor: [f32; 2],
    hover_color: u32,
    enabled: bool,
    tint: u32,
) {
    let hovered = point_in_rect(cursor, rect);
    game.native_fill(
        batch,
        [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0],
        0xCC000000,
    );
    let fill = if !enabled {
        if hovered { 0xFF3A3A3A } else { 0xFF2A2A2A }
    } else if hovered {
        hover_color
    } else {
        0xFF303842
    };
    game.native_fill(batch, rect, apply_tint(fill, tint));
    let tw = game.native_text_width(label);
    game.native_text(
        batch,
        label,
        [
            rect[0] + (rect[2] - tw) * 0.5,
            rect[1] + (rect[3] - 8.0) * 0.5,
        ],
        if enabled { 0xFFFFFFFF } else { 0xFF8C8C8C },
        false,
    );
}

fn draw_marks_panel(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
    dimension: &str,
) {
    let [px, py, panel_w, panel_h] = marks_panel_rect(map_x, map_y, map_w, map_h);

    game.native_fill(batch, [px + 4.0, py + 4.0, panel_w, panel_h], 0x66000000);
    game.native_fill(batch, [px, py, panel_w, panel_h], 0xB88FA3B8);
    game.native_fill(
        batch,
        [px + 1.0, py + 1.0, panel_w - 2.0, panel_h - 2.0],
        0xB0000000,
    );
    game.native_fill(batch, [px + 1.0, py + 1.0, panel_w - 2.0, 24.0], 0xCC1B2838);
    game.native_fill(batch, [px + 1.0, py + 25.0, panel_w - 2.0, 1.0], 0xCC3A4A5C);

    game.native_text(
        batch,
        MARKS_BUTTON_LABEL,
        [px + 12.0, py + 9.0],
        0xFFFFFFFF,
        true,
    );
    let count_text = format!(
        "{}",
        st.marks
            .iter()
            .filter(|mark| mark.dimension == dimension)
            .count()
    );
    let count_w = game.native_text_width(&count_text);
    game.native_text(
        batch,
        &count_text,
        [px + panel_w - count_w - 12.0, py + 9.0],
        0xFFB8C7D9,
        false,
    );

    let max_rows = marks_max_rows(panel_h);
    let marks: Vec<&MapMark> = st
        .marks
        .iter()
        .filter(|mark| mark.dimension == dimension)
        .collect();
    if marks.is_empty() {
        let text = "Меток пока нет";
        let tw = game.native_text_width(text);
        game.native_text(
            batch,
            text,
            [
                px + (panel_w - tw) * 0.5,
                py + 25.0 + (panel_h - 25.0 - 8.0) * 0.5,
            ],
            0xFFB0BEC5,
            false,
        );
        return;
    }

    let cursor = game.native_cursor();
    let tint = button_tint(st);
    let teleport_enabled = can_use_commands(game);
    let mut disabled_tooltip: Option<[f32; 4]> = None;
    for (i, mark) in marks.iter().take(max_rows).enumerate() {
        let row_y = marks_row_y(py, i);
        if i % 2 == 1 {
            game.native_fill(batch, [px + 6.0, row_y, panel_w - 12.0, 22.0], 0x18FFFFFF);
        }
        draw_mark_icon(game, batch, px + 18.0, row_y + 12.0, 0.65, mark.color);
        let (find_rect, teleport_rect, delete_rect) =
            marks_row_button_rects(game, px, panel_w, row_y);
        let label = format!(
            "{}  ({}, {})",
            mark.name,
            mark.x.round() as i64,
            mark.z.round() as i64
        );
        let label_w = (find_rect[0] - 6.0 - (px + 32.0)).max(0.0);
        let label = fit_text(game, &label, label_w);
        game.native_text(batch, &label, [px + 32.0, row_y + 8.0], 0xFFE8EEF5, false);
        draw_small_button(
            game,
            batch,
            find_rect,
            MARK_FIND_LABEL,
            cursor,
            0xFF2D5A8C,
            true,
            tint,
        );
        draw_small_button(
            game,
            batch,
            teleport_rect,
            MARK_TELEPORT_LABEL,
            cursor,
            0xFF2D6A4A,
            teleport_enabled,
            tint,
        );
        if !teleport_enabled && point_in_rect(cursor, teleport_rect) {
            disabled_tooltip = Some(teleport_rect);
        }
        draw_small_button(
            game,
            batch,
            delete_rect,
            MARK_DELETE_LABEL,
            cursor,
            0xFF8C2D2D,
            true,
            tint,
        );
    }
    if let Some(anchor) = disabled_tooltip {
        let tw = game.native_text_width(CHEATS_DISABLED_TOOLTIP);
        let tip_w = tw + 12.0;
        let tip_h = 18.0;
        let tx = (anchor[0] + (anchor[2] - tip_w) * 0.5)
            .max(px + 4.0)
            .min(px + panel_w - tip_w - 4.0);
        let ty = if anchor[1] - tip_h - 5.0 >= py + 28.0 {
            anchor[1] - tip_h - 5.0
        } else {
            anchor[1] + anchor[3] + 5.0
        };
        game.native_fill(batch, [tx + 2.0, ty + 2.0, tip_w, tip_h], 0x66000000);
        game.native_fill(
            batch,
            [tx - 1.0, ty - 1.0, tip_w + 2.0, tip_h + 2.0],
            0xFF8FA3B8,
        );
        game.native_fill(batch, [tx, ty, tip_w, tip_h], 0xF01A1F26);
        game.native_text(
            batch,
            CHEATS_DISABLED_TOOLTIP,
            [tx + 6.0, ty + (tip_h - 8.0) * 0.5],
            0xFFE8EEF5,
            false,
        );
    }
    if marks.len() > max_rows {
        let text = format!("... ещё {}", marks.len() - max_rows);
        game.native_text(
            batch,
            &text,
            [px + 12.0, py + panel_h - 16.0],
            0xFFB0BEC5,
            false,
        );
    }
}

fn draw_settings_toggle(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    rect: [f32; 4],
    label: &str,
    cursor: [f32; 2],
    active: bool,
    tint: u32,
) {
    let hovered = point_in_rect(cursor, rect);
    let border = if active {
        0xFF5DA9E9
    } else if hovered {
        0xFF718096
    } else {
        0xFF3E4A57
    };
    game.native_fill(
        batch,
        [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0],
        apply_tint(border, tint),
    );
    let fill = if active {
        0xFF2D5A8C
    } else if hovered {
        0xFF26303C
    } else {
        0xFF1A212A
    };
    game.native_fill(batch, rect, apply_tint(fill, tint));
    let tw = game.native_text_width(label);
    game.native_text(
        batch,
        label,
        [
            rect[0] + (rect[2] - tw) * 0.5,
            rect[1] + (rect[3] - 8.0) * 0.5,
        ],
        if active { 0xFFFFFFFF } else { 0xFFD0D8E0 },
        false,
    );
}

fn draw_settings_panel(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
) {
    let [px, py, panel_w, panel_h] = settings_panel_rect(map_x, map_y, map_w, map_h);

    game.native_fill(batch, [px + 4.0, py + 4.0, panel_w, panel_h], 0x66000000);
    game.native_fill(batch, [px, py, panel_w, panel_h], 0xB88FA3B8);
    game.native_fill(
        batch,
        [px + 1.0, py + 1.0, panel_w - 2.0, panel_h - 2.0],
        0xB0000000,
    );
    game.native_fill(batch, [px + 1.0, py + 1.0, panel_w - 2.0, 24.0], 0xCC1B2838);
    game.native_fill(batch, [px + 1.0, py + 25.0, panel_w - 2.0, 1.0], 0xCC3A4A5C);

    game.native_text(
        batch,
        SETTINGS_LABEL,
        [px + 12.0, py + 9.0],
        0xFFFFFFFF,
        true,
    );
    let range = "0–64";
    let range_w = game.native_text_width(range);
    game.native_text(
        batch,
        range,
        [px + panel_w - range_w - 12.0, py + 9.0],
        0xFFB8C7D9,
        false,
    );

    let cursor = game.native_cursor();
    let tint = button_tint(st);
    let rows: [(&str, &String, bool); 2] = [
        (SETTINGS_PASSIVE_MOBS_LABEL, &st.passive_mob_input, false),
        (SETTINGS_HOSTILE_MOBS_LABEL, &st.hostile_mob_input, true),
    ];
    for (row, (label, text, is_hostile)) in rows.into_iter().enumerate() {
        let input = settings_input_rect(px, py, panel_w, row);
        let focused = st.settings_focus_hostile == is_hostile;
        let hovered = point_in_rect(cursor, input);
        game.native_text(batch, label, [px + 14.0, input[1] + 8.0], 0xFFE8EEF5, false);
        let border = if focused {
            0xFF7FC4F5
        } else if hovered {
            0xFF5DA9E9
        } else {
            0xFF3E4A57
        };
        game.native_fill(
            batch,
            [
                input[0] - 1.0,
                input[1] - 1.0,
                input[2] + 2.0,
                input[3] + 2.0,
            ],
            border,
        );
        game.native_fill(batch, input, 0xFF0E1720);
        let text_w = game.native_text_width(text);
        game.native_text(
            batch,
            text,
            [
                input[0] + (input[2] - text_w) * 0.5,
                input[1] + (input[3] - 8.0) * 0.5,
            ],
            0xFFFFFFFF,
            false,
        );
        if focused {
            game.native_fill(
                batch,
                [
                    input[0] + (input[2] + text_w) * 0.5 + 2.0,
                    input[1] + 6.0,
                    1.0,
                    input[3] - 12.0,
                ],
                0xFFE8EEF5,
            );
        }
    }

    game.native_text(
        batch,
        SETTINGS_HINT_1,
        [px + 14.0, py + 104.0],
        0xFFB0BEC5,
        false,
    );
    game.native_text(
        batch,
        SETTINGS_HINT_2,
        [px + 14.0, py + 118.0],
        0xFFB0BEC5,
        false,
    );

    game.native_fill(
        batch,
        [px + 12.0, py + 134.0, panel_w - 24.0, 1.0],
        0xCC3A4A5C,
    );
    game.native_text(
        batch,
        SETTINGS_MINIMAP_HEADING,
        [px + 14.0, py + 142.0],
        0xFFFFFFFF,
        true,
    );
    game.native_text(
        batch,
        SETTINGS_POSITION_LABEL,
        [px + 14.0, py + 162.0],
        0xFFB8C7D9,
        false,
    );
    let pos_rects = settings_position_button_rects(px, py, panel_w);
    let positions = [
        (MinimapPosition::TopLeft, MINIMAP_POS_TL_LABEL),
        (MinimapPosition::TopRight, MINIMAP_POS_TR_LABEL),
        (MinimapPosition::BottomLeft, MINIMAP_POS_BL_LABEL),
    ];
    for (rect, (position, label)) in pos_rects.into_iter().zip(positions) {
        draw_settings_toggle(
            game,
            batch,
            rect,
            label,
            cursor,
            st.minimap_position == position,
            tint,
        );
    }
    game.native_text(
        batch,
        SETTINGS_SHAPE_LABEL,
        [px + 14.0, py + 208.0],
        0xFFB8C7D9,
        false,
    );
    let shape_rects = settings_shape_button_rects(px, py, panel_w);
    let shapes = [
        (MinimapShape::Round, MINIMAP_SHAPE_ROUND_LABEL),
        (MinimapShape::Square, MINIMAP_SHAPE_SQUARE_LABEL),
    ];
    for (rect, (shape, label)) in shape_rects.into_iter().zip(shapes) {
        draw_settings_toggle(
            game,
            batch,
            rect,
            label,
            cursor,
            st.minimap_shape == shape,
            tint,
        );
    }
}

fn mark_dialog_rect(map_x: f32, map_y: f32, map_w: f32, map_h: f32) -> [f32; 4] {
    let panel_w = (map_w * 0.42)
        .clamp(320.0, 440.0)
        .min((map_w - 24.0).max(200.0));
    let panel_h = 156.0_f32.min((map_h - 24.0).max(120.0));
    let px = map_x + (map_w - panel_w) * 0.5;
    let py = map_y + (map_h - panel_h) * 0.5;
    [px, py, panel_w, panel_h]
}

fn mark_dialog_input_rect(dialog: [f32; 4]) -> [f32; 4] {
    [dialog[0] + 18.0, dialog[1] + 54.0, dialog[2] - 36.0, 26.0]
}

fn mark_dialog_button_rects(dialog: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let button_w = 96.0;
    let button_h = 24.0;
    let gap = 8.0;
    let button_y = dialog[1] + dialog[3] - 36.0;
    let confirm = [
        dialog[0] + dialog[2] - 18.0 - button_w,
        button_y,
        button_w,
        button_h,
    ];
    let cancel = [confirm[0] - gap - button_w, button_y, button_w, button_h];
    (cancel, confirm)
}

fn draw_mark_dialog(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
) {
    let Some(draft) = st.mark_draft.as_ref() else {
        return;
    };
    let [px, py, panel_w, panel_h] = mark_dialog_rect(map_x, map_y, map_w, map_h);
    game.native_fill(batch, [0.0, 0.0, batch.width, batch.height], 0x88000000);
    game.native_fill(batch, [px + 4.0, py + 4.0, panel_w, panel_h], 0x66000000);
    game.native_fill(batch, [px, py, panel_w, panel_h], 0xB88FA3B8);
    game.native_fill(
        batch,
        [px + 1.0, py + 1.0, panel_w - 2.0, panel_h - 2.0],
        0xB0000000,
    );
    game.native_fill(batch, [px + 1.0, py + 1.0, panel_w - 2.0, 24.0], 0xCC1B2838);
    game.native_fill(batch, [px + 1.0, py + 25.0, panel_w - 2.0, 1.0], 0xCC3A4A5C);
    game.native_text(
        batch,
        MARK_DIALOG_TITLE,
        [px + 12.0, py + 9.0],
        0xFFFFFFFF,
        true,
    );

    let input = mark_dialog_input_rect([px, py, panel_w, panel_h]);
    game.native_fill(
        batch,
        [
            input[0] - 1.0,
            input[1] - 1.0,
            input[2] + 2.0,
            input[3] + 2.0,
        ],
        0xFF7FC4F5,
    );
    game.native_fill(batch, input, 0xFF0E1720);
    let text_y = input[1] + (input[3] - 8.0) * 0.5;
    if draft.name.is_empty() {
        game.native_text(
            batch,
            MARK_DIALOG_PLACEHOLDER,
            [input[0] + 8.0, text_y],
            0xFF6F7D8C,
            false,
        );
    } else {
        game.native_text(
            batch,
            &draft.name,
            [input[0] + 8.0, text_y],
            0xFFFFFFFF,
            false,
        );
    }
    let text_w = if draft.name.is_empty() {
        0.0
    } else {
        game.native_text_width(&draft.name)
    };
    let blink = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_millis() / 500) % 2 == 0)
        .unwrap_or(true);
    if blink {
        game.native_fill(
            batch,
            [
                input[0] + 8.0 + text_w + 1.0,
                input[1] + 6.0,
                1.0,
                input[3] - 12.0,
            ],
            0xFFE8EEF5,
        );
    }

    game.native_text(
        batch,
        MARK_DIALOG_HINT,
        [px + 18.0, py + 88.0],
        0xFFB0BEC5,
        false,
    );

    let cursor = game.native_cursor();
    let tint = button_tint(st);
    let (cancel_rect, confirm_rect) = mark_dialog_button_rects([px, py, panel_w, panel_h]);
    draw_small_button(
        game,
        batch,
        cancel_rect,
        MARK_CANCEL_LABEL,
        cursor,
        0xFF8C2D2D,
        true,
        tint,
    );
    draw_small_button(
        game,
        batch,
        confirm_rect,
        MARK_CONFIRM_LABEL,
        cursor,
        0xFF2D6A4A,
        true,
        tint,
    );
}

fn draw_customize_panel(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
    map_x: f32,
    map_y: f32,
    map_w: f32,
    map_h: f32,
) {
    let [px, py, panel_w, panel_h] = customize_panel_rect(map_x, map_y, map_w, map_h);
    let tint = button_tint(st);

    game.native_fill(batch, [px + 4.0, py + 4.0, panel_w, panel_h], 0x66000000);
    game.native_fill(batch, [px, py, panel_w, panel_h], 0xB88FA3B8);
    game.native_fill(
        batch,
        [px + 1.0, py + 1.0, panel_w - 2.0, panel_h - 2.0],
        0xB0000000,
    );
    game.native_fill(batch, [px + 1.0, py + 1.0, panel_w - 2.0, 24.0], 0xCC1B2838);
    game.native_fill(batch, [px + 1.0, py + 25.0, panel_w - 2.0, 1.0], 0xCC3A4A5C);
    game.native_text(
        batch,
        CUSTOMIZE_LABEL,
        [px + 12.0, py + 9.0],
        0xFFFFFFFF,
        true,
    );
    let preview = [px + panel_w - 44.0, py + 5.0, 32.0, 16.0];
    game.native_fill(
        batch,
        [
            preview[0] - 1.0,
            preview[1] - 1.0,
            preview[2] + 2.0,
            preview[3] + 2.0,
        ],
        0xFF8FA3B8,
    );
    game.native_fill(batch, preview, apply_tint(0xFF3A546E, tint));

    let hue_text = format!("{:.0}°", st.button_hue.round());
    let sat_text = format!("{:.0}%", st.button_tint_strength.round());
    let rows: [(&str, &str, f32, bool); 2] = [
        (
            CUSTOMIZE_HUE_LABEL,
            hue_text.as_str(),
            (st.button_hue / CUSTOMIZE_HUE_MAX).clamp(0.0, 1.0),
            true,
        ),
        (
            CUSTOMIZE_SATURATION_LABEL,
            sat_text.as_str(),
            (st.button_tint_strength / 100.0).clamp(0.0, 1.0),
            false,
        ),
    ];
    for (row, (label, value, frac, is_hue)) in rows.into_iter().enumerate() {
        let track = customize_slider_track([px, py, panel_w, panel_h], row);
        let label_y = track[1] - 20.0;
        game.native_text(batch, label, [px + 20.0, label_y], 0xFFE8EEF5, false);
        let value_w = game.native_text_width(value);
        game.native_text(
            batch,
            value,
            [px + panel_w - 20.0 - value_w, label_y],
            0xFFB8C7D9,
            false,
        );
        game.native_fill(
            batch,
            [
                track[0] - 2.0,
                track[1] - 2.0,
                track[2] + 4.0,
                track[3] + 4.0,
            ],
            0xFF000000,
        );
        let segments = 48usize;
        let seg_w = track[2] / segments as f32;
        for i in 0..segments {
            let color = if is_hue {
                let hue = i as f32 / segments as f32 * CUSTOMIZE_HUE_MAX;
                hsv_to_rgb(hue, BUTTON_TINT_MAX_SATURATION, 1.0) | 0xFF00_0000
            } else {
                let sat = i as f32 / (segments - 1) as f32 * BUTTON_TINT_MAX_SATURATION;
                hsv_to_rgb(st.button_hue, sat, 1.0) | 0xFF00_0000
            };
            game.native_fill(
                batch,
                [track[0] + i as f32 * seg_w, track[1], seg_w + 0.5, track[3]],
                color,
            );
        }
        let thumb_x = track[0] + track[2] * frac;
        game.native_fill(
            batch,
            [thumb_x - 4.0, track[1] - 5.0, 8.0, track[3] + 10.0],
            0xFF000000,
        );
        game.native_fill(
            batch,
            [thumb_x - 2.5, track[1] - 3.5, 5.0, track[3] + 7.0],
            0xFFFFFFFF,
        );
    }
    game.native_text(
        batch,
        CUSTOMIZE_HINT,
        [px + 20.0, py + panel_h - 24.0],
        0xFFB0BEC5,
        false,
    );
}

fn draw_full_map(game: &crate::game::Game<'_>, batch: &mut HudBatch, st: &MinimapState) {
    let w = batch.width;
    let h = batch.height;
    game.native_fill(batch, [0.0, 0.0, w, h], 0xF2070C12);
    game.native_fill(batch, [0.0, 0.0, w, 32.0], 0xF2182230);
    game.native_fill(batch, [0.0, 30.0, w, 2.0], 0xFF8296AC);
    game.native_fill(
        batch,
        [0.0, h - BOTTOM_BAR_HEIGHT, w, BOTTOM_BAR_HEIGHT],
        0xF2182230,
    );
    game.native_fill(
        batch,
        [0.0, h - BOTTOM_BAR_HEIGHT - 2.0, w, 2.0],
        0xFF2A3644,
    );

    game.native_text(batch, "Карта мира", [12.0, 10.0], 0xFFFFFFFF, true);

    let Some(player) = game.native_player() else {
        return;
    };
    let title_right = format!(
        "{}  {}  {}",
        player.x.floor() as i32,
        player.y.floor() as i32,
        player.z.floor() as i32
    );
    let title_width = game.native_text_width(&title_right);
    game.native_text(
        batch,
        &title_right,
        [(w - title_width - 12.0).max(12.0), 10.0],
        0xFFB8C7D9,
        true,
    );

    let cursor = game.native_cursor();
    let tint = button_tint(st);
    let (passive_btn, hostile_btn, cave_btn) = top_toggle_rects(game, w);
    let mut tooltip: Option<(&str, [f32; 4])> = None;
    if point_in_rect(cursor, passive_btn) {
        tooltip = Some((MOB_PASSIVE_LABEL, passive_btn));
    } else if point_in_rect(cursor, hostile_btn) {
        tooltip = Some((MOB_HOSTILE_LABEL, hostile_btn));
    } else if point_in_rect(cursor, cave_btn) {
        tooltip = Some((CAVE_MODE_LABEL, cave_btn));
    }
    draw_mob_toggle(
        game,
        batch,
        passive_btn,
        SPRITE_PASSIVE_MOBS,
        st.show_passive_mobs,
        MOB_PASSIVE_COLOR,
        cursor,
        tint,
    );
    draw_mob_toggle(
        game,
        batch,
        hostile_btn,
        SPRITE_HOSTILE_MOBS,
        st.show_hostile_mobs,
        MOB_HOSTILE_COLOR,
        cursor,
        tint,
    );
    draw_mob_toggle(
        game,
        batch,
        cave_btn,
        SPRITE_CAVE_BUTTON,
        st.cave_mode_active,
        CAVE_MODE_COLOR,
        cursor,
        tint,
    );

    let map_x = 0.0_f32;
    let map_y = 32.0_f32;
    let map_w = w;
    let map_h = (h - 32.0 - 28.0).max(1.0);
    game.native_fill(batch, [map_x, map_y, map_w, map_h], UNLOADED_ARGB);

    let view = clamp_view_blocks(st.view_blocks);
    let (view_w, view_h) = fullmap_view(view, map_w, map_h);
    let pointer_factor = (POINTER_REFERENCE_VIEW / view).sqrt().clamp(0.28, 1.0);

    if let Some(map) = st.map.as_ref() {
        // Масштаб одинаков по обеим осям: по ширине показываем `view` блоков
        // (столько чанков, чтобы заполнить всю ширину), по высоте — сколько
        // помещается при том же масштабе. Центр вида сдвигается перетаскиванием.
        let scale_x = map_w / view_w;
        let scale_y = map_h / view_h;
        let world_left = player.x + st.pan_x - view_w as f64 * 0.5;
        let world_top = player.z + st.pan_z - view_h as f64 * 0.5;

        let sx0 = (world_left - map.origin_x as f64) as f32;
        let sy0 = (world_top - map.origin_z as f64) as f32;
        let clip_x0 = sx0.max(0.0);
        let clip_y0 = sy0.max(0.0);
        let clip_x1 = (sx0 + view_w).min(MAP_PIXELS as f32);
        let clip_y1 = (sy0 + view_h).min(MAP_PIXELS as f32);
        if clip_x1 > clip_x0 && clip_y1 > clip_y0 {
            let src_w = clip_x1 - clip_x0;
            let src_h = clip_y1 - clip_y0;
            let dst_x = map_x + (clip_x0 - sx0) * scale_x;
            let dst_y = map_y + (clip_y0 - sy0) * scale_y;
            let _ = game.native_sprite(
                batch,
                MOD_IMAGE_SPRITE,
                [clip_x0, clip_y0, src_w, src_h],
                [dst_x, dst_y, src_w * scale_x, src_h * scale_y],
            );
        }

        draw_chunk_grid(
            game,
            batch,
            map_x,
            map_y,
            map_w,
            map_h,
            world_left as f32,
            world_top as f32,
            view_w,
            view_h,
            0x70E6F2FF,
            false,
        );
        draw_map_mobs(
            game,
            batch,
            st,
            map_x,
            map_y,
            map_w,
            map_h,
            world_left,
            world_top,
            scale_x,
            scale_y,
            4.2 * pointer_factor,
            false,
            1.0,
        );
        let mark_scale = 1.1 * (DEFAULT_VIEW_BLOCKS / view.max(1.0)).sqrt().clamp(0.6, 1.8);
        for mark in st
            .marks
            .iter()
            .filter(|mark| mark.dimension == player.dimension)
        {
            let mx = map_x + ((mark.x - world_left) as f32) * scale_x;
            let my = map_y + ((mark.z - world_top) as f32) * scale_y;
            if mx >= map_x && mx <= map_x + map_w && my >= map_y && my <= map_y + map_h {
                draw_map_mark(
                    game,
                    batch,
                    mx,
                    my,
                    mark_scale,
                    mark.color,
                    &mark.name,
                    map_w - 8.0,
                    (map_x + 4.0, map_x + map_w - 4.0),
                );
            }
        }
        let marker_x =
            (map_x + ((player.x - world_left) as f32) * scale_x).clamp(map_x, map_x + map_w);
        let marker_y =
            (map_y + ((player.z - world_top) as f32) * scale_y).clamp(map_y, map_y + map_h);
        draw_player_marker(
            game,
            batch,
            marker_x,
            marker_y,
            player.yaw,
            1.4 * pointer_factor,
        );
    } else {
        let text = "Карта загружается...";
        let tw = game.native_text_width(text);
        game.native_text(
            batch,
            text,
            [map_x + (map_w - tw) * 0.5, map_y + (map_h - 6.0) * 0.5],
            0xFFB8C7D9,
            true,
        );
    }

    if st.marks_panel_open {
        draw_marks_panel(
            game,
            batch,
            st,
            map_x,
            map_y,
            map_w,
            map_h,
            player.dimension,
        );
    }
    if st.settings_panel_open {
        draw_settings_panel(game, batch, st, map_x, map_y, map_w, map_h);
    }
    if st.customize_panel_open {
        draw_customize_panel(game, batch, st, map_x, map_y, map_w, map_h);
    }

    draw_zoom_slider(game, batch, st, map_y, map_h);

    game.native_text(batch, "N", [map_x + 5.0, map_y + 5.0], 0xFFFFFFFF, true);

    let marks_btn = marks_button_rect(h);
    let btn_hovered = point_in_rect(cursor, marks_btn);
    if btn_hovered {
        tooltip = Some((MARKS_BUTTON_LABEL, marks_btn));
    }
    let marks_tint = icon_action_tint(tint, st.marks_panel_open, btn_hovered);
    if !draw_gui_sprite_tinted_rect(game, batch, SPRITE_MARKS_BUTTON, marks_btn, marks_tint) {
        draw_mark_icon(
            game,
            batch,
            marks_btn[0] + marks_btn[2] * 0.5,
            marks_btn[1] + marks_btn[3] * 0.5,
            0.9,
            apply_tint(0xFFE53935, marks_tint),
        );
    }

    let settings_btn = settings_button_rect(h);
    let settings_hovered = point_in_rect(cursor, settings_btn);
    if settings_hovered {
        tooltip = Some((SETTINGS_LABEL, settings_btn));
    }
    let settings_tint = icon_action_tint(tint, st.settings_panel_open, settings_hovered);
    if !draw_gui_sprite_tinted_rect(game, batch, SPRITE_SETTINGS, settings_btn, settings_tint) {
        draw_disc(
            game,
            batch,
            settings_btn[0] + settings_btn[2] * 0.5,
            settings_btn[1] + settings_btn[3] * 0.5,
            7.0,
            apply_tint(0xFFB8C7D9, settings_tint),
        );
        draw_disc(
            game,
            batch,
            settings_btn[0] + settings_btn[2] * 0.5,
            settings_btn[1] + settings_btn[3] * 0.5,
            3.0,
            apply_tint(0xFF1A212A, settings_tint),
        );
    }

    let customize_btn = customize_button_rect(h);
    let customize_hovered = point_in_rect(cursor, customize_btn);
    if customize_hovered {
        tooltip = Some((CUSTOMIZE_LABEL, customize_btn));
    }
    let customize_tint = icon_action_tint(tint, st.customize_panel_open, customize_hovered);
    if !draw_gui_sprite_tinted_rect(game, batch, SPRITE_CUSTOMIZE, customize_btn, customize_tint) {
        draw_disc(
            game,
            batch,
            customize_btn[0] + customize_btn[2] * 0.5,
            customize_btn[1] + customize_btn[3] * 0.5,
            7.0,
            apply_tint(0xFFB8C7D9, customize_tint),
        );
        draw_disc(
            game,
            batch,
            customize_btn[0] + customize_btn[2] * 0.5,
            customize_btn[1] + customize_btn[3] * 0.5,
            3.0,
            apply_tint(0xFF1A212A, customize_tint),
        );
    }

    let footer = "Перетаскивание мышью: двигать карту   |   Колесо: зум   |   M / Esc: закрыть";
    let footer_width = game.native_text_width(footer);
    game.native_text(
        batch,
        footer,
        [
            (w - footer_width - 12.0).max(customize_btn[0] + customize_btn[2] + 8.0),
            h - 18.0,
        ],
        0xFFB0BEC5,
        true,
    );

    if let Some(menu) = st.context_menu {
        let cursor = game.native_cursor();
        let hovered = cursor[0] >= menu.button_x
            && cursor[0] <= menu.button_x + menu.button_w
            && cursor[1] >= menu.button_y
            && cursor[1] <= menu.button_y + menu.button_h;
        game.native_fill(
            batch,
            [
                menu.button_x + 3.0,
                menu.button_y + 3.0,
                menu.button_w,
                menu.button_h,
            ],
            0x99000000,
        );
        game.native_fill(
            batch,
            [
                menu.button_x - 1.0,
                menu.button_y - 1.0,
                menu.button_w + 2.0,
                menu.button_h + 2.0,
            ],
            0xFF000000,
        );
        game.native_fill(
            batch,
            [menu.button_x, menu.button_y, menu.button_w, menu.button_h],
            apply_tint(if hovered { 0xFF2D5A8C } else { 0xFF262626 }, tint),
        );
        game.native_fill(
            batch,
            [
                menu.button_x + 1.0,
                menu.button_y + 1.0,
                menu.button_w - 2.0,
                1.0,
            ],
            apply_tint(0x33FFFFFF, tint),
        );
        game.native_text(
            batch,
            MARK_BUTTON_LABEL,
            [menu.button_x + 12.0, menu.button_y + 8.0],
            0xFFFFFFFF,
            false,
        );
    }

    if st.mark_draft.is_some() {
        draw_mark_dialog(game, batch, st, map_x, map_y, map_w, map_h);
    }

    if st.mark_draft.is_none()
        && let Some((label, anchor)) = tooltip
    {
        draw_tooltip(game, batch, anchor, label, w);
    }
}

fn draw_tooltip(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    anchor: [f32; 4],
    text: &str,
    screen_w: f32,
) {
    let tw = game.native_text_width(text);
    let tip_w = tw + 12.0;
    let tip_h = 18.0;
    let tx = (anchor[0] + (anchor[2] - tip_w) * 0.5)
        .max(4.0)
        .min((screen_w - tip_w - 4.0).max(4.0));
    let ty = if anchor[1] - tip_h - 5.0 >= 2.0 {
        anchor[1] - tip_h - 5.0
    } else {
        anchor[1] + anchor[3] + 4.0
    };
    game.native_fill(batch, [tx + 2.0, ty + 2.0, tip_w, tip_h], 0x66000000);
    game.native_fill(
        batch,
        [tx - 1.0, ty - 1.0, tip_w + 2.0, tip_h + 2.0],
        0xFF8FA3B8,
    );
    game.native_fill(batch, [tx, ty, tip_w, tip_h], 0xF01A1F26);
    game.native_text(
        batch,
        text,
        [tx + 6.0, ty + (tip_h - 8.0) * 0.5],
        0xFFE8EEF5,
        false,
    );
}
