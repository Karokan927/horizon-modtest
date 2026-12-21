use horizon_client::command::args::GameMode;
use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_client::items::ItemStack;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

// Уровень жажды 0..20 (10 капель по 2 единицы) и запас насыщения 0..2.
const MAX_THIRST: i32 = 20;
const MAX_SATURATION: f32 = 2.0;

// Заметный, «голодный» темп: шаг каждые 8 секунд, при беге вдвое быстрее.
const BASE_DRAIN_TICKS: u32 = 160;
const SPRINT_DRAIN_MULTIPLIER: u32 = 2;
const DEHYDRATION_INTERVAL: u32 = 80; // 4 секунды между ударами обезвоживания
const DEHYDRATION_DAMAGE: f32 = 1.0;
const DEHYDRATION_MIN_HEALTH: f32 = 1.0;

const INITIAL_THIRST: i32 = MAX_THIRST;
// Нулевой стартовый запас, чтобы первая же капля уменьшалась без скрытой задержки.
const INITIAL_SATURATION: f32 = 0.0;

// Глоток воды по правому клику по воде (пустой рукой).
const DRINK_THIRST: i32 = 4;
const DRINK_SATURATION: f32 = 0.5;
const DRINK_COOLDOWN: Duration = Duration::from_millis(1000);

// Анимация капель при уменьшении шкалы: волна слева направо.
const DROP_ANIM_STEP_MS: u64 = 25;
const DROP_ANIM_STAGGER_MS: u64 = 30;
const DROP_ANIM_BOUNCE: [f32; 5] = [-1.0, -3.0, -2.0, -1.0, 0.0];
const DROP_ANIM_SHAKE: [f32; 5] = [0.0, 1.0, -1.0, 1.0, 0.0];
const DROP_ANIM_TOTAL_MS: u64 =
    DROP_ANIM_STAGGER_MS * 9 + DROP_ANIM_STEP_MS * (DROP_ANIM_BOUNCE.len() as u64 - 1);

#[derive(Clone, Copy)]
struct ThirstState {
    thirst: i32,
    saturation: f32,
    drain_progress: u32,
    dehydration_ticks: u32,
    last_drop_at: Option<Instant>,
    last_drink_at: Option<Instant>,
    last_active: u64,
}

impl Default for ThirstState {
    fn default() -> Self {
        Self {
            thirst: INITIAL_THIRST,
            saturation: INITIAL_SATURATION,
            drain_progress: 0,
            dehydration_ticks: 0,
            last_drop_at: None,
            last_drink_at: None,
            last_active: 0,
        }
    }
}

impl ThirstState {
    fn thirst(&self) -> i32 {
        self.thirst.clamp(0, MAX_THIRST)
    }

    fn saturation(&self) -> f32 {
        if self.saturation.is_finite() {
            self.saturation.clamp(0.0, MAX_SATURATION)
        } else {
            0.0
        }
    }

    fn set_saturation(&mut self, value: f32) {
        self.saturation = if value.is_finite() {
            value.clamp(0.0, MAX_SATURATION)
        } else {
            0.0
        };
    }

    /// Списывает одну единицу жажды (сначала буфер насыщения).
    /// Возвращает true, если видимая шкала жажды действительно уменьшилась.
    fn drain_one(&mut self) -> bool {
        let sat = self.saturation();
        if sat > 0.0 {
            self.set_saturation((sat - 1.0).max(0.0));
            return false;
        }
        let value = self.thirst();
        if value > 0 {
            self.thirst = value - 1;
            true
        } else {
            false
        }
    }

    fn restore(&mut self, amount: i32, saturation_bonus: f32) -> bool {
        let before_thirst = self.thirst();
        let before_saturation = self.saturation();
        self.thirst = (before_thirst + amount).clamp(0, MAX_THIRST);
        self.set_saturation(before_saturation + saturation_bonus);
        self.thirst != before_thirst
            || (self.saturation() - before_saturation).abs() > f32::EPSILON
    }
}

// HashMap::new() не const, поэтому карта создаётся лениво при первом обращении.
static PLAYERS: LazyLock<Mutex<HashMap<u128, ThirstState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn players() -> std::sync::MutexGuard<'static, HashMap<u128, ThirstState>> {
    PLAYERS.lock().unwrap_or_else(|e| e.into_inner())
}

// Номер последнего обновления: помогает HUD найти состояние игрока, если
// UUID тика сервера и UUID отрисовки локального HUD не совпали.
static ACTIVITY: AtomicU64 = AtomicU64::new(0);

fn mark_active(state: &mut ThirstState) {
    state.last_active = ACTIVITY.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
}

