$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

$appData = [Environment]::GetFolderPath("ApplicationData")
$dst = Join-Path $appData "horizon\horizon-native-mods\veinminer.hnmod"
$tmp = Join-Path (Get-Location) "target\hnmod_build"

if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
$mixinDir = Join-Path $tmp "mixins\veinminer"
New-Item -ItemType Directory -Path $mixinDir -Force | Out-Null

# 1. Манифест нативного бандла
$nativeJson = @'
{
  "game": "26.3",
  "hooks": 1,
  "horizon": "280c0ed1227262fda4972902acc7302334e3574d",
  "id": "veinminer",
  "mixins": "0d6b103c70633d8fd9443d8d0acd3aadaacedb06",
  "schema": 1,
  "version": "0.1.0"
}
'@
[System.IO.File]::WriteAllText((Join-Path $tmp "horizon-native.json"), $nativeJson)

# 2. Метаданные мода для меню
$modToml = @'
id = "veinminer"
name = "Tree Chopper (Veinminer)"
version = "0.1.0"
description = "Chops neighboring logs when breaking a tree block."
authors = ["You"]
api = "0.3"
side = "server"
'@
[System.IO.File]::WriteAllText((Join-Path $tmp "horizon-mod.toml"), $modToml)

# 3. Конфигурация миксина: отдельный модуль + тонкий вызов в хуке
$mixinToml = @'
[mod]
id = "veinminer"
version = "0.1.0"
priority = 100

[compatibility]
horizon_revision = "280c0ed1227262fda4972902acc7302334e3574d"

[[module]]
id = "logic"
file = "crates/horizon-client/src/game.rs"
name = "veinminer_logic"
source = "tree_chop.rs"

[[injection]]
id = "tree_chop"
kind = "HEAD"
target = "horizon_client::game::native_hooks::Game<'_>::native_destroy_block"
helper = "hook_call.rs"
bindings = [
  { name = "game", ty = "&mut crate::game::Game<'_>", value = "&mut *self" },
  { name = "pos", ty = "[i32; 3]", value = "pos" },
]
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "horizon-mixin.toml"), $mixinToml)

# 4. Копируем ваш код из src/mechanics/tree_chopper.rs в модуль
$rustSourcePath = Join-Path (Get-Location) "src\mechanics\tree_chopper.rs"
Copy-Item -Path $rustSourcePath -Destination (Join-Path $mixinDir "tree_chop.rs") -Force

# 5. Автоматически создаем helper с одной приватной функцией
$hookCallCode = @'
fn call_tree_chop(game: &mut crate::game::Game<'_>, pos: [i32; 3]) {
    crate::game::veinminer_logic::veinminer_tree_chop(game, pos);
}
'@
[System.IO.File]::WriteAllText((Join-Path $mixinDir "hook_call.rs"), $hookCallCode)

# 6. Упаковка в .hnmod
if (Test-Path $dst) { Remove-Item $dst -Force }
$zip = [System.IO.Compression.ZipFile]::Open($dst, [System.IO.Compression.ZipArchiveMode]::Create)
$baseLen = $tmp.Length + 1
Get-ChildItem -Path $tmp -Recurse -File | ForEach-Object {
    $entryName = $_.FullName.Substring($baseLen).Replace('\', '/')
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entryName) | Out-Null
}
$zip.Dispose()

Write-Host "Done! Module and helper packaged into veinminer.hnmod."
