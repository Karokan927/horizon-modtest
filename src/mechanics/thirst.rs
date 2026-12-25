use horizon_client::command::args::GameMode;
use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_client::items::ItemStack;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

// Уровень жажды 0..20 (10 капель по 2 единицы) и запас насыщения 0..6.
const MAX_THIRST: i32 = 20;
const MAX_SATURATION: f32 = 6.0;

// Одна единица жажды расходуется раз в 30 секунд в покое; бег ускоряет
// расход в 1.3 раза. Насыщение тратится постепенно и откладывает жажду.
const BASE_DRAIN_TICKS: f32 = 400.0;
const SPRINT_DRAIN_MULTIPLIER: f32 = 1.5;
const DEHYDRATION_INTERVAL: u32 = 80; // 4 секунды между ударами обезвоживания
const DEHYDRATION_DAMAGE: f32 = 1.0;
const DEHYDRATION_MIN_HEALTH: f32 = 1.0;

const INITIAL_THIRST: i32 = MAX_THIRST;
// Нулевой стартовый запас, чтобы первая же капля уменьшалась без скрытой задержки.
const INITIAL_SATURATION: f32 = 0.0;

// Глоток воды по правому клику по воде (пустой рукой): половина капли
// жажды, без насыщения.
const DRINK_THIRST: i32 = 1;
const DRINK_SATURATION: f32 = 0.0;
const DRINK_COOLDOWN: Duration = Duration::from_millis(1000);

// Кожаная фляга: 6 глотков, шкала прочности показывает остаток.
// Когда заряд кончается, фляга наполняется заново правым кликом по воде.
const FLASK_ITEM: &str = "recipes:leather_flask";
const FLASK_MAX_USES: u32 = 6;
const FLASK_DRINK_THIRST: i32 = 6;
const FLASK_DRINK_SATURATION: f32 = 1.0;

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
    drain_progress: f32,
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
            drain_progress: 0.0,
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

    /// Списывает одну единицу жажды.
    /// Возвращает true, если видимая шкала жажды действительно уменьшилась.
    fn drain_one(&mut self) -> bool {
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

    /// Fried/dry food takes away saturation; with no saturation left it
    /// costs one droplet (2 units) of thirst instead.
    fn consume_dry(&mut self, saturation_cost: f32, now: Instant) {
        let saturation = self.saturation();
        if saturation > 0.0 {
            self.set_saturation((saturation - saturation_cost.max(0.0)).max(0.0));
        } else {
            let before = self.thirst();
            self.thirst = (before - 2).clamp(0, MAX_THIRST);
            if self.thirst < before {
                self.last_drop_at = Some(now);
            }
        }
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

/// Ключ состояния игрока: сначала точный UUID, затем UUID уровня, затем
/// единственная/самая свежая запись (singleplayer и несовпадение UUID).
fn state_key(game: &crate::game::Game<'_>, acting: u128) -> u128 {
    let map = players();
    if map.contains_key(&acting) {
        return acting;
    }
    if let Some(local) = game
        .level
        .player_uuid
        .map(horizon_client::lan::playerdata::ints_uuid)
        && map.contains_key(&local)
    {
        return local;
    }
    if map.len() == 1
        && let Some(key) = map.keys().next()
    {
        return *key;
    }
    map.iter()
        .max_by_key(|(_, state)| state.last_active)
        .map(|(key, _)| *key)
        .unwrap_or(acting)
}

/// Состояние для HUD по тому же ключу, что и обновления жажды.
fn display_state(game: &crate::game::Game<'_>, acting: u128) -> Option<ThirstState> {
    let key = state_key(game, acting);
    players().get(&key).copied()
}

/// Очистка состояния при закрытии/смене мира. При успешном открытии
/// загруженные из файла состояния игроков не трогаем.
pub fn on_world_lifecycle(phase: crate::mod_api::WorldPhase) {
    use crate::mod_api::WorldPhase;
    if matches!(
        phase,
        WorldPhase::WorldOpenFailed
            | WorldPhase::WorldCloseFinal
            | WorldPhase::WorldCloseFailed
    ) {
        players().clear();
    }
}

/// Имя файла состояния игрока в `players/data`: `<uuid>.thirst`.
fn state_file(directory: &std::path::Path, player: u128) -> std::path::PathBuf {
    directory.join(format!("{}.thirst", uuid_string(player)))
}

/// Каноническая запись UUID `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
fn uuid_string(uuid: u128) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (uuid >> 96) as u32,
        (uuid >> 80) as u16,
        (uuid >> 64) as u16,
        (uuid >> 48) as u16,
        uuid & 0x0000_ffff_ffff_ffff,
    )
}

