use horizon_client::hud::{HudBatch, rgba};
use horizon_client::items::ItemStack;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub static ENABLED: AtomicBool = AtomicBool::new(true);
static INITIALIZED: AtomicBool = AtomicBool::new(false);

static LEFT_PANEL_OPEN: AtomicBool = AtomicBool::new(false);
static FREE_MODE: AtomicBool = AtomicBool::new(false);

static SHOWN_ITEMS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CURRENT_QUERY: Mutex<String> = Mutex::new(String::new());
static OWN_TOOLTIP: AtomicBool = AtomicBool::new(false);

struct PendingGive {
    uuid: u128,
    item: String,
    count: u32,
}
// Requests from the window's panel are handed to the authoritative server
// tick, which gives real items to the player's server-side inventory.
static PENDING_GIVE: Mutex<Vec<PendingGive>> = Mutex::new(Vec::new());



#[derive(Clone)]
struct CenterRecipe {
    station_item: &'static str,
    station_name: &'static str,
    width: usize,
    height: usize,
    slots: Vec<Vec<(String, u32)>>,
    results: Vec<(String, u32)>,
    book_id: i32,
    crafting: bool,
    shapeless: bool,
}

#[derive(Default)]
struct RecipeModalState {
    history: Vec<(String, Vec<CenterRecipe>, usize)>,
}
pub fn is_cursor_over_ui(game: &crate::game::Game<'_>, batch: &HudBatch, x: f32, y: f32) -> bool {
    if !ENABLED.load(Ordering::Relaxed) {
        return false;
    }
    let over_left = LEFT_PANEL_OPEN.load(Ordering::Relaxed)
        && inside((x, y), left_panel_rect(game, batch));
    let over_modal = RECIPE_MODAL
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|m| !m.history.is_empty()))
        .unwrap_or(false)
        && inside((x, y), center_modal_rect(batch));
    over_left || over_modal
}
pub fn on_screen_mouse_pre(game: &crate::game::Game<'_>, button: i32, canceled: &mut bool) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(r) = game.renderer.as_ref() else {
        return;
    };
    let batch = HudBatch::new([r.config.width, r.config.height]);
    if is_cursor_over_ui(game, &batch, game.cursor.0, game.cursor.1) {
        *canceled = true;
        // GLFW_MOUSE_BUTTON_LEFT = 0, GLFW_MOUSE_BUTTON_RIGHT = 1
        let code = if button == 1 { 2 } else { 1 };
        PENDING_CLICK.store(code, Ordering::Relaxed);
    }
}
pub fn on_screen_mouse_release_pre(game: &crate::game::Game<'_>, canceled: &mut bool) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(r) = game.renderer.as_ref() else {
        return;
    };
    let batch = HudBatch::new([r.config.width, r.config.height]);
    if is_cursor_over_ui(game, &batch, game.cursor.0, game.cursor.1) {
        *canceled = true;
    }
}
pub fn on_tooltip_render_pre(
    game: &crate::game::Game<'_>,
    batch: &HudBatch,
    x: f32,
    y: f32,
    cancel: &mut bool,
) {
    if OWN_TOOLTIP.load(Ordering::Relaxed) {
        return;
    }
    if is_cursor_over_ui(game, batch, x, y) {
        *cancel = true;
    }
}


static RECIPE_MODAL: Mutex<Option<RecipeModalState>> = Mutex::new(None);

fn refresh_panel(game: &mut crate::game::Game<'_>) {
    let Some(tables) = game.made_recipes() else {
        return;
    };

    let query = CURRENT_QUERY.lock().unwrap().to_lowercase();
    let mut stacks = Vec::new();
    let mut shown_ids = Vec::new();

    for item in &tables.items {
        if item.id == "minecraft:air" {
            continue;
        }
        let matches = query.is_empty()
            || item.name.to_lowercase().contains(&query)
            || item.id.to_lowercase().contains(&query);

        if matches {
            shown_ids.push(item.id.clone());
            stacks.push(crate::mod_api::NativeStack {
                item: item.id.clone(),
                count: 1,
                components: String::new(),
            });
        }
    }

    *SHOWN_ITEMS.lock().unwrap() = shown_ids;
    game.native_panel_items("recipes", stacks);
}

