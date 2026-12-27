use horizon_world::registry::BlockStateId;

// Регистрация рудных блоков в неймспейсе `recipes`.
// Регистрация рудных блоков в неймспейсе `recipes`.
pub fn register_blocks(blocks: &mut Vec<horizon_mods::content::Block>) {
    let stone_ores = [
        "recipes:tin_ore",
        "recipes:zinc_ore",
        "recipes:lead_ore",
        "recipes:sulfur_ore",
        "recipes:saltpeter_ore",
        "recipes:salt_ore",
        "recipes:amber_ore",
        "recipes:nickel_ore",
        "recipes:silver_ore",
    ];
    for id in stone_ores {
        blocks.push(horizon_mods::content::Block {
            id: id.to_string(),
            template: "minecraft:iron_ore".into(),
            item: true,
            ..Default::default()
        });
    }

    let deepslate_ores = [
        "recipes:deepslate_nickel_ore",
        "recipes:deepslate_silver_ore",
        "recipes:deepslate_graphite_ore",
        "recipes:deepslate_ruby_ore",
        "recipes:deepslate_titanium_ore",
        "recipes:deepslate_sapphire_ore",
        "recipes:deepslate_platinum_ore",
        "recipes:deepslate_tungsten_ore",
    ];
    for id in deepslate_ores {
        blocks.push(horizon_mods::content::Block {
            id: id.to_string(),
            template: "minecraft:deepslate_iron_ore".into(),
            item: true,
            ..Default::default()
        });
    }
}


// Генерация рудных жил в новых чанках Верхнего мира.
// Сид чанка детерминированно выводится из его координат и соли руды.
pub fn on_chunk_load(
    game: &mut crate::game::Game<'_>,
    dimension: &str,
    chunk: [i32; 2],
    new: bool,
) {
    if !new || dimension != "minecraft:overworld" {
        return;
    }

    let Some(tin_ore) = game.native_default_state("recipes:tin_ore") else { return; };
    let Some(zinc_ore) = game.native_default_state("recipes:zinc_ore") else { return; };
    let Some(lead_ore) = game.native_default_state("recipes:lead_ore") else { return; };
    let Some(sulfur_ore) = game.native_default_state("recipes:sulfur_ore") else { return; };
    let Some(saltpeter_ore) = game.native_default_state("recipes:saltpeter_ore") else { return; };
    let Some(salt_ore) = game.native_default_state("recipes:salt_ore") else { return; };
    let Some(amber_ore) = game.native_default_state("recipes:amber_ore") else { return; };
    let Some(nickel_ore) = game.native_default_state("recipes:nickel_ore") else { return; };
    let Some(deepslate_nickel_ore) = game.native_default_state("recipes:deepslate_nickel_ore") else { return; };
    let Some(silver_ore) = game.native_default_state("recipes:silver_ore") else { return; };
    let Some(deepslate_silver_ore) = game.native_default_state("recipes:deepslate_silver_ore") else { return; };
    let Some(deepslate_graphite_ore) = game.native_default_state("recipes:deepslate_graphite_ore") else { return; };
    let Some(deepslate_ruby_ore) = game.native_default_state("recipes:deepslate_ruby_ore") else { return; };
    let Some(deepslate_titanium_ore) = game.native_default_state("recipes:deepslate_titanium_ore") else { return; };
    let Some(deepslate_sapphire_ore) = game.native_default_state("recipes:deepslate_sapphire_ore") else { return; };
    let Some(deepslate_platinum_ore) = game.native_default_state("recipes:deepslate_platinum_ore") else { return; };
    let Some(deepslate_tungsten_ore) = game.native_default_state("recipes:deepslate_tungsten_ore") else { return; };

    let configs = [
        VeinConfig { salt: 0x51A7_1E00_0000_0001, state: tin_ore,                count: 10, min_size: 4, max_size: 8, min_y: 16,  max_y: 80  },
        VeinConfig { salt: 0x51A7_1E00_0000_0002, state: zinc_ore,               count: 8,  min_size: 4, max_size: 7, min_y: 8,   max_y: 64  },
        VeinConfig { salt: 0x51A7_1E00_0000_0003, state: lead_ore,               count: 6,  min_size: 3, max_size: 6, min_y: 4,   max_y: 48  },
        VeinConfig { salt: 0x51A7_1E00_0000_0004, state: sulfur_ore,             count: 7,  min_size: 4, max_size: 7, min_y: 12,  max_y: 72  },
        VeinConfig { salt: 0x51A7_1E00_0000_0005, state: saltpeter_ore,          count: 6,  min_size: 4, max_size: 8, min_y: 32,  max_y: 110 },
        VeinConfig { salt: 0x51A7_1E00_0000_0006, state: salt_ore,               count: 6,  min_size: 5, max_size: 9, min_y: 20,  max_y: 85  },
        VeinConfig { salt: 0x51A7_1E00_0000_0007, state: amber_ore,              count: 5,  min_size: 3, max_size: 5, min_y: 40,  max_y: 115 },
        VeinConfig { salt: 0x51A7_1E00_0000_0008, state: nickel_ore,             count: 6,  min_size: 4, max_size: 7, min_y: 0,   max_y: 40  },
        VeinConfig { salt: 0x51A7_1E00_0000_0009, state: deepslate_nickel_ore,   count: 6,  min_size: 4, max_size: 7, min_y: -24, max_y: 8   },
        VeinConfig { salt: 0x51A7_1E00_0000_000A, state: silver_ore,             count: 5,  min_size: 3, max_size: 6, min_y: 0,   max_y: 32  },
        VeinConfig { salt: 0x51A7_1E00_0000_000B, state: deepslate_silver_ore,   count: 5,  min_size: 3, max_size: 6, min_y: -32, max_y: 8   },
        VeinConfig { salt: 0x51A7_1E00_0000_000C, state: deepslate_graphite_ore, count: 5,  min_size: 4, max_size: 7, min_y: -48, max_y: 8   },
        VeinConfig { salt: 0x51A7_1E00_0000_000D, state: deepslate_ruby_ore,     count: 3,  min_size: 1, max_size: 3, min_y: -56, max_y: 8   },
        VeinConfig { salt: 0x51A7_1E00_0000_000E, state: deepslate_titanium_ore, count: 4,  min_size: 3, max_size: 5, min_y: -60, max_y: -8  },
        VeinConfig { salt: 0x51A7_1E00_0000_000F, state: deepslate_sapphire_ore, count: 3,  min_size: 1, max_size: 3, min_y: -56, max_y: 8   },
        VeinConfig { salt: 0x51A7_1E00_0000_0010, state: deepslate_platinum_ore, count: 3,  min_size: 2, max_size: 4, min_y: -64, max_y: -24 },
        VeinConfig { salt: 0x51A7_1E00_0000_0011, state: deepslate_tungsten_ore, count: 3,  min_size: 2, max_size: 4, min_y: -64, max_y: -36 },
    ];


    for config in &configs {
        generate_veins(game, dimension, chunk, config);
    }
}

