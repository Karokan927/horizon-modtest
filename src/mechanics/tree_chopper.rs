pub fn veinminer_tree_chop(
    game: &mut crate::game::Game<'_>,
    pos: [i32; 3],
) {
    use std::collections::{HashSet, VecDeque};

    if game.creative {
        return;
    }

    let state = game.world.block(pos[0], pos[1], pos[2]);
    let block_name = game.res.facts().get(state).name.clone();

    let is_log = matches!(
        &*block_name,
        "minecraft:oak_log"
            | "minecraft:spruce_log"
            | "minecraft:birch_log"
            | "minecraft:jungle_log"
            | "minecraft:acacia_log"
            | "minecraft:dark_oak_log"
            | "minecraft:mangrove_log"
            | "minecraft:cherry_log"
            | "minecraft:pale_oak_log"
            | "minecraft:crimson_stem"
            | "minecraft:warped_stem"
    );

    if !is_log {
        return;
    }

    const MAX_LOGS: usize = 128;
    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    let mut to_break = Vec::new();

    visited.insert(pos);
    queue.push_back(pos);

    while let Some(current) = queue.pop_front() {
        if current != pos {
            to_break.push(current);
            if to_break.len() >= MAX_LOGS {
                break;
            }
        }

        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let next = [current[0] + dx, current[1] + dy, current[2] + dz];
                    if visited.contains(&next) {
                        continue;
                    }
                    visited.insert(next);

                    let neighbor_state = game.world.block(next[0], next[1], next[2]);
                    if game.res.facts().get(neighbor_state).name == block_name {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    eprintln!("[TreeChopper] Найдено брёвен в дереве: {}", to_break.len());

    for log_pos in to_break {
        let _ = game.destroy_block_dropping(log_pos);
    }
}