use std::sync::atomic::AtomicU32;
static PLAYING_TICKS: AtomicU32 = AtomicU32::new(0);
use std::sync::atomic::AtomicU8;
// 0 = нет клика, 1 = ЛКМ, 2 = ПКМ
static PENDING_CLICK: AtomicU8 = AtomicU8::new(0);


fn make_give_stack(item: &str, count: u32) -> ItemStack {
    ItemStack {
        item: item.into(),
        count,
        damage: 0,
        extra: None,
    }
}

fn drain_pending_gives(game: &mut crate::game::Game<'_>) {
    let pending: Vec<PendingGive> = {
        let Ok(mut queue) = PENDING_GIVE.lock() else {
            return;
        };
        if queue.is_empty() {
            return;
        }
        std::mem::take(&mut *queue)
    };

    let acting = game.native_acting_id();
    // An integrated server runs the world as a guest (the owner) and has no
    // host player of its own, so `self.player` is None here. `native_give_stack`
    // can still deliver to a guest by UUID; when only one guest is online
    // (singleplayer), it is also a safe fallback if the window's UUID differs
    // from the guest record's.
    let sole_guest = {
        let players = game.native_server_players();
        if players.len() == 1 {
            Some(players[0].uuid)
        } else {
            None
        }
    };

    for request in pending {
        let count = request.count.max(1);
        let mut candidates: Vec<u128> = Vec::with_capacity(3);
        candidates.push(request.uuid);
        if acting != request.uuid {
            candidates.push(acting);
        }
        if let Some(uuid) = sole_guest
            && !candidates.contains(&uuid)
        {
            candidates.push(uuid);
        }

        for uuid in candidates {
            let stack = make_give_stack(&request.item, count);
            match game.native_give_stack(uuid, stack) {
                None => break,
                // Part of the stack was delivered (inventory is nearly full):
                // do not hand the remainder to another player.
                Some(rest) if rest.count < count => break,
                Some(_) => continue,
            }
        }
    }
}

pub fn on_tick(game: &mut crate::game::Game<'_>) {
    // Server-side Game: only deliver panel give requests. UI state, clicks and
    // the panel itself belong to the window's Game.
    if !game.native_window() {
        drain_pending_gives(game);
        return;
    }

    let click = PENDING_CLICK.swap(0, Ordering::Relaxed);
    if click != 0 {
        let _ = on_mouse_press(game, click == 2);
    }

    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }

    if game.screen == crate::game::Screen::Playing {
        // Закрываем окно только если игрок действительно в игре больше 3 тиков (а не в момент клика)
        if PLAYING_TICKS.fetch_add(1, Ordering::Relaxed) > 3 {
            if let Ok(mut guard) = RECIPE_MODAL.lock()
                && let Some(modal) = guard.as_mut()
            {
                modal.history.clear();
            }
            LEFT_PANEL_OPEN.store(false, Ordering::Relaxed);
        }
    } else {
        PLAYING_TICKS.store(0, Ordering::Relaxed);
    }

    if !INITIALIZED.load(Ordering::Relaxed) && game.made_recipes().is_some() {
        INITIALIZED.store(true, Ordering::Relaxed);
        refresh_panel(game);
    }
}




