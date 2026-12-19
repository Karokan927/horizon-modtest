use horizon_client::hud::{HudBatch, rgba};
use horizon_client::items::ItemStack;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub static ENABLED: AtomicBool = AtomicBool::new(true);
static INITIALIZED: AtomicBool = AtomicBool::new(false);

static LEFT_PANEL_OPEN: AtomicBool = AtomicBool::new(false);
static FREE_MODE: AtomicBool = AtomicBool::new(false);

static SHOWN_ITEMS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CURRENT_QUERY: Mutex<String> = Mutex::new(String::new());

#[derive(Clone)]
struct CenterRecipe {
    station_item: &'static str,
    station_name: &'static str,
    width: usize,
    height: usize,
    slots: Vec<Vec<(String, u32)>>,
    results: Vec<(String, u32)>,
}

#[derive(Default)]
struct RecipeModalState {
    history: Vec<(String, Vec<CenterRecipe>, usize)>,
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

pub fn on_tick(game: &mut crate::game::Game<'_>) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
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
                    let _ = game.give(ItemStack {
                        item: id.into(),
                        count,
                        damage: 0,
                        extra: None,
                    });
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

        found.push(CenterRecipe {
            station_item,
            station_name,
            width: (recipe.width as usize).max(1),
            height: (recipe.height as usize).max(1),
            slots,
            results,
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
    let w = 176.0;
    let h = 136.0;
    let x = ((batch.width - w) / 2.0).floor();
    let y = ((batch.height - h) / 2.0).floor();
    [x, y, w, h]
}

fn inside(p: (f32, f32), [x, y, w, h]: [f32; 4]) -> bool {
    p.0 >= x && p.1 >= y && p.0 < x + w && p.1 < y + h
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
    let mut handled_modal = false;

    if let Ok(mut guard) = RECIPE_MODAL.lock()
        && let Some(modal) = guard.as_mut()
        && let Some((_, recipes, page)) = modal.history.last_mut()
    {
        let m = center_modal_rect(&batch);
        let [mx, my, mw, mh] = m;
        if inside(cursor, m) {
            handled_modal = true;
            if !right && inside(cursor, [mx + 8.0, my + 8.0, 42.0, 16.0]) {
                modal.history.pop();
                game.audio
                    .play("minecraft:ui.button.click", None, 0.25, 1.0);
                return true;
            }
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
                let grid_x = mx + 24.0;
                let grid_y = my + 50.0;
                for (idx, opts) in rec.slots.iter().enumerate() {
                    let Some((first_id, _)) = opts.first() else {
                        continue;
                    };
                    let col = idx % rec.width;
                    let row = idx / rec.width;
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
        horizon_client::ui::nine_slice(batch, atlas, "gui/sprites/widget/button", lx, ly, lw, lh, u32::MAX);
        batch.fill(atlas, lx + 2.0, ly + 2.0, lw - 4.0, lh - 4.0, rgba(20, 22, 28, 235));
        batch.text(atlas, "Настройки панели", lx + 8.0, ly + 8.0, u32::MAX, true);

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

        batch.fill(atlas, mx, my, mw, mh, rgba(18, 20, 26, 245));
        batch.fill(atlas, mx, my, mw, 1.0, rgba(120, 130, 150, 255));
        batch.fill(atlas, mx, my + mh - 1.0, mw, 1.0, rgba(120, 130, 150, 255));
        batch.fill(atlas, mx, my, 1.0, mh, rgba(120, 130, 150, 255));
        batch.fill(atlas, mx + mw - 1.0, my, 1.0, mh, rgba(120, 130, 150, 255));

        let [rx, ry, rw, rh] = [mx + 8.0, my + 8.0, 42.0, 16.0];
        let back_sprite = if inside(cursor, [rx, ry, rw, rh]) {
            "gui/sprites/widget/button_highlighted"
        } else {
            "gui/sprites/widget/button"
        };
        horizon_client::ui::nine_slice(batch, atlas, back_sprite, rx, ry, rw, rh, u32::MAX);
        let back_text = if depth > 1 { "Назад" } else { "Закрыть" };
        batch.text(atlas, back_text, rx + 4.0, ry + 4.0, u32::MAX, true);

                let [cx, cy, cw, ch] = [mx + mw - 22.0, my + 8.0, 14.0, 16.0];
        let close_sprite = if inside(cursor, [cx, cy, cw, ch]) {
            "gui/sprites/widget/button_highlighted"
        } else {
            "gui/sprites/widget/button"
        };
        horizon_client::ui::nine_slice(batch, atlas, close_sprite, cx, cy, cw, ch, u32::MAX);
        batch.text(atlas, "X", cx + 4.0, cy + 4.0, u32::MAX, true);

        // Обрезаем слишком длинное название предмета, чтобы не наезжало на крестик
        let max_title_w = mw - 82.0;
        let shown_title = if atlas.font.fit(&title, max_title_w) >= title.chars().count() {
            title.clone()
        } else {
            let fit = atlas.font.fit(&title, max_title_w - atlas.font.width("..."));
            let kept: String = title.chars().take(fit).collect();
            format!("{}...", kept.trim_end())
        };
        batch.text(atlas, &shown_title, mx + 54.0, my + 12.0, u32::MAX, true);

        batch.text(atlas, &format!("Станция: {}", rec.station_name), mx + 28.0, my + 32.0, rgba(255, 220, 100, 255), true);
        let station_stack = ItemStack { item: rec.station_item.into(), count: 1, damage: 0, extra: None };
        game.draw_item(batch, &station_stack, mx + 8.0, my + 28.0);

        // Всегда рисуем ровную сетку 3x3 (для верстака) и фиксируем стрелку по центру
        let grid_x = mx + 24.0;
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
        batch.sprite(&game.gui.atlas, "gui/sprites/container/furnace/burn_progress", arrow_x, arrow_y);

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

        if recipes.len() > 1 {
            let atlas = &game.gui.atlas;
            let page_label = format!("Рецепт {}/{}", page + 1, recipes.len());
            batch.text(atlas, &page_label, mx + 62.0, my + mh - 18.0, u32::MAX, true);
            if page > 0 {
                horizon_client::ui::nine_slice(batch, atlas, "gui/sprites/widget/button", mx + 8.0, my + mh - 22.0, 20.0, 16.0, u32::MAX);
                batch.text(atlas, "<", mx + 15.0, my + mh - 18.0, u32::MAX, true);
            }
            if page + 1 < recipes.len() {
                horizon_client::ui::nine_slice(batch, atlas, "gui/sprites/widget/button", mx + mw - 28.0, my + mh - 22.0, 20.0, 16.0, u32::MAX);
                batch.text(atlas, ">", mx + mw - 21.0, my + mh - 18.0, u32::MAX, true);
            }
        }

        if let Some(tip_stack) = hovered_tooltip {
            game.draw_stack_tooltip(batch, &tip_stack, cursor.0, cursor.1);
        }
    }
}