/// Игрок сохраняется в файл мира: записываем его жажду, насыщение и таймеры,
/// чтобы после перезахода состояние восстановилось.
pub fn on_player_save_to_file(player: u128, directory: &std::path::Path) {
    let state = match players().get(&player).copied() {
        Some(state) => state,
        None => return,
    };
    let drain_progress = if state.drain_progress.is_finite() {
        state.drain_progress
    } else {
        0.0
    };
    let contents = format!(
        "{}\n{}\n{}\n{}\n",
        state.thirst(),
        state.saturation(),
        drain_progress,
        state.dehydration_ticks,
    );
    let _ = std::fs::create_dir_all(directory);
    let _ = std::fs::write(state_file(directory, player), contents);
}

/// Игрок загружается из файла мира: восстанавливаем сохранённое состояние,
/// если файл существует и корректен. Таймеры анимации/кулдауна сбрасываем.
pub fn on_player_load_from_file(player: u128, directory: &std::path::Path) {
    let mut state = std::fs::read_to_string(state_file(directory, player))
        .ok()
        .and_then(|contents| parse_state(&contents))
        .unwrap_or_default();
    mark_active(&mut state);
    players().insert(player, state);
}

fn parse_state(contents: &str) -> Option<ThirstState> {
    let mut lines = contents.lines();
    let thirst = lines.next()?.trim().parse::<i32>().ok()?;
    let saturation = lines
        .next()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(INITIAL_SATURATION);
    let drain_progress = lines
        .next()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(0.0);
    let dehydration_ticks = lines
        .next()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(0);

    let mut state = ThirstState::default();
    state.thirst = thirst.clamp(0, MAX_THIRST);
    state.set_saturation(saturation);
    state.drain_progress = if drain_progress.is_finite() {
        drain_progress.clamp(0.0, BASE_DRAIN_TICKS)
    } else {
        0.0
    };
    state.dehydration_ticks = dehydration_ticks.min(DEHYDRATION_INTERVAL);
    Some(state)
}

