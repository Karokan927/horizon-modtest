$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

# Единые настройки имени мода (меняются только здесь)
$ModId = "recipes"
$ModDisplayName = "Horizon Modular Pack"
$ModVersion = "0.2.0"

$appData = [Environment]::GetFolderPath("ApplicationData")
$modsDir = Join-Path $appData "horizon\horizon-native-mods"

# Удаляем старый файл veinminer.hnmod, если он остался
$oldDst = Join-Path $modsDir "veinminer.hnmod"
if (Test-Path $oldDst) { Remove-Item $oldDst -Force }

$dst = Join-Path $modsDir "$ModId.hnmod"
$tmp = Join-Path (Get-Location) "target\hnmod_build"

if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
$mixinDir = Join-Path $tmp "mixins\$ModId"
New-Item -ItemType Directory -Path $mixinDir -Force | Out-Null

# 1. Манифест нативного бандла
$nativeJson = @"
{
  "game": "26.3",
  "hooks": 139,
  "horizon": "280c0ed1227262fda4972902acc7302334e3574d",
  "id": "$ModId",
  "mixins": "0d6b103c70633d8fd9443d8d0acd3aadaacedb06",
  "schema": 1,
  "version": "$ModVersion"
}
"@
[System.IO.File]::WriteAllText((Join-Path $tmp "horizon-native.json"), $nativeJson)

# 2. Метаданные мода для лаунчера и меню игры
$modToml = @"
id = "$ModId"
name = "$ModDisplayName"
version = "$ModVersion"
description = "Modular pack: Tree Chopper + Recipe Panel + Thirst + Ores + Minimap."
authors = ["You"]
api = "0.3"
side = "server"
"@
[System.IO.File]::WriteAllText((Join-Path $tmp "horizon-mod.toml"), $modToml)

# 3. Конфигурация миксина: все минимоды и точки входа
$mixinToml = @"
[mod]
id = "$ModId"
version = "$ModVersion"
priority = 100

[compatibility]
horizon_revision = "280c0ed1227262fda4972902acc7302334e3574d"

[[module]]
id = "tree_chopper_mod"
file = "crates/horizon-client/src/game.rs"
name = "tree_chopper_logic"
source = "tree_chop.rs"

[[module]]
id = "recipe_panel_mod"
file = "crates/horizon-client/src/game.rs"
name = "recipe_panel_logic"
source = "recipe_panel.rs"

[[module]]
id = "thirst_mod"
file = "crates/horizon-client/src/game.rs"
name = "thirst_logic"
source = "thirst.rs"

[[module]]
id = "items_mod"
file = "crates/horizon-client/src/game.rs"
name = "items_logic"
source = "items.rs"

[[module]]
id = "ores_mod"
file = "crates/horizon-client/src/game.rs"
name = "ores_logic"
source = "ores.rs"

[[module]]
id = "minimap_mod"
file = "crates/horizon-client/src/game.rs"
name = "minimap_logic"
source = "minimap.rs"

[[injection]]
id = "items_registration"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_items"
helper = "hook_items.rs"
bindings = [
  { name = "items", ty = "&mut Vec<horizon_mods::content::Item>", value = "items" },
]

[[injection]]
id = "ores_blocks_registration"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_blocks"
helper = "hook_ores_blocks.rs"
bindings = [
  { name = "blocks", ty = "&mut Vec<horizon_mods::content::Block>", value = "blocks" },
]

[[injection]]
id = "ores_chunk_load"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_chunk_load"
helper = "hook_ores_chunk_load.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "dimension", ty = "&str", value = "dimension" },
  { name = "chunk", ty = "[i32; 2]", value = "chunk" },
  { name = "new", ty = "bool", value = "new" },
]

[[injection]]
id = "tree_chop"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_destroy_block"
helper = "hook_tree_chop.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "pos", ty = "[i32; 3]", value = "pos" },
]