pub fn on_panel_event(
    game: &mut crate::game::Game<'_>,
    mod_id: &str,
    event: &crate::mod_api::NativePanelEvent,
) {
    if !ENABLED.load(Ordering::Relaxed) || mod_id != "recipes" {
        return;
    }

    match event {
        crate::mod_api::NativePanelEvent::Search(query) => {
            *CURRENT_QUERY.lock().unwrap() = query.clone();
            refresh_panel(game);
        }
        crate::mod_api::NativePanelEvent::Clicked { index, right } => {
            let item_id = SHOWN_ITEMS
                .lock()
                .unwrap()
                .get(*index as usize)
                .cloned();

            if let Some(id) = item_id {
                if *right {
                    open_recipe_for_item(game, &id, false);
                } else if FREE_MODE.load(Ordering::Relaxed) {
                    let max_stack = game.items().get(&id).map_or(64, |i| i.max_stack);
                    let count = if game.has_shift_down() { max_stack } else { 1 };
                    // The window's own profile UUID is what the integrated /
                    // dedicated server records for this guest; the level's
                    // fallback UUID can differ from it in single player.
                    let remote_uuid = game.remote.as_ref().map(|r| r.profile());
                    let uuid = remote_uuid.unwrap_or_else(|| game.native_acting_id());
                    if let Ok(mut queue) = PENDING_GIVE.lock() {
                        queue.push(PendingGive { uuid, item: id, count });
                    }
                    game.audio
                        .play("minecraft:entity.item.pickup", None, 0.2, 1.8);
                }
            }
        }
        _ => {}
    }
}

fn open_recipe_for_item(game: &mut crate::game::Game<'_>, target_id: &str, push_history: bool) {
    let Some(tables) = game.made_recipes() else {
        return;
    };

    let Some(target_idx) = tables.items.iter().position(|it| it.id == target_id) else {
        return;
    };
    let target_idx = target_idx as u32;
    let title = tables.items[target_idx as usize].name.clone();

    let mut found = Vec::new();
    for recipe in &tables.recipes {
        if !recipe.results.iter().any(|r| r.item == target_idx) {
            continue;
        }

        use crate::game::native_hooks::NativeRecipeKind as Kind;
        let (station_item, station_name) = match recipe.kind {
            Kind::CraftingShaped | Kind::CraftingShapeless => ("minecraft:crafting_table", "Верстак"),
            Kind::Smelting => ("minecraft:furnace", "Печь"),
            Kind::Blasting => ("minecraft:blast_furnace", "Плавильня"),
            Kind::Smoking => ("minecraft:smoker", "Коптильня"),
            Kind::Campfire => ("minecraft:campfire", "Костёр"),
            Kind::Stonecutting => ("minecraft:stonecutter", "Камнерез"),
            Kind::Smithing => ("minecraft:smithing_table", "Кузнечный стол"),
            Kind::Brewing => ("minecraft:brewing_stand", "Зельеварка"),
            _ => ("minecraft:crafting_table", "Крафт"),
        };

        let slots: Vec<Vec<(String, u32)>> = recipe
            .slots
            .iter()
            .map(|opts| {
                opts.iter()
                    .filter_map(|st| {
                        tables
                            .items
                            .get(st.item as usize)
                            .map(|it| (it.id.clone(), st.count))
                    })
                    .collect()
            })
            .collect();

        let results: Vec<(String, u32)> = recipe
            .results
            .iter()
            .filter_map(|st| {
                tables
                    .items
                    .get(st.item as usize)
                    .map(|it| (it.id.clone(), st.count))
            })
            .collect();

        let crafting = matches!(
            recipe.kind,
            Kind::CraftingShaped | Kind::CraftingShapeless
        );
        let shapeless = matches!(recipe.kind, Kind::CraftingShapeless);
        let (width, height) = if shapeless {
            let n = slots.len().max(1);
            let w = n.min(3);
            (w, (n + w - 1) / w)
        } else {
            (
                (recipe.width as usize).max(1),
                (recipe.height as usize).max(1),
            )
        };

        found.push(CenterRecipe {
            station_item,
            station_name,
            width,
            height,
            slots,
            results,
            book_id: recipe.book_id,
            crafting,
            shapeless,
        });
    }

    if found.is_empty() {
        return;
    }

    let mut guard = RECIPE_MODAL.lock().unwrap();
    let modal = guard.get_or_insert_with(RecipeModalState::default);
    if !push_history {
        modal.history.clear();
    }
    modal.history.push((title, found, 0));
}