/// Состояние для HUD: сначала по точному UUID, затем по UUID уровня, затем
/// единственная/самая свежая запись (singleplayer и несовпадение UUID).
fn display_state(game: &crate::game::Game<'_>, acting: u128) -> Option<ThirstState> {
    let local = game
        .level
        .player_uuid
        .map(horizon_client::lan::playerdata::ints_uuid);
    let map = players();
    if let Some(state) = map.get(&acting) {
        return Some(*state);
    }
    if let Some(local) = local
        && let Some(state) = map.get(&local)
    {
        return Some(*state);
    }
    if map.len() == 1 {
        return map.values().next().copied();
    }
    map.values().max_by_key(|state| state.last_active).copied()
}

/// Очистка состояния при смене/закрытии мира.
pub fn on_world_lifecycle(_phase: crate::mod_api::WorldPhase) {
    players().clear();
}

/// Серверный тик игрока: жажда тратится только в Survival, при нуле
/// периодически наносится урон обезвоживания (не опуская здоровье ниже 1 HP).
pub fn on_player_tick(game: &mut crate::game::Game<'_>) {
    if game.mode != GameMode::Survival {
        return;
    }

    if game.player.is_none() {
        players().clear();
        return;
    }

    let player_id = game.native_acting_id();
    let Some(player) = game.player.as_ref() else {
        return;
    };
    let health = player.health.health();
    if health <= 0.0 {
        return;
    }
    let sprinting = player.sprinting;
    let now = Instant::now();

    let mut damage: Option<f32> = None;
    {
        let mut map = players();
        let state = map.entry(player_id).or_default();
        mark_active(state);

        let step = if sprinting {
            SPRINT_DRAIN_MULTIPLIER
        } else {
            1
        };
        state.drain_progress = state.drain_progress.saturating_add(step);
        if state.drain_progress >= BASE_DRAIN_TICKS {
            state.drain_progress -= BASE_DRAIN_TICKS;
            if state.drain_one() {
                state.last_drop_at = Some(now);
            }
        }

        if state.thirst() == 0 {
            state.dehydration_ticks = state.dehydration_ticks.saturating_add(1);
            if state.dehydration_ticks >= DEHYDRATION_INTERVAL {
                state.dehydration_ticks = 0;
                if health > DEHYDRATION_MIN_HEALTH {
                    let amount = DEHYDRATION_DAMAGE.min(health - DEHYDRATION_MIN_HEALTH);
                    if amount > 0.0 {
                        damage = Some(amount);
                    }
                }
            }
        } else {
            state.dehydration_ticks = 0;
        }
    }

    if let Some(amount) = damage {
        game.hurt_player_by("minecraft:starve", amount);
    }
}

/// Игрок возродился: сбрасываем жажду и таймеры только этого игрока.
pub fn on_player_respawned(
    _game: &mut crate::game::Game<'_>,
    player: u128,
    _name: &str,
) {
    players().insert(player, ThirstState::default());
}

/// Окончание использования предмета (серверный хук): пополняем жажду
/// обычной бутылкой воды, ломтиком арбуза или тушёными грибами.
pub fn on_use_item_finish(game: &mut crate::game::Game<'_>, stack: &ItemStack) {
    if game.mode != GameMode::Survival || game.player.is_none() {
        return;
    }

    let (amount, saturation_bonus) = match &*stack.item {
        // Только обычная бутылка воды, не вредные/лечебные/пользовательские зелья.
        "minecraft:potion" if stack.potion() == Some("minecraft:water") => (8, 1.0),
        // Ломтик арбуза.
        "minecraft:melon_slice" => (3, 0.25),
        // Тушёные грибы.
        "minecraft:mushroom_stew" | "minecraft:suspicious_stew" => (6, 0.5),
        _ => return,
    };

    let player_id = game.native_acting_id();
    let mut map = players();
    let state = map.entry(player_id).or_default();
    state.restore(amount, saturation_bonus);
}

/// Правый клик по воде пустой рукой: игрок пьёт и восстанавливает жажду.
pub fn on_right_click_block(
    game: &mut crate::game::Game<'_>,
    pos: [i32; 3],
    canceled: &mut bool,
) {
    if game.mode != GameMode::Survival || game.player.is_none() {
        return;
    }
    if game.player.as_ref().is_some_and(|p| p.health.health() <= 0.0) {
        return;
    }
    if game.held().is_some() {
        return;
    }

    let is_water = {
        let state = game.world.block(pos[0], pos[1], pos[2]);
        let facts = game.res.facts().get(state);
        facts.fluid == horizon_client::blocks::Fluid::Water || facts.waterlogged
    };
    if !is_water {
        return;
    }

    let player_id = game.native_acting_id();
    let now = Instant::now();
    let mut map = players();
    let state = map.entry(player_id).or_default();
    if state
        .last_drink_at
        .is_some_and(|at| now.saturating_duration_since(at) < DRINK_COOLDOWN)
    {
        return;
    }
    if state.restore(DRINK_THIRST, DRINK_SATURATION) {
        state.last_drink_at = Some(now);
        mark_active(state);
        drop(map);
        game.swing_arm();
        *canceled = true;
    }
}

