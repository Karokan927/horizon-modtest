use horizon_client::hud::HudBatch;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const MAP_PIXELS: usize = 256;
const MAP_REBUILD_DISTANCE: i32 = 64;
const MAP_REBUILD_INTERVAL: Duration = Duration::from_secs(5);
const HUD_SIZE: f32 = 96.0;
const MOD_ID: &str = "recipes";
const MOD_IMAGE_SPRITE: &str = "horizon/modimage";
const ZOOM_BLOCKS: [f32; 3] = [64.0, 128.0, 256.0];
const UNLOADED_RGBA: [u8; 4] = [88, 92, 96, 255];
const UNLOADED_ARGB: u32 = 0xFF585C60;
const MARK_BUTTON_LABEL: &str = "Поставить метку";
const MARKS_BUTTON_LABEL: &str = "Метки";
const MARK_FIND_LABEL: &str = "Найти";
const MARK_DELETE_LABEL: &str = "Удалить";
const FULLMAP_TOP: f32 = 32.0;
const FULLMAP_BOTTOM: f32 = 28.0;
const BOTTOM_BAR_HEIGHT: f32 = 26.0;

#[derive(Clone, Copy)]
struct MapMark {
    x: f64,
    z: f64,
    dimension: &'static str,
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

struct MapImage {
    origin_x: i32,
    origin_z: i32,
    center_x: i32,
    center_z: i32,
    dimension: String,
    pixels: Vec<u8>,
    version: u64,
    built_at: Instant,
}

struct MinimapState {
    map: Option<MapImage>,
    fullmap_open: bool,
    zoom_idx: usize,
    pan_x: f64,
    pan_z: f64,
    marks: Vec<MapMark>,
    marks_panel_open: bool,
    context_menu: Option<ContextMenu>,
    drag_suppressed: bool,
    uploaded_version: u64,
}

impl Default for MinimapState {
    fn default() -> Self {
        Self {
            map: None,
            fullmap_open: false,
            zoom_idx: ZOOM_BLOCKS.len() - 1,
            pan_x: 0.0,
            pan_z: 0.0,
            marks: Vec::new(),
            marks_panel_open: false,
            context_menu: None,
            drag_suppressed: false,
            uploaded_version: 0,
        }
    }
}

static STATE: LazyLock<Mutex<MinimapState>> = LazyLock::new(|| Mutex::new(MinimapState::default()));
static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);

fn state() -> MutexGuard<'static, MinimapState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn on_world_lifecycle(_phase: crate::mod_api::WorldPhase) {
    let mut st = state();
    st.map = None;
    st.fullmap_open = false;
    st.uploaded_version = 0;
    st.zoom_idx = ZOOM_BLOCKS.len() - 1;
    st.pan_x = 0.0;
    st.pan_z = 0.0;
    st.marks.clear();
    st.marks_panel_open = false;
    st.context_menu = None;
    st.drag_suppressed = false;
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
        st.context_menu = None;
        return;
    }
    if key != "key.keyboard.m" {
        return;
    }
    if game.native_mod_screen() == Some(MOD_ID) {
        let mut st = state();
        st.fullmap_open = false;
        st.context_menu = None;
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
        st.zoom_idx = ZOOM_BLOCKS.len() - 1;
        st.pan_x = 0.0;
        st.pan_z = 0.0;
        st.marks_panel_open = false;
        st.context_menu = None;
        st.drag_suppressed = false;
    }
}

pub fn on_tick(game: &mut crate::game::Game<'_>) {
    if game.native_mod_screen() != Some(MOD_ID) {
        let mut st = state();
        st.context_menu = None;
        st.drag_suppressed = false;
        return;
    }
    let mut st = state();
    ensure_map(game, &mut st);
    ensure_uploaded(game, &mut st);
}

pub fn on_wheel(game: &mut crate::game::Game<'_>, steps: f32, claimed: &mut bool) {
    if steps == 0.0 || game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let mut st = state();
    if steps > 0.0 {
        st.zoom_idx = st.zoom_idx.saturating_sub(1);
    } else {
        st.zoom_idx = (st.zoom_idx + 1).min(ZOOM_BLOCKS.len() - 1);
    }
    *claimed = true;
}