fn settings_gear_rect(game: &crate::game::Game<'_>, batch: &HudBatch) -> Option<[f32; 4]> {
    let image = game.container_image(batch);
    let left = if game.screen == crate::game::Screen::Creative {
        crate::game::Game::creative_origin(batch).0 + 198.0 + 8.0
    } else {
        (image.left + image.width) as f32 + 8.0
    };
    let (width, height) = game
        .renderer
        .as_ref()
        .map_or((batch.width, batch.height), |r| {
            (
                (r.config.width as f32 / batch.scale).floor(),
                (r.config.height as f32 / batch.scale).floor(),
            )
        });
    let right = width - 6.0;
    let columns = (((right - left) / 18.0).floor().max(0.0) as usize).min(9);
    if columns < 2 {
        return None;
    }
    let grid_width = columns as f32 * 18.0;
    let x = right - grid_width;
    let search_w = grid_width - 20.0;
    Some([x + search_w, height - 26.0, 20.0, 20.0])
}

fn left_panel_rect(game: &crate::game::Game<'_>, batch: &HudBatch) -> [f32; 4] {
    let image = game.container_image(batch);
    let panel_w = 116.0;
    let panel_h = 110.0;
    let x = (image.left as f32 - panel_w - 6.0).max(4.0);
    let y = image.top as f32;
    [x, y, panel_w, panel_h]
}

fn center_modal_rect(batch: &HudBatch) -> [f32; 4] {
    let w = 240.0;
    let h = 170.0;
    let x = ((batch.width - w) / 2.0).floor();
    let y = ((batch.height - h) / 2.0).floor();
    [x, y, w, h]
}

fn plus_button_rect(mx: f32, my: f32) -> [f32; 4] {
    [mx + 148.0, my + 68.0, 20.0, 20.0]
}

fn inside(p: (f32, f32), [x, y, w, h]: [f32; 4]) -> bool {
    p.0 >= x && p.1 >= y && p.0 < x + w && p.1 < y + h
}

fn assign_ingredients(
    needs: &[Vec<(String, u32)>],
    idx: usize,
    have: &mut HashMap<String, u32>,
    budget: &mut u32,
) -> bool {
    if idx >= needs.len() {
        return true;
    }
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    for (id, count) in &needs[idx] {
        let need = (*count).max(1);
        let available = have.get(id).copied().unwrap_or(0);
        if available < need {
            continue;
        }
        if let Some(slot) = have.get_mut(id) {
            *slot = available - need;
        } else {
            continue;
        }
        if assign_ingredients(needs, idx + 1, have, budget) {
            return true;
        }
        if let Some(slot) = have.get_mut(id) {
            *slot = available;
        }
    }
    false
}

fn enough_resources(game: &crate::game::Game<'_>, rec: &CenterRecipe) -> bool {
    let mut have: HashMap<String, u32> = HashMap::new();
    for stack in game.inventory.iter().flatten() {
        *have.entry(stack.item.to_string()).or_insert(0) += stack.count;
    }
    let mut needs: Vec<Vec<(String, u32)>> = rec
        .slots
        .iter()
        .filter(|opts| !opts.is_empty())
        .map(|opts| {
            opts.iter()
                .map(|(id, count)| (id.clone(), (*count).max(1)))
                .collect()
        })
        .collect();
    needs.sort_by_key(|opts| opts.len());
    let mut budget = 20_000u32;
    assign_ingredients(&needs, 0, &mut have, &mut budget)
}

fn can_place_recipe(game: &crate::game::Game<'_>, rec: &CenterRecipe) -> bool {
    if !rec.crafting || rec.book_id < 0 || !game.mod_recipe_screen() {
        return false;
    }
    let grid = game.craft_size.max(1);
    if game.creative && grid != 3 {
        return false;
    }
    if rec.shapeless {
        let used = rec.slots.iter().filter(|opts| !opts.is_empty()).count();
        if used > grid * grid {
            return false;
        }
    } else if rec.width.max(1) > grid || rec.height.max(1) > grid {
        return false;
    }
    enough_resources(game, rec)
}