const DROPLET_PATTERN: [&str; 9] = [
    "....#....",
    "...#w#...",
    "..#www#..",
    "..#www#..",
    ".#wwwww#.",
    ".#wwwww#.",
    ".#wwwww#.",
    "..#www#..",
    "...###...",
];

/// Рисует одну каплю 9x9: 0 — пустая, 1 — половина, 2 — полная.
fn draw_droplet(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32, kind: u8) {
    let droplet_outline = rgba(15, 45, 85, 255);
    let droplet_water = rgba(54, 169, 255, 255);
    let droplet_highlight = rgba(190, 235, 255, 255);
    let droplet_empty = rgba(28, 43, 67, 255);
    for (row, line) in DROPLET_PATTERN.iter().enumerate() {
        let mut run_start: Option<(usize, u32)> = None;
        for (col, ch) in line.chars().enumerate() {
            let color = match ch {
                '#' => Some(droplet_outline),
                'w' => match kind {
                    2 => {
                        let shine = (row == 4 && (col == 2 || col == 3))
                            || (row == 5 && col == 2);
                        if shine {
                            Some(droplet_highlight)
                        } else {
                            Some(droplet_water)
                        }
                    }
                    1 => {
                        if col <= 4 {
                            Some(droplet_water)
                        } else {
                            Some(droplet_empty)
                        }
                    }
                    _ => Some(droplet_empty),
                },
                _ => None,
            };
            match (run_start, color) {
                (Some((start, prev)), Some(next)) if prev == next => {
                    run_start = Some((start, prev));
                }
                (Some((start, prev)), next) => {
                    batch.fill(
                        atlas,
                        x + start as f32,
                        y + row as f32,
                        (col - start) as f32,
                        1.0,
                        prev,
                    );
                    run_start = next.map(|c| (col, c));
                }
                (None, Some(next)) => run_start = Some((col, next)),
                (None, None) => {}
            }
        }
        if let Some((start, color)) = run_start {
            batch.fill(
                atlas,
                x + start as f32,
                y + row as f32,
                (9 - start) as f32,
                1.0,
                color,
            );
        }
    }
}

/// HUD-слой после ванильных полос: рисуем 10 капель 9x9 над шкалой голода
/// справа, выровненными по её сетке. Под водой строка пузырьков сдвигает
/// капли ещё на 10 пикселей вверх. В слишком маленьком окне слой скрывается,
/// чтобы не наезжать на голод/пузырьки.
pub fn on_gui_layer_post(
    game: &mut crate::game::Game<'_>,
    layer: &str,
    batch: &mut HudBatch,
) {
    if layer != "minecraft:player_health" || game.mode != GameMode::Survival {
        return;
    }
    if game.player.is_none() {
        return;
    }

    let player_id = game.native_acting_id();
    let bubbles_shown = match game.player.as_ref() {
        Some(player) => {
            player.is_eye_in_fluid(horizon_client::motion::WATER) || player.air < 300
        }
        None => false,
    };

    let top = batch.height - 39.0 - 10.0 - if bubbles_shown { 10.0 } else { 0.0 };
    if top < 0.0 || batch.width < 190.0 || batch.height < 60.0 {
        return;
    }

    let state = display_state(game, player_id);
    let current = state.map(|s| s.thirst()).unwrap_or(INITIAL_THIRST);
    let atlas = &game.gui.atlas;
    let center_x = (batch.width * 0.5).floor();
    let drop_anim_elapsed = state.and_then(|s| s.last_drop_at).and_then(|at| {
        let elapsed = at.elapsed().as_millis() as u64;
        (elapsed < DROP_ANIM_TOTAL_MS).then_some(elapsed)
    });

    // n = 0 — правая капля (заполняется дольше всех), n = 9 — левая:
    // шкала убывает слева направо, как иконки голода.
    for n in 0..10 {
        let points = current - (n as i32) * 2;
        let kind = if points >= 2 {
            2
        } else if points == 1 {
            1
        } else {
            0
        };
        let mut x = center_x + 82.0 - (n as f32) * 8.0;
        let mut y = top;
        if let Some(elapsed) = drop_anim_elapsed {
            // Капли слева направо подпрыгивают и слегка трясутся одна за другой.
            let delay = (9 - n as u64) * DROP_ANIM_STAGGER_MS;
            if elapsed >= delay {
                let step = ((elapsed - delay) / DROP_ANIM_STEP_MS) as usize;
                if step < DROP_ANIM_BOUNCE.len() {
                    x += DROP_ANIM_SHAKE[step];
                    y += DROP_ANIM_BOUNCE[step];
                }
            }
        }
        draw_droplet(batch, atlas, x, y, kind);
    }
}