pub fn on_screen_scroll(
    game: &crate::game::Game<'_>,
    scroll: [f64; 2],
    canceled: &mut bool,
) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let dy = scroll[1];
    if dy == 0.0 {
        return;
    }
    let mut st = state();
    if dy > 0.0 {
        st.zoom_idx = st.zoom_idx.saturating_sub(1);
    } else {
        st.zoom_idx = (st.zoom_idx + 1).min(ZOOM_BLOCKS.len() - 1);
    }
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
        if mx < 0.0 || mx > w || my < map_y || my > map_y + map_h {
            *canceled = true;
            return;
        }
        let Some(player) = game.native_player() else {
            *canceled = true;
            return;
        };
        let zoom = ZOOM_BLOCKS[st.zoom_idx.min(ZOOM_BLOCKS.len() - 1)];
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
        if let Some(menu) = st.context_menu {
            let inside = mx >= menu.button_x
                && mx <= menu.button_x + menu.button_w
                && my >= menu.button_y
                && my <= menu.button_y + menu.button_h;
            st.context_menu = None;
            if inside {
                if let Some(player) = game.native_player() {
                    st.marks.push(MapMark {
                        x: menu.world_x,
                        z: menu.world_z,
                        dimension: player.dimension,
                    });
                }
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
                    let mut delete_idx: Option<usize> = None;
                    for row in 0..matching.len().min(max_rows) {
                        let row_y = marks_row_y(panel[1], row);
                        let (find_rect, delete_rect) =
                            marks_row_button_rects(game, panel[0], panel[2], row_y);
                        if point_in_rect([mx, my], find_rect) {
                            find_idx = Some(matching[row]);
                            break;
                        }
                        if point_in_rect([mx, my], delete_rect) {
                            delete_idx = Some(matching[row]);
                            break;
                        }
                    }
                    if let Some(idx) = find_idx {
                        let mark = st.marks[idx];
                        st.marks_panel_open = false;
                        st.context_menu = None;
                        st.pan_x = mark.x - player.x;
                        st.pan_z = mark.z - player.z;
                    } else if let Some(idx) = delete_idx {
                        st.marks.remove(idx);
                    }
                }
                return;
            }
        }
        let btn = marks_button_rect(game, w, h);
        if mx >= btn[0] && mx <= btn[0] + btn[2] && my >= btn[1] && my <= btn[1] + btn[3] {
            st.marks_panel_open = !st.marks_panel_open;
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
}

pub fn on_screen_drag(
    game: &crate::game::Game<'_>,
    rect: [f32; 4],
    button: i32,
    delta: [f32; 2],
    canceled: &mut bool,
) {
    if game.native_mod_screen() != Some(MOD_ID) || button != 0 {
        return;
    }
    let (dx, dy) = (delta[0], delta[1]);
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    let map_w = rect[2].max(1.0);
    let map_h = (rect[3] - FULLMAP_TOP - FULLMAP_BOTTOM).max(1.0);
    let mut st = state();
    if st.drag_suppressed {
        *canceled = true;
        return;
    }
    st.context_menu = None;
    let zoom = ZOOM_BLOCKS[st.zoom_idx.min(ZOOM_BLOCKS.len() - 1)];
    let (view_w, _) = fullmap_view(zoom, map_w, map_h);
    let scale = (map_w / view_w).max(0.0001);
    st.pan_x -= dx as f64 / scale as f64;
    st.pan_z -= dy as f64 / scale as f64;
    *canceled = true;
}

pub fn on_screen_render_post(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
) {
    if game.native_mod_screen() != Some(MOD_ID) {
        return;
    }
    let st = state();
    draw_full_map(game, batch, &st);
}