[[injection]]
id = "world_reset"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_world_lifecycle"
helper = "hook_world_reset.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "phase", ty = "crate::mod_api::WorldPhase", value = "phase" },
]

[[injection]]
id = "recipe_panel_tick"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_tick"
helper = "hook_recipe_panel.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
]

[[injection]]
id = "recipe_panel_event"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_panel_event"
helper = "hook_panel_event.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "mod_id", ty = "&str", value = "mod_id" },
  { name = "event", ty = "&crate::mod_api::NativePanelEvent", value = "event" },
]

[[injection]]
id = "recipe_panel_draw"
kind = "HEAD"
target = "horizon_client::game::native_panel::Game<'_>::draw_mod_browser"
helper = "hook_panel_draw.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "batch", ty = "&mut horizon_client::hud::HudBatch", value = "batch" },
]

[[injection]]
id = "recipe_panel_press"
kind = "HEAD"
target = "horizon_client::game::native_panel::Game<'_>::mod_browser_press"
helper = "hook_panel_press.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "right", ty = "bool", value = "right" },
]
[[injection]]
id = "recipe_panel_block_press"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_button_pressed_pre"
helper = "hook_block_mouse.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "button", ty = "i32", value = "button" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]


[[injection]]
id = "recipe_panel_block_release"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_button_released_pre"
helper = "hook_block_release.rs"

bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "recipe_panel_tooltip_pre"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_tooltip_render_pre"
helper = "hook_tooltip_pre.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "batch", ty = "&mut horizon_client::hud::HudBatch", value = "batch" },
  { name = "x", ty = "f32", value = "x" },
  { name = "y", ty = "f32", value = "y" },
  { name = "cancel", ty = "&mut bool", value = "cancel" },
]

[[injection]]
id = "thirst_tick"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_player_tick"
helper = "hook_thirst_tick.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
]

[[injection]]
id = "thirst_hud"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_gui_layer_post"
helper = "hook_thirst_hud.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "layer", ty = "&str", value = "layer" },
  { name = "batch", ty = "&mut horizon_client::hud::HudBatch", value = "batch" },
]

[[injection]]
id = "thirst_use_item"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_living_entity_use_item_finish"
helper = "hook_thirst_use_item.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "stack", ty = "&horizon_client::items::ItemStack", value = "stack" },
]

[[injection]]
id = "thirst_respawn"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_player_respawned"
helper = "hook_thirst_respawn.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "player", ty = "u128", value = "player" },
  { name = "name", ty = "&str", value = "name" },
]

[[injection]]
id = "thirst_player_save"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_player_save_to_file"
helper = "hook_thirst_save.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "player", ty = "u128", value = "player" },
  { name = "name", ty = "&str", value = "name" },
  { name = "directory", ty = "&std::path::Path", value = "directory" },
]

[[injection]]
id = "thirst_player_load"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_player_load_from_file"
helper = "hook_thirst_load.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "player", ty = "u128", value = "player" },
  { name = "name", ty = "&str", value = "name" },
  { name = "directory", ty = "&std::path::Path", value = "directory" },
]

[[injection]]
id = "thirst_water_click"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_right_click_block"
helper = "hook_thirst_water_click.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "pos", ty = "[i32; 3]", value = "pos" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "thirst_water_use"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_interaction_key"
helper = "hook_thirst_water_use.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "button", ty = "i32", value = "button" },
  { name = "key_mapping", ty = "&str", value = "key_mapping" },
  { name = "hand", ty = "horizon_client::first_person::Hand", value = "hand" },
  { name = "swing_hand", ty = "&mut bool", value = "swing_hand" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "thirst_flask_use_on"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_use_item_on"
helper = "hook_thirst_flask_use_on.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "stack", ty = "&horizon_client::items::ItemStack", value = "stack" },
  { name = "pos", ty = "[i32; 3]", value = "pos" },
  { name = "claimed", ty = "&mut bool", value = "claimed" },
]