/// Серверный тик игрока: жажда тратится только в Survival, при нуле
/// периодически наносится урон обезвоживания (не опуская здоровье ниже 1 HP).
pub fn on_player_tick(game: &mut crate::game::Game<'_>) {
    if game.mode != GameMode::Survival {
        return;
    }

    if game.player.is_none() {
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

        let rate = if sprinting {
            SPRINT_DRAIN_MULTIPLIER
        } else {
            1.0
        };
        let saturation = state.saturation();
        if saturation > 0.0 {
            // Насыщение расходуется постепенно и полностью откладывает
            // уменьшение жажды, пока не закончится.
            let used = (rate / BASE_DRAIN_TICKS).min(saturation);
            state.set_saturation(saturation - used);
        } else {
            state.drain_progress += rate;
            if state.drain_progress >= BASE_DRAIN_TICKS {
                state.drain_progress -= BASE_DRAIN_TICKS;
                if state.drain_one() {
                    state.last_drop_at = Some(now);
                }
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

/// Жажда (в единицах шкалы 0..20, капля = 2 единицы) и насыщение для еды
/// и питья. Неизвестная еда получает значения из своего food-компонента.
fn consumable_values(
    game: &crate::game::Game<'_>,
    stack: &ItemStack,
) -> Option<(i32, f32)> {
    match &*stack.item {
        // Все зелья и бутылочки: 3 капли жажды.
        "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion" => {
            Some((6, 0.0))
        }
        "minecraft:honey_bottle" => Some((6, 1.0)),
        "minecraft:milk_bucket" => Some((4, 1.0)),

        // Фрукты и овощи: сочные, дают немного насыщения.
        "minecraft:melon_slice" => Some((3, 1.0)),
        "minecraft:apple" => Some((2, 0.8)),
        "minecraft:golden_apple" => Some((4, 2.0)),
        "minecraft:enchanted_golden_apple" => Some((6, 3.0)),
        "minecraft:sweet_berries" | "minecraft:glow_berries" => Some((2, 0.4)),
        "minecraft:chorus_fruit" => Some((2, 0.5)),
        "minecraft:carrot" => Some((2, 0.5)),
        "minecraft:golden_carrot" => Some((3, 1.2)),
        "minecraft:potato" => Some((1, 0.3)),
        "minecraft:baked_potato" => Some((2, 0.8)),
        "minecraft:poisonous_potato" => Some((1, 0.1)),
        "minecraft:beetroot" => Some((1, 0.4)),
        "minecraft:dried_kelp" => Some((1, 0.5)),

        // Супы и тушёные блюда хорошо утоляют жажду.
        "minecraft:mushroom_stew" => Some((4, 2.0)),
        "minecraft:suspicious_stew" => Some((3, 1.0)),
        "minecraft:rabbit_stew" => Some((5, 2.5)),
        "minecraft:beetroot_soup" => Some((5, 2.5)),

        // Хлеб и выпечка: мало воды, немного насыщения.
        "minecraft:bread" => Some((1, 0.8)),
        "minecraft:cookie" => Some((1, 0.2)),
        "minecraft:pumpkin_pie" => Some((2, 1.0)),
        "minecraft:cake" => Some((1, 0.4)),

        // Сырое мясо: немного сочнее готового.
        "minecraft:beef" | "minecraft:porkchop" | "minecraft:mutton"
        | "minecraft:chicken" | "minecraft:rabbit" => Some((1, 0.2)),

        // Рыба немного сочнее мяса.
        "minecraft:cooked_cod" | "minecraft:cooked_salmon" => Some((2, 1.0)),
        "minecraft:cod" | "minecraft:salmon" | "minecraft:tropical_fish" => Some((2, 0.5)),
        "minecraft:pufferfish" | "minecraft:rotten_flesh" | "minecraft:spider_eye" => {
            Some((1, 0.1))
        }

        _ => {
            let (nutrition, saturation_modifier) =
                game.res.items().get(&stack.item)?.food?;
            let thirst = ((nutrition + 1) / 2).max(1) as i32;
            let saturation =
                ((nutrition as f32) * saturation_modifier * 0.2).clamp(0.2, 4.0);
            Some((thirst, saturation))
        }
    }
}

/// Fried and dry foods: how much saturation eating them takes away instead
/// of restoring it.
fn dry_food_saturation_cost(item: &str) -> Option<f32> {
    match item {
        "minecraft:cooked_beef" | "minecraft:cooked_porkchop" | "minecraft:cooked_mutton"
        | "minecraft:cooked_chicken" | "minecraft:cooked_rabbit" => Some(0.5),
        "minecraft:cooked_cod" | "minecraft:cooked_salmon" => Some(1.0),
        "minecraft:baked_potato" | "minecraft:bread" => Some(0.8),
        "minecraft:cookie" => Some(0.2),
        "minecraft:dried_kelp" => Some(0.5),
        "minecraft:pumpkin_pie" => Some(1.0),
        "minecraft:cake" => Some(0.4),
        _ => None,
    }
}

/// Кожаная фляга ли это.
fn is_leather_flask(stack: &ItemStack) -> bool {
    &*stack.item == FLASK_ITEM
}

/// Сколько глотков осталось в фляге (0..=FLASK_MAX_USES).
fn flask_remaining_uses(stack: &ItemStack) -> u32 {
    FLASK_MAX_USES.saturating_sub(stack.damage.min(FLASK_MAX_USES))
}

/// Полна ли фляга хотя бы на один глоток.
fn flask_is_filled(stack: &ItemStack) -> bool {
    flask_remaining_uses(stack) > 0
}

/// Устанавливает остаток глотков и синхронизирует полоску прочности.
fn set_flask_remaining(stack: &mut ItemStack, remaining: u32) {
    let remaining = remaining.min(FLASK_MAX_USES);
    stack.damage = FLASK_MAX_USES - remaining;
}

/// Блок в позиции содержит воду (или воду внутри, как у водорослей).
fn block_is_water(game: &crate::game::Game<'_>, pos: [i32; 3]) -> bool {
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let facts = game.res.facts().get(state);
    facts.fluid == horizon_client::blocks::Fluid::Water || facts.waterlogged
}

/// Наполняет пустую флягу в руке. Возвращает true, если фляга была наполнена.
fn fill_held_flask(game: &mut crate::game::Game<'_>) -> bool {
    let Some(held) = game.held_mut().as_mut() else {
        return false;
    };
    if !is_leather_flask(held) || flask_remaining_uses(held) >= FLASK_MAX_USES {
        return false;
    }
    set_flask_remaining(held, FLASK_MAX_USES);
    true
}

/// Списывает один глоток из фляги в руке после успешного питья.
fn consume_held_flask_use(game: &mut crate::game::Game<'_>) {
    if let Some(held) = game.held_mut().as_mut()
        && is_leather_flask(held)
    {
        let remaining = flask_remaining_uses(held);
        if remaining > 0 {
            set_flask_remaining(held, remaining - 1);
        }
    }
}

/// Окончание использования предмета (серверный хук): вся еда и питьё
/// пополняют жажду и/или запас насыщения, а жареная/сухая еда его списывает.
pub fn on_use_item_finish(game: &mut crate::game::Game<'_>, stack: &ItemStack) {
    if game.mode != GameMode::Survival || game.player.is_none() {
        return;
    }

    let player_id = game.native_acting_id();
    let key = state_key(game, player_id);
    let mut map = players();
    let state = map.entry(key).or_default();
    if let Some(cost) = dry_food_saturation_cost(&*stack.item) {
        state.consume_dry(cost, Instant::now());
        return;
    }

    let Some((amount, saturation_bonus)) = consumable_values(game, stack) else {
        return;
    };
    state.restore(amount, saturation_bonus);
}

/// Глоток с проверкой кулдауна и пополнением жажды. Возвращает true,
/// если глоток удался (тогда вызывающий запускает замах рукой).
fn try_drink_with(
    game: &mut crate::game::Game<'_>,
    amount: i32,
    saturation_bonus: f32,
) -> bool {
    let acting = game.native_acting_id();
    let now = Instant::now();
    let key = state_key(game, acting);
    let mut map = players();
    let state = map.entry(key).or_default();
    if state
        .last_drink_at
        .is_some_and(|at| now.saturating_duration_since(at) < DRINK_COOLDOWN)
    {
        return false;
    }
    if !state.restore(amount, saturation_bonus) {
        return false;
    }
    state.last_drink_at = Some(now);
    mark_active(state);
    true
}

/// Общий глоток воды: проверяет кулдаун и пополняет жажду. Возвращает true,
/// если глоток удался (тогда вызывающий запускает замах рукой).
fn try_drink(game: &mut crate::game::Game<'_>) -> bool {
    try_drink_with(game, DRINK_THIRST, DRINK_SATURATION)
}

/// Глоток из полной кожаной фляги.
fn try_flask_drink(game: &mut crate::game::Game<'_>) -> bool {
    try_drink_with(game, FLASK_DRINK_THIRST, FLASK_DRINK_SATURATION)
}

/// Правый клик по блоку с водой пустой рукой: игрок пьёт и восстанавливает
/// жажду (запасной путь, когда клик дошёл до серверного хука блока).
/// Пустая кожаная фляга в руке наполняется водой.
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
    if !block_is_water(game, pos) {
        return;
    }

    if game.held().is_some() {
        let is_flask = game.held().is_some_and(is_leather_flask);
        if is_flask && fill_held_flask(game) {
            game.swing_arm();
            *canceled = true;
        }
        return;
    }

    if try_drink(game) {
        game.swing_arm();
        *canceled = true;
    }
}

/// Использование кожаной фляги по блоку: пустая фляга наполняется из воды,
/// полная выпивается и снова становится пустой.
pub fn on_use_item_on(
    game: &mut crate::game::Game<'_>,
    stack: &ItemStack,
    pos: [i32; 3],
    claimed: &mut bool,
) {
    if *claimed
        || game.mode != GameMode::Survival
        || game.player.is_none()
        || game.player.as_ref().is_some_and(|p| p.health.health() <= 0.0)
        || !is_leather_flask(stack)
    {
        return;
    }

    if block_is_water(game, pos) && fill_held_flask(game) {
        *claimed = true;
        return;
    }

    if flask_is_filled(stack) {
        if try_flask_drink(game) {
            consume_held_flask_use(game);
        }
        *claimed = true;
    }
}

/// Использование кожаной фляги в воздухе (или когда блок не перехватил
/// клик): полная фляга выпивается, пустая наполняется, если игрок смотрит
/// на воду.
pub fn on_use_item(
    game: &mut crate::game::Game<'_>,
    stack: &ItemStack,
    claimed: &mut bool,
) {
    if *claimed
        || game.mode != GameMode::Survival
        || game.player.is_none()
        || game.player.as_ref().is_some_and(|p| p.health.health() <= 0.0)
        || !is_leather_flask(stack)
    {
        return;
    }

    if aimed_water(game) && fill_held_flask(game) {
        *claimed = true;
    } else if flask_is_filled(stack) {
        if try_flask_drink(game) {
            consume_held_flask_use(game);
        }
        *claimed = true;
    }
}

/// Смотрит ли игрок на воду (или блок с водой) в пределах досягаемости,
/// не перекрытую твёрдым блоком.
fn aimed_water(game: &crate::game::Game<'_>) -> bool {
    let Some((origin, dir)) = game.aim() else {
        return false;
    };
    let reach = game.reach().max(1.0);
    let limit = match game.pick() {
        Some(hit) => {
            let state = game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
            if game.res.facts().get(state).waterlogged {
                return true;
            }
            let d: [f64; 3] = std::array::from_fn(|i| hit.point[i] - origin[i]);
            d.iter().map(|v| v * v).sum::<f64>().sqrt()
        }
        None => reach,
    };
    let mut t = 0.0;
    while t <= limit {
        let b = [
            (origin[0] + dir[0] * t).floor() as i32,
            (origin[1] + dir[1] * t).floor() as i32,
            (origin[2] + dir[2] * t).floor() as i32,
        ];
        let state = game.world.block(b[0], b[1], b[2]);
        let facts = game.res.facts().get(state);
        if facts.fluid == horizon_client::blocks::Fluid::Water || facts.waterlogged {
            return true;
        }
        t += 0.05;
    }
    false
}

/// Нажатие клавиши взаимодействия: ПКМ пустой рукой по воде — глоток воды
/// с замахом рукой. Клик отменяется на месте (до отправки на сервер), а
/// `swing_hand` остаётся true, поэтому игра проигрывает обычный взмах.
pub fn on_interaction_key(
    game: &mut crate::game::Game<'_>,
    button: i32,
    key_mapping: &str,
    hand: horizon_client::first_person::Hand,
    swing_hand: &mut bool,
    canceled: &mut bool,
) {
    if button != 1 || key_mapping != "key.use" || *canceled {
        return;
    }
    if game.mode != GameMode::Survival || game.player.is_none() {
        return;
    }
    if game.player.as_ref().is_some_and(|p| p.health.health() <= 0.0) {
        return;
    }
    let hand_empty = match hand {
        horizon_client::first_person::Hand::Main => game.inventory[game.selected].is_none(),
        horizon_client::first_person::Hand::Off => game.offhand.is_none(),
    };
    if !hand_empty || !aimed_water(game) {
        return;
    }
    if try_drink(game) {
        *swing_hand = true;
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
                        // Пустеет слева: при уменьшении шкалы вода остаётся справа.
                        if col >= 4 {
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
