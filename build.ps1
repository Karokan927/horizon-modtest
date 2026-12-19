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
  "hooks": 1,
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
description = "Modular pack: Tree Chopper + Recipe Panel."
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

"@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "horizon-mixin.toml"), $mixinToml)

# 4. Копируем исходники минимодов из src/mechanics/
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\tree_chopper.rs") -Destination (Join-Path $mixinDir "tree_chop.rs") -Force
Copy-Item -Path (Join-Path (Get-Location) "src\mechanics\recipe_panel.rs") -Destination (Join-Path $mixinDir "recipe_panel.rs") -Force

# 5. Генерируем тонкие helper-функции для хуков
$hookTreeChop = @'
fn call_tree_chop(game: &mut crate::game::Game<'_>, pos: [i32; 3]) {
    crate::game::tree_chopper_logic::modular_tree_chop(game, pos);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_tree_chop.rs"), $hookTreeChop)

$hookRecipePanel = @'
fn call_recipe_panel_tick(game: &mut crate::game::Game<'_>) {
    crate::game::recipe_panel_logic::on_tick(game);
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




# 6. Упаковка в .hnmod
if (Test-Path $dst) { Remove-Item $dst -Force }
$zip = [System.IO.Compression.ZipFile]::Open($dst, [System.IO.Compression.ZipArchiveMode]::Create)
$baseLen = $tmp.Length + 1
Get-ChildItem -Path $tmp -Recurse -File | ForEach-Object {
    $entryName = $_.FullName.Substring($baseLen).Replace('\', '/')
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entryName) | Out-Null
}
$zip.Dispose()

Write-Host "Done! $ModDisplayName packaged into $ModId.hnmod!"