[[injection]]
id = "thirst_flask_use"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_use_item"
helper = "hook_thirst_flask_use.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "stack", ty = "&horizon_client::items::ItemStack", value = "stack" },
  { name = "claimed", ty = "&mut bool", value = "claimed" },
]

[[injection]]
id = "minimap_key"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_key"
helper = "hook_minimap_key.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "key", ty = "&str", value = "key" },
  { name = "pressed", ty = "bool", value = "pressed" },
]

[[injection]]
id = "minimap_char"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_char_typed_pre"
helper = "hook_minimap_char.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "c", ty = "char", value = "c" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "minimap_key_pre"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_key_pressed_pre"
helper = "hook_minimap_key_pre.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "key", ty = "&str", value = "key" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "minimap_wheel"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_wheel"
helper = "hook_minimap_wheel.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "steps", ty = "f32", value = "steps" },
  { name = "claimed", ty = "&mut bool", value = "claimed" },
]

[[injection]]
id = "minimap_screen_render"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_render_post"
helper = "hook_minimap_screen_render.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "batch", ty = "&mut horizon_client::hud::HudBatch", value = "batch" },
]

[[injection]]
id = "minimap_screen_scroll"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_scrolled_pre"
helper = "hook_minimap_screen_scroll.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "scroll", ty = "[f64; 2]", value = "scroll" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "minimap_screen_drag"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_dragged_pre"
helper = "hook_minimap_screen_drag.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "screen", ty = "&crate::mod_api::NativeScreenView<'_>", value = "screen" },
  { name = "button", ty = "i32", value = "button" },
  { name = "delta", ty = "[f32; 2]", value = "delta" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "minimap_screen_press"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_button_pressed_pre"
helper = "hook_minimap_screen_press.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "screen", ty = "&crate::mod_api::NativeScreenView<'_>", value = "screen" },
  { name = "button", ty = "i32", value = "button" },
  { name = "canceled", ty = "&mut bool", value = "canceled" },
]

[[injection]]
id = "minimap_screen_release"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_screen_mouse_button_released_pre"
helper = "hook_minimap_screen_release.rs"
bindings = [
  { name = "game", ty = "&crate::game::Game<'_>", value = "self" },
  { name = "button", ty = "i32", value = "button" },
]

"@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "horizon-mixin.toml"), $mixinToml)

# 4. Копируем исходники минимодов из src/mechanics/
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\tree_chopper.rs") -Destination (Join-Path $mixinDir "tree_chop.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\recipe_panel.rs") -Destination (Join-Path $mixinDir "recipe_panel.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\thirst.rs") -Destination (Join-Path $mixinDir "thirst.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\items.rs") -Destination (Join-Path $mixinDir "items.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\ores.rs") -Destination (Join-Path $mixinDir "ores.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\minimap.rs") -Destination (Join-Path $mixinDir "minimap.rs") -Force

# 4b. Копируем ресурсы и датапак мода (текстуры, модели, рецепты)
$assetsSrc = Join-Path (Get-Location) "assets"
$dataSrc = Join-Path (Get-Location) "data"
if (Test-Path $assetsSrc) {
    Copy-Item -Path $assetsSrc -Destination (Join-Path $tmp "assets") -Recurse -Force
}
if (Test-Path $dataSrc) {
    Copy-Item -Path $dataSrc -Destination (Join-Path $tmp "data") -Recurse -Force
}