pub fn on_gui_layer_post(
    game: &mut crate::game::Game<'_>,
    layer: &str,
    batch: &mut HudBatch,
) {
    if !game.native_playing() || layer != "minecraft:hotbar" {
        return;
    }
    let mut st = state();
    st.fullmap_open = false;
    ensure_map(game, &mut st);
    ensure_uploaded(game, &mut st);
    draw_hud_map(game, batch, &st);
}

fn ensure_map(game: &crate::game::Game<'_>, st: &mut MinimapState) {
    let Some(player) = game.native_player() else {
        return;
    };
    let px = player.x.floor() as i32;
    let pz = player.z.floor() as i32;
    let now = Instant::now();
    let need = match &st.map {
        Some(map) => {
            map.dimension.as_str() != player.dimension
                || (map.center_x - px).abs() > MAP_REBUILD_DISTANCE
                || (map.center_z - pz).abs() > MAP_REBUILD_DISTANCE
                || now.duration_since(map.built_at) >= MAP_REBUILD_INTERVAL
        }
        None => true,
    };
    if !need {
        return;
    }
    if let Some(map) = build_map(game, px, pz, player.dimension) {
        st.map = Some(map);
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
    game: &crate::game::Game<'_>,
    center_x: i32,
    center_z: i32,
    dimension: &str,
) -> Option<MapImage> {
    let half = (MAP_PIXELS / 2) as i32;
    let origin_x = center_x - half;
    let origin_z = center_z - half;
    let from = [origin_x >> 4, origin_z >> 4];
    let to = [
        (origin_x + MAP_PIXELS as i32 - 1) >> 4,
        (origin_z + MAP_PIXELS as i32 - 1) >> 4,
    ];
    let chunks = match game.native_client_chunks(from, to) {
        Ok(chunks) => chunks,
        Err(_) => return None,
    };
    let biomes = game.native_client_biomes();
    let height = chunks.height();
    let min_y = height.start;
    let max_y = height.end - 1;
    if min_y > max_y {
        return None;
    }
    let air = chunks.block([origin_x, height.end, origin_z]);
    let count = MAP_PIXELS * MAP_PIXELS;
    let mut pixels = vec![0u8; count * 4];
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&UNLOADED_RGBA);
    }
    let mut heights = vec![i32::MIN; count];

    for pz in 0..MAP_PIXELS {
        let wz = origin_z + pz as i32;
        for px in 0..MAP_PIXELS {
            let wx = origin_x + px as i32;
            if !chunks.loaded([wx, wz]) {
                continue;
            }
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
                                    biomes
                                        .as_ref()
                                        .map(|table| (biome, table.colors(biome, [wx, wz])))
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
                let idx = pz * MAP_PIXELS + px;
                heights[idx] = wy;
                let o = idx * 4;
                pixels[o] = ((rgb >> 16) & 0xFF) as u8;
                pixels[o + 1] = ((rgb >> 8) & 0xFF) as u8;
                pixels[o + 2] = (rgb & 0xFF) as u8;
                pixels[o + 3] = 0xFF;
            }
        }
    }

    for pz in 0..MAP_PIXELS {
        for px in 0..MAP_PIXELS {
            let idx = pz * MAP_PIXELS + px;
            let h = heights[idx];
            if h == i32::MIN {
                continue;
            }
            let right = if px + 1 < MAP_PIXELS {
                let value = heights[idx + 1];
                if value == i32::MIN { h } else { value }
            } else {
                h
            };
            let down = if pz + 1 < MAP_PIXELS {
                let value = heights[idx + MAP_PIXELS];
                if value == i32::MIN { h } else { value }
            } else {
                h
            };
            let diff = (h - right) + (h - down);
            let factor = (1.0_f32 + diff as f32 * 0.03).clamp(0.78, 1.22);
            let o = idx * 4;
            if pixels[o + 3] == 0 {
                continue;
            }
            pixels[o] = ((pixels[o] as f32) * factor).round().clamp(0.0, 255.0) as u8;
            pixels[o + 1] = ((pixels[o + 1] as f32) * factor).round().clamp(0.0, 255.0) as u8;
            pixels[o + 2] = ((pixels[o + 2] as f32) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }

    Some(MapImage {
        origin_x,
        origin_z,
        center_x,
        center_z,
        dimension: dimension.to_string(),
        pixels,
        version: NEXT_VERSION.fetch_add(1, Ordering::Relaxed),
        built_at: Instant::now(),
    })
}

fn draw_player_marker(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    x: f32,
    y: f32,
    yaw: f32,
    scale: f32,
) {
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

fn draw_map_mark(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    x: f32,
    y: f32,
    scale: f32,
) {
    let r = 4.0 * scale;
    game.native_fill(
        batch,
        [x - r - 1.5, y - r - 1.5, (r + 1.5) * 2.0, (r + 1.5) * 2.0],
        0xCC000000,
    );
    game.native_fill(batch, [x - r, y - r, r * 2.0, r * 2.0], 0xFFE53935);
    game.native_fill(
        batch,
        [x - r * 0.4, y - r * 0.4, r * 0.8, r * 0.8],
        0xFFFFFFFF,
    );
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
) {
    if view_w <= 0.0 || view_h <= 0.0 || map_w <= 0.0 || map_h <= 0.0 {
        return;
    }
    let world_right = world_left + view_w;
    let world_bottom = world_top + view_h;
    let scale_x = map_w / view_w;
    let scale_y = map_h / view_h;
    let thickness = if map_w.min(map_h) >= 320.0 { 2.0 } else { 1.0 };

    let mut chunk_x = (world_left / 16.0).floor() as i32 * 16;
    while (chunk_x as f32) <= world_right {
        let gx = map_x + (chunk_x as f32 - world_left) * scale_x;
        if gx >= map_x && gx < map_x + map_w {
            game.native_fill(batch, [gx, map_y, thickness, map_h], color);
        }
        chunk_x += 16;
    }

    let mut chunk_z = (world_top / 16.0).floor() as i32 * 16;
    while (chunk_z as f32) <= world_bottom {
        let gz = map_y + (chunk_z as f32 - world_top) * scale_y;
        if gz >= map_y && gz < map_y + map_h {
            game.native_fill(batch, [map_x, gz, map_w, thickness], color);
        }
        chunk_z += 16;
    }
}

fn fullmap_view(view: f32, map_w: f32, map_h: f32) -> (f32, f32) {
    let mut view_w = view;
    let mut view_h = view * (map_h / map_w.max(1.0));
    if view_h > MAP_PIXELS as f32 {
        let k = MAP_PIXELS as f32 / view_h;
        view_h *= k;
        view_w *= k;
    }
    (view_w, view_h)
}

fn draw_hud_map(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
) {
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
    let x = batch.width - size - 8.0;
    let y = 8.0;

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

    let view = size;
    let max_src = (MAP_PIXELS as f32 - view).max(0.0);
    let pimg_x = (player.x - map.origin_x as f64) as f32;
    let pimg_z = (player.z - map.origin_z as f64) as f32;
    let sx = (pimg_x - view * 0.5).clamp(0.0, max_src);
    let sy = (pimg_z - view * 0.5).clamp(0.0, max_src);
    let _ = game.native_sprite(
        batch,
        MOD_IMAGE_SPRITE,
        [sx, sy, view, view],
        [x, y, size, size],
    );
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
    );
    let world_left_hud = map.origin_x as f64 + sx as f64;
    let world_top_hud = map.origin_z as f64 + sy as f64;
    for mark in st
        .marks
        .iter()
        .filter(|mark| mark.dimension == player.dimension)
    {
        let mx = x + ((mark.x - world_left_hud) as f32) * (size / view);
        let my = y + ((mark.z - world_top_hud) as f32) * (size / view);
        if mx >= x && mx <= x + size && my >= y && my <= y + size {
            draw_map_mark(game, batch, mx, my, 0.7);
        }
    }
    let marker_x = x + (pimg_x - sx).clamp(0.0, view) * (size / view);
    let marker_y = y + (pimg_z - sy).clamp(0.0, view) * (size / view);
    draw_player_marker(game, batch, marker_x, marker_y, player.yaw, 0.9);

    game.native_text(batch, "N", [x + 3.0, y + 3.0], 0xFFFFFFFF, true);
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

fn marks_button_rect(game: &crate::game::Game<'_>, w: f32, h: f32) -> [f32; 4] {
    let tw = game.native_text_width(MARKS_BUTTON_LABEL);
    let bw = (tw + 22.0).max(54.0);
    let bh = 20.0;
    let y = h - BOTTOM_BAR_HEIGHT + (BOTTOM_BAR_HEIGHT - bh) * 0.5;
    [12.0, y, bw, bh]
}

fn marks_panel_rect(map_x: f32, map_y: f32, map_w: f32, map_h: f32) -> [f32; 4] {
    let panel_w = (map_w * 0.42)
        .clamp(300.0, 440.0)
        .min((map_w - 24.0).max(160.0));
    let panel_h = (map_h * 0.62)
        .clamp(170.0, 320.0)
        .min((map_h - 24.0).max(110.0));
    let px = map_x + (map_w - panel_w) * 0.5;
    let py = map_y + (map_h - panel_h) * 0.5;
    [px, py, panel_w, panel_h]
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
) -> ([f32; 4], [f32; 4]) {
    let find_w = (game.native_text_width(MARK_FIND_LABEL) + 14.0).max(46.0);
    let delete_w = (game.native_text_width(MARK_DELETE_LABEL) + 14.0).max(54.0);
    let button_h = 16.0;
    let button_y = row_y + (24.0 - button_h) * 0.5;
    let delete_x = panel_x + panel_w - 10.0 - delete_w;
    let find_x = delete_x - 6.0 - find_w;
    (
        [find_x, button_y, find_w, button_h],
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
) {
    let hovered = point_in_rect(cursor, rect);
    game.native_fill(
        batch,
        [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0],
        0xCC000000,
    );
    game.native_fill(
        batch,
        rect,
        if hovered { hover_color } else { 0xFF303842 },
    );
    let tw = game.native_text_width(label);
    game.native_text(
        batch,
        label,
        [
            rect[0] + (rect[2] - tw) * 0.5,
            rect[1] + (rect[3] - 8.0) * 0.5,
        ],
        0xFFFFFFFF,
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
    game.native_fill(
        batch,
        [px + 1.0, py + 1.0, panel_w - 2.0, 24.0],
        0xCC1B2838,
    );
    game.native_fill(
        batch,
        [px + 1.0, py + 25.0, panel_w - 2.0, 1.0],
        0xCC3A4A5C,
    );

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
    for (i, mark) in marks.iter().take(max_rows).enumerate() {
        let row_y = marks_row_y(py, i);
        if i % 2 == 1 {
            game.native_fill(
                batch,
                [px + 6.0, row_y, panel_w - 12.0, 22.0],
                0x18FFFFFF,
            );
        }
        draw_map_mark(game, batch, px + 18.0, row_y + 12.0, 0.65);
        let label = format!("{}, {}", mark.x.round() as i64, mark.z.round() as i64);
        game.native_text(batch, &label, [px + 32.0, row_y + 8.0], 0xFFE8EEF5, false);
        let (find_rect, delete_rect) =
            marks_row_button_rects(game, px, panel_w, row_y);
        draw_small_button(
            game,
            batch,
            find_rect,
            MARK_FIND_LABEL,
            cursor,
            0xFF2D5A8C,
        );
        draw_small_button(
            game,
            batch,
            delete_rect,
            MARK_DELETE_LABEL,
            cursor,
            0xFF8C2D2D,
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

fn draw_full_map(
    game: &crate::game::Game<'_>,
    batch: &mut HudBatch,
    st: &MinimapState,
) {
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

    let map_x = 0.0_f32;
    let map_y = 32.0_f32;
    let map_w = w;
    let map_h = (h - 32.0 - 28.0).max(1.0);
    game.native_fill(batch, [map_x, map_y, map_w, map_h], UNLOADED_ARGB);

    let zoom_idx = st.zoom_idx.min(ZOOM_BLOCKS.len() - 1);
    let view = ZOOM_BLOCKS[zoom_idx];
    let (view_w, view_h) = fullmap_view(view, map_w, map_h);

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
        );
        for mark in st
            .marks
            .iter()
            .filter(|mark| mark.dimension == player.dimension)
        {
            let mx = map_x + ((mark.x - world_left) as f32) * scale_x;
            let my = map_y + ((mark.z - world_top) as f32) * scale_y;
            if mx >= map_x && mx <= map_x + map_w && my >= map_y && my <= map_y + map_h {
                draw_map_mark(game, batch, mx, my, 1.1);
            }
        }
        let marker_x = (map_x + ((player.x - world_left) as f32) * scale_x)
            .clamp(map_x, map_x + map_w);
        let marker_y = (map_y + ((player.z - world_top) as f32) * scale_y)
            .clamp(map_y, map_y + map_h);
        draw_player_marker(game, batch, marker_x, marker_y, player.yaw, 1.4);
    } else {
        let text = "Карта загружается...";
        let tw = game.native_text_width(text);
        game.native_text(
            batch,
            text,
            [
                map_x + (map_w - tw) * 0.5,
                map_y + (map_h - 6.0) * 0.5,
            ],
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

    game.native_text(batch, "N", [map_x + 5.0, map_y + 5.0], 0xFFFFFFFF, true);

    let marks_btn = marks_button_rect(game, w, h);
    let cursor = game.native_cursor();
    let btn_hovered = cursor[0] >= marks_btn[0]
        && cursor[0] <= marks_btn[0] + marks_btn[2]
        && cursor[1] >= marks_btn[1]
        && cursor[1] <= marks_btn[1] + marks_btn[3];
    game.native_fill(
        batch,
        [
            marks_btn[0] + 2.0,
            marks_btn[1] + 2.0,
            marks_btn[2],
            marks_btn[3],
        ],
        0x88000000,
    );
    game.native_fill(
        batch,
        [
            marks_btn[0] - 1.0,
            marks_btn[1] - 1.0,
            marks_btn[2] + 2.0,
            marks_btn[3] + 2.0,
        ],
        0xFF000000,
    );
    game.native_fill(
        batch,
        marks_btn,
        if st.marks_panel_open {
            0xFF3A6EA5
        } else if btn_hovered {
            0xFF2D5A8C
        } else {
            0xFF262626
        },
    );
    game.native_fill(
        batch,
        [
            marks_btn[0] + 1.0,
            marks_btn[1] + 1.0,
            marks_btn[2] - 2.0,
            1.0,
        ],
        0x33FFFFFF,
    );
    let btn_text_w = game.native_text_width(MARKS_BUTTON_LABEL);
    game.native_text(
        batch,
        MARKS_BUTTON_LABEL,
        [
            marks_btn[0] + (marks_btn[2] - btn_text_w) * 0.5,
            marks_btn[1] + (marks_btn[3] - 8.0) * 0.5,
        ],
        0xFFFFFFFF,
        false,
    );

    let footer = format!(
        "Масштаб: {} блоков   |   Перетаскивание мышью: двигать карту   |   Колесо: зум   |   M / Esc: закрыть",
        view_w.round() as i32
    );
    let footer_width = game.native_text_width(&footer);
    game.native_text(
        batch,
        &footer,
        [
            (w - footer_width - 12.0).max(marks_btn[0] + marks_btn[2] + 8.0),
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
            if hovered { 0xFF2D5A8C } else { 0xFF262626 },
        );
        game.native_fill(
            batch,
            [
                menu.button_x + 1.0,
                menu.button_y + 1.0,
                menu.button_w - 2.0,
                1.0,
            ],
            0x33FFFFFF,
        );
        game.native_text(
            batch,
            MARK_BUTTON_LABEL,
            [menu.button_x + 12.0, menu.button_y + 8.0],
            0xFFFFFFFF,
            false,
        );
    }
}
