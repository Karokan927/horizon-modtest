use horizon_world::registry::BlockStateId;

// Регистрация рудных блоков в неймспейсе `recipes`.
pub fn register_blocks(blocks: &mut Vec<horizon_mods::content::Block>) {
    for id in ["recipes:tin_ore", "recipes:zinc_ore", "recipes:lead_ore"] {
        blocks.push(horizon_mods::content::Block {
            id: id.to_string(),
            template: "minecraft:iron_ore".into(),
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

    let Some(tin_ore) = game.native_default_state("recipes:tin_ore") else {
        return;
    };
    let Some(zinc_ore) = game.native_default_state("recipes:zinc_ore") else {
        return;
    };
    let Some(lead_ore) = game.native_default_state("recipes:lead_ore") else {
        return;
    };

    let configs = [
        VeinConfig {
            salt: 0x51A7_1E00_0000_0001,
            state: tin_ore,
            count: 10,
            min_size: 4,
            max_size: 8,
            min_y: 16,
            max_y: 80,
        },
        VeinConfig {
            salt: 0x51A7_1E00_0000_0002,
            state: zinc_ore,
            count: 8,
            min_size: 4,
            max_size: 7,
            min_y: 8,
            max_y: 64,
        },
        VeinConfig {
            salt: 0x51A7_1E00_0000_0003,
            state: lead_ore,
            count: 6,
            min_size: 3,
            max_size: 6,
            min_y: 4,
            max_y: 48,
        },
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

    let mut rng = ChunkRng::new(chunk, config.salt);

    for _ in 0..config.count {
        let mut x = base_x + rng.range(0, 15);
        let mut z = base_z + rng.range(0, 15);
        let mut y = rng.range(config.min_y, config.max_y);
        let size = rng.range(config.min_size, config.max_size);

        for _ in 0..size {
            let state = game.world.block(x, y, z);
            if &*game.res.facts().get(state).name == "minecraft:stone" {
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