# 5. Генерируем тонкие helper-функции для хуков
$hookTreeChop = @'
fn call_tree_chop(game: &mut crate::game::Game<'_>, pos: [i32; 3]) {
    crate::game::tree_chopper_logic::modular_tree_chop(game, pos);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_tree_chop.rs"), $hookTreeChop)

$hookItems = @'
fn call_items(items: &mut Vec<horizon_mods::content::Item>) {
    crate::game::items_logic::register_items(items);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_items.rs"), $hookItems)

$hookOresBlocks = @'
fn call_ores_blocks(blocks: &mut Vec<horizon_mods::content::Block>) {
    crate::game::ores_logic::register_blocks(blocks);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_ores_blocks.rs"), $hookOresBlocks)

$hookOresChunkLoad = @'
fn call_ores_chunk_load(
    game: &mut crate::game::Game<'_>,
    dimension: &str,
    chunk: [i32; 2],
    new: bool,
) {
    crate::game::ores_logic::on_chunk_load(game, dimension, chunk, new);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_ores_chunk_load.rs"), $hookOresChunkLoad)

$hookWorldReset = @'
fn call_world_reset(
    game: &mut crate::game::Game<'_>,
    phase: crate::mod_api::WorldPhase,
) {
    crate::game::thirst_logic::on_world_lifecycle(phase);
    crate::game::minimap_logic::on_world_lifecycle(game, phase);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_world_reset.rs"), $hookWorldReset)

$hookRecipePanel = @'
fn call_recipe_panel_tick(game: &mut crate::game::Game<'_>) {
    crate::game::recipe_panel_logic::on_tick(game);
    crate::game::minimap_logic::on_tick(game);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_recipe_panel.rs"), $hookRecipePanel)

$hookPanelEvent = @'
fn call_recipe_panel_event(
    game: &mut crate::game::Game<'_>,
    mod_id: &str,
    event: &crate::mod_api::NativePanelEvent,
) {
    crate::game::recipe_panel_logic::on_panel_event(game, mod_id, event);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_panel_event.rs"), $hookPanelEvent)
$hookPanelDraw = @'
fn call_recipe_panel_draw(
    game: &mut crate::game::Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
) {
    crate::game::recipe_panel_logic::on_draw_overlay(game, batch);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_panel_draw.rs"), $hookPanelDraw)

$hookPanelPress = @'
fn call_recipe_panel_press(
    game: &mut crate::game::Game<'_>,
    right: bool,
) {
    let _ = crate::game::recipe_panel_logic::on_mouse_press(game, right);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_panel_press.rs"), $hookPanelPress)
$hookBlockMouse = @'
fn call_block_mouse(
    game: &crate::game::Game<'_>,
    button: i32,
    canceled: &mut bool,
) {
    crate::game::recipe_panel_logic::on_screen_mouse_pre(game, button, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_block_mouse.rs"), $hookBlockMouse)

$hookBlockRelease = @'
fn call_block_release(
    game: &crate::game::Game<'_>,
    canceled: &mut bool,
) {
    crate::game::recipe_panel_logic::on_screen_mouse_release_pre(game, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_block_release.rs"), $hookBlockRelease)
$hookTooltipPre = @'
fn call_recipe_panel_tooltip_pre(
    game: &mut crate::game::Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
    x: f32,
    y: f32,
    cancel: &mut bool,
) {
    crate::game::recipe_panel_logic::on_tooltip_render_pre(game, batch, x, y, cancel);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_tooltip_pre.rs"), $hookTooltipPre)

$hookThirstTick = @'
fn call_thirst_tick(game: &mut crate::game::Game<'_>) {
    crate::game::thirst_logic::on_player_tick(game);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_tick.rs"), $hookThirstTick)

$hookThirstHud = @'
fn call_thirst_hud(
    game: &mut crate::game::Game<'_>,
    layer: &str,
    batch: &mut horizon_client::hud::HudBatch,
) {
    crate::game::thirst_logic::on_gui_layer_post(game, layer, batch);
    crate::game::minimap_logic::on_gui_layer_post(game, layer, batch);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_hud.rs"), $hookThirstHud)

$hookMinimapKey = @'
fn call_minimap_key(
    game: &mut crate::game::Game<'_>,
    key: &str,
    pressed: bool,
) {
    crate::game::minimap_logic::on_key(game, key, pressed);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_key.rs"), $hookMinimapKey)

$hookMinimapChar = @'
fn call_minimap_char(
    game: &crate::game::Game<'_>,
    c: char,
    canceled: &mut bool,
) {
    crate::game::minimap_logic::on_char(game, c, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_char.rs"), $hookMinimapChar)

$hookMinimapKeyPre = @'
fn call_minimap_key_pre(
    game: &crate::game::Game<'_>,
    key: &str,
    canceled: &mut bool,
) {
    crate::game::minimap_logic::on_screen_key_pre(game, key, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_key_pre.rs"), $hookMinimapKeyPre)

$hookMinimapWheel = @'
fn call_minimap_wheel(
    game: &mut crate::game::Game<'_>,
    steps: f32,
    claimed: &mut bool,
) {
    crate::game::minimap_logic::on_wheel(game, steps, claimed);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_wheel.rs"), $hookMinimapWheel)

$hookMinimapScreenRender = @'
fn call_minimap_screen_render(
    game: &crate::game::Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
) {
    crate::game::minimap_logic::on_screen_render_post(game, batch);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_screen_render.rs"), $hookMinimapScreenRender)

$hookMinimapScreenScroll = @'
fn call_minimap_screen_scroll(
    game: &crate::game::Game<'_>,
    scroll: [f64; 2],
    canceled: &mut bool,
) {
    crate::game::minimap_logic::on_screen_scroll(game, scroll, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_screen_scroll.rs"), $hookMinimapScreenScroll)

$hookMinimapScreenDrag = @'
fn call_minimap_screen_drag(
    game: &crate::game::Game<'_>,
    screen: &crate::mod_api::NativeScreenView<'_>,
    button: i32,
    delta: [f32; 2],
    canceled: &mut bool,
) {
    crate::game::minimap_logic::on_screen_drag(
        game,
        screen.rect,
        screen.mouse,
        button,
        delta,
        canceled,
    );
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_screen_drag.rs"), $hookMinimapScreenDrag)

$hookMinimapScreenPress = @'
fn call_minimap_screen_press(
    game: &crate::game::Game<'_>,
    screen: &crate::mod_api::NativeScreenView<'_>,
    button: i32,
    canceled: &mut bool,
) {
    crate::game::minimap_logic::on_screen_press(
        game,
        screen.rect,
        screen.mouse,
        button,
        canceled,
    );
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_screen_press.rs"), $hookMinimapScreenPress)

$hookMinimapScreenRelease = @'
fn call_minimap_screen_release(game: &crate::game::Game<'_>, button: i32) {
    crate::game::minimap_logic::on_screen_release(game, button);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_minimap_screen_release.rs"), $hookMinimapScreenRelease)

$hookThirstUseItem = @'
fn call_thirst_use_item(
    game: &mut crate::game::Game<'_>,
    stack: &horizon_client::items::ItemStack,
) {
    crate::game::thirst_logic::on_use_item_finish(game, stack);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_use_item.rs"), $hookThirstUseItem)

$hookThirstRespawn = @'
fn call_thirst_respawn(
    game: &mut crate::game::Game<'_>,
    player: u128,
    name: &str,
) {
    crate::game::thirst_logic::on_player_respawned(game, player, name);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_respawn.rs"), $hookThirstRespawn)

$hookThirstSave = @'
fn call_thirst_save(
    game: &mut crate::game::Game<'_>,
    player: u128,
    name: &str,
    directory: &std::path::Path,
) {
    let _ = name;
    crate::game::thirst_logic::on_player_save_to_file(player, directory);
    crate::game::minimap_logic::on_world_save(game);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_save.rs"), $hookThirstSave)

$hookThirstLoad = @'
fn call_thirst_load(
    game: &mut crate::game::Game<'_>,
    player: u128,
    name: &str,
    directory: &std::path::Path,
) {
    let _ = (game, name);
    crate::game::thirst_logic::on_player_load_from_file(player, directory);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_load.rs"), $hookThirstLoad)

$hookThirstWaterClick = @'
fn call_thirst_water_click(
    game: &mut crate::game::Game<'_>,
    pos: [i32; 3],
    canceled: &mut bool,
) {
    crate::game::thirst_logic::on_right_click_block(game, pos, canceled);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_water_click.rs"), $hookThirstWaterClick)

$hookThirstWaterUse = @'
fn call_thirst_water_use(
    game: &mut crate::game::Game<'_>,
    button: i32,
    key_mapping: &str,
    hand: horizon_client::first_person::Hand,
    swing_hand: &mut bool,
    canceled: &mut bool,
) {
    crate::game::thirst_logic::on_interaction_key(
        game, button, key_mapping, hand, swing_hand, canceled,
    );
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_water_use.rs"), $hookThirstWaterUse)

$hookThirstFlaskUseOn = @'
fn call_thirst_flask_use_on(
    game: &mut crate::game::Game<'_>,
    stack: &horizon_client::items::ItemStack,
    pos: [i32; 3],
    claimed: &mut bool,
) {
    crate::game::thirst_logic::on_use_item_on(game, stack, pos, claimed);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_flask_use_on.rs"), $hookThirstFlaskUseOn)

$hookThirstFlaskUse = @'
fn call_thirst_flask_use(
    game: &mut crate::game::Game<'_>,
    stack: &horizon_client::items::ItemStack,
    claimed: &mut bool,
) {
    crate::game::thirst_logic::on_use_item(game, stack, claimed);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_thirst_flask_use.rs"), $hookThirstFlaskUse)



# 6. Упаковка в .hnmod
if (Test-Path $dst) { Remove-Item $dst -Force }
$zip = [System.IO.Compression.ZipFile]::Open($dst, [System.IO.Compression.ZipArchiveMode]::Create)
$baseLen = $tmp.Length + 1
Get-ChildItem -Path $tmp -Recurse -File | ForEach-Object {
    $entryName = $_.FullName.Substring($baseLen).Replace('\', '/')
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entryName) | Out-Null
}
$zip.Dispose()

# 7. Package and deploy the content mod (assets, data, lang) with the same id/namespace
$contentModsDir = Join-Path $appData "horizon\horizon-mods"
New-Item -ItemType Directory -Path $contentModsDir -Force | Out-Null
$contentTmp = Join-Path (Get-Location) "target\horizon-mod"
if (Test-Path $contentTmp) { Remove-Item $contentTmp -Recurse -Force }
New-Item -ItemType Directory -Path $contentTmp -Force | Out-Null

$contentToml = @"
id = "$ModId"
name = "$ModDisplayName Content"
version = "$ModVersion"
description = "Assets and recipes for $ModDisplayName."
authors = ["You"]
api = "0.2"
side = "both"
capabilities = ["registries"]
"@
[System.IO.File]::WriteAllText((Join-Path $contentTmp "horizon-mod.toml"), $contentToml)
if (Test-Path $assetsSrc) {
    Copy-Item -Path $assetsSrc -Destination (Join-Path $contentTmp "assets") -Recurse -Force
}
if (Test-Path $dataSrc) {
    Copy-Item -Path $dataSrc -Destination (Join-Path $contentTmp "data") -Recurse -Force
}

$contentDst = Join-Path $contentModsDir "$ModId.hmod"
if (Test-Path $contentDst) { Remove-Item $contentDst -Force }
$contentZip = [System.IO.Compression.ZipFile]::Open($contentDst, [System.IO.Compression.ZipArchiveMode]::Create)
$contentBaseLen = $contentTmp.Length + 1
Get-ChildItem -Path $contentTmp -Recurse -File | ForEach-Object {
    $entryName = $_.FullName.Substring($contentBaseLen).Replace('\', '/')
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($contentZip, $_.FullName, $entryName) | Out-Null
}
$contentZip.Dispose()

Write-Host "Done! $ModDisplayName packaged into $ModId.hnmod and content $ModId.hmod!"