pub fn on_mouse_press(game: &mut crate::game::Game<'_>, right: bool) -> bool {
    if !ENABLED.load(Ordering::Relaxed)
        || !matches!(
            game.screen,
            crate::game::Screen::Inventory | crate::game::Screen::Creative
        )
    {
        return false;
    }

    let Some(r) = game.renderer.as_ref() else {
        return false;
    };
    let batch = HudBatch::new([r.config.width, r.config.height]);
    let cursor = game.cursor;



    if !right
        && let Some(gear) = settings_gear_rect(game, &batch)
        && inside(cursor, gear)
    {
        let prev = LEFT_PANEL_OPEN.load(Ordering::Relaxed);
        LEFT_PANEL_OPEN.store(!prev, Ordering::Relaxed);
        game.audio
            .play("minecraft:ui.button.click", None, 0.25, 1.0);
        return true;
    }

    if LEFT_PANEL_OPEN.load(Ordering::Relaxed) {
        let lp = left_panel_rect(game, &batch);
        let [lx, ly, lw, _lh] = lp;
        let btn_rect = [lx + 8.0, ly + 24.0, lw - 16.0, 20.0];
        if !right && inside(cursor, btn_rect) {
            let prev = FREE_MODE.load(Ordering::Relaxed);
            FREE_MODE.store(!prev, Ordering::Relaxed);
            game.audio
                .play("minecraft:ui.button.click", None, 0.25, 1.0);
            return true;
        }
        if inside(cursor, lp) {
            return true;
        }
    }

    let mut clicked_ingredient: Option<String> = None;
    let mut clicked_plus: Option<i32> = None;
    let mut handled_modal = false;

    if let Ok(mut guard) = RECIPE_MODAL.lock()
        && let Some(modal) = guard.as_mut()
        && let Some((_, recipes, page)) = modal.history.last_mut()
    {
        let m = center_modal_rect(&batch);
        let [mx, my, mw, mh] = m;
        if inside(cursor, m) {
            handled_modal = true;
            if !right && inside(cursor, [mx + mw - 22.0, my + 8.0, 14.0, 16.0]) {
                modal.history.clear();
                game.audio
                    .play("minecraft:ui.button.click", None, 0.25, 1.0);
                return true;
            }
            if !right && recipes.len() > 1 {
                if *page > 0 && inside(cursor, [mx + 8.0, my + mh - 22.0, 20.0, 16.0]) {
                    *page -= 1;
                    game.audio
                        .play("minecraft:ui.button.click", None, 0.25, 1.0);
                    return true;
                }
                if *page + 1 < recipes.len()
                    && inside(cursor, [mx + mw - 28.0, my + mh - 22.0, 20.0, 16.0])
                {
                    *page += 1;
                    game.audio
                        .play("minecraft:ui.button.click", None, 0.25, 1.0);
                    return true;
                }
            }

            if let Some(rec) = recipes.get(*page) {
                if !right && rec.crafting && inside(cursor, plus_button_rect(mx, my)) {
                    if can_place_recipe(game, rec) {
                        clicked_plus = Some(rec.book_id);
                    }
                } else {
                    let grid_x = mx + 34.0;
                    let grid_y = my + 50.0;
                    for (idx, opts) in rec.slots.iter().enumerate() {
                        let Some((first_id, _)) = opts.first() else {
                            continue;
                        };
                        let col = idx % rec.width;
                        let row = idx / rec.width;
                        if row >= rec.height {
                            continue;
                        }
                        let sx = grid_x + col as f32 * 18.0;
                        let sy = grid_y + row as f32 * 18.0;
                        if inside(cursor, [sx, sy, 18.0, 18.0]) {
                            clicked_ingredient = Some(first_id.clone());
                            break;
                        }
                    }
                }
            }
        }
    }

    if let Some(book_id) = clicked_plus {
        game.audio
            .play("minecraft:ui.button.click", None, 0.25, 1.0);
        game.native_transfer_recipe(book_id);
        return true;
    }

    if let Some(ing_id) = clicked_ingredient {
        game.audio
            .play("minecraft:ui.button.click", None, 0.25, 1.0);
        open_recipe_for_item(game, &ing_id, true);
        return true;
    }

    handled_modal
}