struct VeinConfig {
    salt: u64,
    state: BlockStateId,
    count: i32,
    min_size: i32,
    max_size: i32,
    min_y: i32,
    max_y: i32,
}

fn generate_veins(
    game: &mut crate::game::Game<'_>,
    dimension: &str,
    chunk: [i32; 2],
    config: &VeinConfig,
) {
    let base_x = chunk[0] * 16;
    let base_z = chunk[1] * 16;
    let max_x = base_x + 15;
    let max_z = base_z + 15;

    let target_block = if game.res.facts().get(config.state).name.contains("deepslate") {
        "minecraft:deepslate"
    } else {
        "minecraft:stone"
    };

    let mut rng = ChunkRng::new(chunk, config.salt);

    for _ in 0..config.count {
        let mut x = base_x + rng.range(0, 15);
        let mut z = base_z + rng.range(0, 15);
        let mut y = rng.range(config.min_y, config.max_y);
        let size = rng.range(config.min_size, config.max_size);

        for _ in 0..size {
            let state = game.world.block(x, y, z);
            if &*game.res.facts().get(state).name == target_block {
                game.native_set_block(dimension, [x, y, z], config.state, 2);
            }

            x = (x + rng.range(-1, 1)).clamp(base_x, max_x);
            y = (y + rng.range(-1, 1)).clamp(config.min_y, config.max_y);
            z = (z + rng.range(-1, 1)).clamp(base_z, max_z);
        }
    }
}


// Небольшой детерминированный PRNG (SplitMix64): не тянет внешних зависимостей
// и даёт одинаковые жилы для одного и того же чанка.
struct ChunkRng {
    state: u64,
}

impl ChunkRng {
    fn new(chunk: [i32; 2], salt: u64) -> Self {
        let mut seed = salt
            ^ (chunk[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (chunk[1] as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        seed ^= seed >> 33;
        seed = seed.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        seed ^= seed >> 33;
        seed = seed.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        seed ^= seed >> 33;
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    // Случайное целое в замкнутом диапазоне [min, max].
    fn range(&mut self, min: i32, max: i32) -> i32 {
        let span = (max - min + 1) as u64;
        min + (self.next_u64() % span) as i32
    }
}