pub fn on_draw_overlay(game: &mut crate::game::Game<'_>, batch: &mut HudBatch) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }

    let cursor = game.cursor;


    if LEFT_PANEL_OPEN.load(Ordering::Relaxed) {
        let [lx, ly, lw, lh] = left_panel_rect(game, batch);
        let atlas = &game.gui.atlas;
        // Ванильный объёмный фон инвентаря (#C6C6C6)
        batch.fill(atlas, lx, ly, lw, lh, rgba(198, 198, 198, 255));
        batch.fill(atlas, lx, ly, lw, 2.0, rgba(255, 255, 255, 255));
        batch.fill(atlas, lx, ly, 2.0, lh, rgba(255, 255, 255, 255));
        batch.fill(atlas, lx, ly + lh - 2.0, lw, 2.0, rgba(85, 85, 85, 255));
        batch.fill(atlas, lx + lw - 2.0, ly, 2.0, lh, rgba(85, 85, 85, 255));
        // Тёмно-серый ванильный текст заголовка (#404040) без тени
        batch.text(atlas, "Настройки панели", lx + 8.0, ly + 8.0, rgba(64, 64, 64, 255), false);


        let is_free = FREE_MODE.load(Ordering::Relaxed);
        let [bx, by, bw, bh] = [lx + 8.0, ly + 24.0, lw - 16.0, 20.0];
        let sprite = if inside(cursor, [bx, by, bw, bh]) {
            "gui/sprites/widget/button_highlighted"
        } else {
            "gui/sprites/widget/button"
        };
        horizon_client::ui::nine_slice(batch, atlas, sprite, bx, by, bw, bh, u32::MAX);
        let label = if is_free { "Free режим: ВКЛ" } else { "Free режим: ВЫКЛ" };
        batch.text(atlas, label, bx + 8.0, by + 6.0, u32::MAX, true);

        batch.text(atlas, "ЛКМ: 1 шт.", lx + 8.0, ly + 52.0, rgba(180, 180, 180, 255), true);
        batch.text(atlas, "Shift+ЛКМ: стак", lx + 8.0, ly + 64.0, rgba(180, 180, 180, 255), true);
    }

    let modal_snapshot = RECIPE_MODAL.lock().ok().and_then(|g| {
        g.as_ref()
            .and_then(|m| m.history.last().cloned().map(|last| (last, m.history.len())))
    });

    if let Some(((title, recipes, page), depth)) = modal_snapshot
        && let Some(rec) = recipes.get(page)
    {
                let [mx, my, mw, mh] = center_modal_rect(batch);
        let atlas = &game.gui.atlas;

        // 1. Внешняя чёрная рамка (1px) как у ванильного окна инвентаря
        batch.fill(atlas, mx, my, mw, 1.0, rgba(0, 0, 0, 255));
        batch.fill(atlas, mx, my + mh - 1.0, mw, 1.0, rgba(0, 0, 0, 255));
        batch.fill(atlas, mx, my, 1.0, mh, rgba(0, 0, 0, 255));
        batch.fill(atlas, mx + mw - 1.0, my, 1.0, mh, rgba(0, 0, 0, 255));

        // 2. Основной светло-серый фон (#C6C6C6) и объёмная фаска внутри рамки
        batch.fill(atlas, mx + 1.0, my + 1.0, mw - 2.0, mh - 2.0, rgba(198, 198, 198, 255));
        batch.fill(atlas, mx + 1.0, my + 1.0, mw - 2.0, 2.0, rgba(255, 255, 255, 255));
        batch.fill(atlas, mx + 1.0, my + 1.0, 2.0, mh - 2.0, rgba(255, 255, 255, 255));
        batch.fill(atlas, mx + 1.0, my + mh - 3.0, mw - 2.0, 2.0, rgba(85, 85, 85, 255));
        batch.fill(atlas, mx + mw - 3.0, my + 1.0, 2.0, mh - 2.0, rgba(85, 85, 85, 255));

        // 3. Только кнопка закрытия "X" (кнопка "Назад/Закрыть" полностью удалена)
        let [cx, cy, cw, ch] = [mx + mw - 22.0, my + 8.0, 14.0, 16.0];
        let close_sprite = if inside(cursor, [cx, cy, cw, ch]) {
            "gui/sprites/widget/button_highlighted"
        } else {
            "gui/sprites/widget/button"
        };
        horizon_client::ui::nine_slice(batch, atlas, close_sprite, cx, cy, cw, ch, u32::MAX);
        batch.text(atlas, "X", cx + 4.0, cy + 4.0, u32::MAX, true);

        // 4. Заголовок предмета слева (тёмно-серый ванильный цвет #404040 без тени)
        let max_title_w = mw - 38.0;
        let shown_title = if atlas.font.fit(&title, max_title_w) >= title.chars().count() {
            title.clone()
        } else {
            let fit = atlas.font.fit(&title, max_title_w - atlas.font.width("..."));
            let kept: String = title.chars().take(fit).collect();
            format!("{}...", kept.trim_end())
        };
        batch.text(atlas, &shown_title, mx + 10.0, my + 12.0, rgba(64, 64, 64, 255), false);

        // 5. Подпись станции крафта (тёмный контрастный цвет без тени)
        batch.text(
            atlas,
            &format!("Станция: {}", rec.station_name),
            mx + 28.0,
            my + 32.0,
            rgba(64, 64, 64, 255),
            false,
        );
        let station_stack = ItemStack { item: rec.station_item.into(), count: 1, damage: 0, extra: None };
        game.draw_item(batch, &station_stack, mx + 8.0, my + 28.0);


        // Всегда рисуем ровную сетку 3x3 (для верстака) и фиксируем стрелку по центру
        let grid_x = mx + 34.0;
        let grid_y = my + 50.0;
        let mut hovered_tooltip: Option<ItemStack> = None;

        for row in 0..3 {
            for col in 0..3 {
                let sx = grid_x + col as f32 * 18.0;
                let sy = grid_y + row as f32 * 18.0;
                batch.sprite(&game.gui.atlas, "gui/sprites/container/slot", sx, sy);

                // Если слот попадает в реальную ширину/высоту рецепта — рисуем ингредиент
                if col < rec.width && row < rec.height {
                    let idx = row * rec.width + col;
                    if let Some(opts) = rec.slots.get(idx)
                        && let Some((ing_id, count)) = opts.first()
                    {
                        let st = ItemStack { item: ing_id.as_str().into(), count: *count, damage: 0, extra: None };
                        game.draw_item(batch, &st, sx + 1.0, sy + 1.0);
                        if inside(cursor, [sx, sy, 18.0, 18.0]) {
                            batch.fill(&game.gui.atlas, sx + 1.0, sy + 1.0, 16.0, 16.0, rgba(255, 255, 255, 110));
                            hovered_tooltip = Some(st);
                        }
                    }
                }
            }
        }

        // Ровная стрелка справа от сетки 3x3 и слот результата с подсветкой
        let arrow_x = grid_x + 54.0 + 8.0;
        let arrow_y = grid_y + 18.0;
        // Тёмная контрастная подложка под стрелку, чтобы она не сливалась с серым фоном
        batch.fill(&game.gui.atlas, arrow_x, arrow_y + 5.0, 14.0, 5.0, rgba(85, 85, 85, 255));
        batch.fill(&game.gui.atlas, arrow_x + 14.0, arrow_y + 2.0, 3.0, 11.0, rgba(85, 85, 85, 255));
        batch.fill(&game.gui.atlas, arrow_x + 17.0, arrow_y + 4.0, 3.0, 7.0, rgba(85, 85, 85, 255));
        batch.fill(&game.gui.atlas, arrow_x + 20.0, arrow_y + 6.0, 2.0, 3.0, rgba(85, 85, 85, 255));


        let res_x = arrow_x + 28.0;
        let res_y = grid_y + 18.0;
        batch.sprite(&game.gui.atlas, "gui/sprites/container/slot", res_x, res_y);
        if let Some((res_id, res_count)) = rec.results.first() {
            let st = ItemStack { item: res_id.as_str().into(), count: *res_count, damage: 0, extra: None };
            game.draw_item(batch, &st, res_x + 1.0, res_y + 1.0);
            if inside(cursor, [res_x, res_y, 18.0, 18.0]) {
                batch.fill(&game.gui.atlas, res_x + 1.0, res_y + 1.0, 16.0, 16.0, rgba(255, 255, 255, 110));
                hovered_tooltip = Some(st);
            }
        }

        if rec.crafting {
            let plus = plus_button_rect(mx, my);
            let enabled = can_place_recipe(game, rec);
            let hovered = inside(cursor, plus);
            let sprite = match (enabled, hovered) {
                (false, _) => "gui/sprites/widget/button_disabled",
                (true, true) => "gui/sprites/widget/button_highlighted",
                (true, false) => "gui/sprites/widget/button",
            };
            let atlas = &game.gui.atlas;
            horizon_client::ui::nine_slice(
                batch,
                atlas,
                sprite,
                plus[0],
                plus[1],
                plus[2],
                plus[3],
                u32::MAX,
            );
            let color = if enabled {
                u32::MAX
            } else {
                rgba(160, 160, 160, 255)
            };
            batch.text(atlas, "+", plus[0] + 7.0, plus[1] + 6.0, color, true);
        }

               if recipes.len() > 1 {
            let atlas = &game.gui.atlas;
            let page_label = format!("Рецепт {}/{}", page + 1, recipes.len());
            batch.text(atlas, &page_label, mx + 62.0, my + mh - 18.0, rgba(64, 64, 64, 255), false);
            if page > 0 {
                let prev_rect = [mx + 8.0, my + mh - 22.0, 20.0, 16.0];
                let prev_sprite = if inside(cursor, prev_rect) {
                    "gui/sprites/widget/button_highlighted"
                } else {
                    "gui/sprites/widget/button"
                };
                horizon_client::ui::nine_slice(batch, atlas, prev_sprite, prev_rect[0], prev_rect[1], prev_rect[2], prev_rect[3], u32::MAX);
                batch.text(atlas, "<", mx + 15.0, my + mh - 18.0, u32::MAX, true);
            }
            if page + 1 < recipes.len() {
                let next_rect = [mx + mw - 28.0, my + mh - 22.0, 20.0, 16.0];
                let next_sprite = if inside(cursor, next_rect) {
                    "gui/sprites/widget/button_highlighted"
                } else {
                    "gui/sprites/widget/button"
                };
                horizon_client::ui::nine_slice(batch, atlas, next_sprite, next_rect[0], next_rect[1], next_rect[2], next_rect[3], u32::MAX);
                batch.text(atlas, ">", mx + mw - 21.0, my + mh - 18.0, u32::MAX, true);
            }
        }


        if let Some(tip_stack) = hovered_tooltip {
            OWN_TOOLTIP.store(true, Ordering::Relaxed);
            game.draw_stack_tooltip(batch, &tip_stack, cursor.0, cursor.1);
            OWN_TOOLTIP.store(false, Ordering::Relaxed);
        }

    }
}

