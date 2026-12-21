pub fn modular_tree_chop(
    game: &mut crate::game::Game<'_>,
    pos: [i32; 3],
) {
    use horizon_client::command::args::GameMode;
    use std::collections::{HashSet, VecDeque};

    if game.mode != GameMode::Survival {
        return;
    }

    let state = game.world.block(pos[0], pos[1], pos[2]);
    let block_name = game.res.facts().get(state).name.clone();

    if !is_log_name(&block_name) {
        return;
    }

    // MAX_LOGS включает исходное бревно, поэтому to_break не больше 127.
    const MAX_LOGS: usize = 128;
    const MAX_LEAVES: usize = 1024;

    // Собираем всё связное дерево из брёвен того же типа.
    let mut logs = Vec::new();
    let mut seen_logs = HashSet::new();
    let mut queue = VecDeque::new();
    seen_logs.insert(pos);
    queue.push_back(pos);

    while let Some(current) = queue.pop_front() {
        logs.push(current);
        if logs.len() >= MAX_LOGS {
            break;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let next = [current[0] + dx, current[1] + dy, current[2] + dz];
                    if !seen_logs.insert(next) {
                        continue;
                    }
                    let neighbor_state = game.world.block(next[0], next[1], next[2]);
                    if game.res.facts().get(neighbor_state).name == block_name {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    // Сломанный блок считается уже удалённым: ищем компоненты оставшихся
    // брёвен и роняем только те, что не имеют опоры на землю.
    let remaining: HashSet<[i32; 3]> = logs.iter().copied().filter(|p| *p != pos).collect();
    let mut visited = HashSet::new();
    let mut falling_logs = Vec::new();

    for start in remaining.iter().copied() {
        if !visited.insert(start) {
            continue;
        }
        let mut component = Vec::new();
        let mut comp_queue = VecDeque::new();
        comp_queue.push_back(start);
        while let Some(current) = comp_queue.pop_front() {
            component.push(current);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let next = [current[0] + dx, current[1] + dy, current[2] + dz];
                        if remaining.contains(&next) && visited.insert(next) {
                            comp_queue.push_back(next);
                        }
                    }
                }
            }
        }

        if !component.iter().any(|p| p[1] > pos[1]) {
            continue;
        }

        let component_set: HashSet<[i32; 3]> = component.iter().copied().collect();
        let grounded = component.iter().any(|p| {
            let below = [p[0], p[1] - 1, p[2]];
            if below == pos || component_set.contains(&below) {
                return false;
            }
            let below_state = game.world.block(below[0], below[1], below[2]);
            let facts = game.res.facts().get(below_state);
            facts.full_collision || facts.legacy_solid
        });

        if !grounded {
            falling_logs.extend(component.into_iter().filter(|p| p[1] > pos[1]));
        }
    }

    if falling_logs.is_empty() {
        return;
    }

    // Листва именно этого дерева: только листья рядом с его брёвнами,
    // для которых ближайшее бревно — ствол срубленного дерева, а не соседнего.
    // Так касающиеся кроны других деревьев остаются целыми.
    const LEAF_REACH: i32 = 3;
    const OTHER_LOG_REACH: i32 = 6;
    let tree_logs: HashSet<[i32; 3]> = logs.iter().copied().collect();

    let mut min = logs[0];
    let mut max = logs[0];
    for p in &logs {
        for axis in 0..3 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }

    let mut leaf_candidates = HashSet::new();
    for log in &logs {
        for dx in -LEAF_REACH..=LEAF_REACH {
            for dy in -LEAF_REACH..=LEAF_REACH {
                for dz in -LEAF_REACH..=LEAF_REACH {
                    let next = [log[0] + dx, log[1] + dy, log[2] + dz];
                    if tree_logs.contains(&next) {
                        continue;
                    }
                    let neighbor_state = game.world.block(next[0], next[1], next[2]);
                    if game.res.facts().get(neighbor_state).name.ends_with("_leaves") {
                        leaf_candidates.insert(next);
                    }
                }
            }
        }
    }

    let mut other_logs = Vec::new();
    for x in (min[0] - OTHER_LOG_REACH)..=(max[0] + OTHER_LOG_REACH) {
        for y in (min[1] - OTHER_LOG_REACH)..=(max[1] + OTHER_LOG_REACH) {
            for z in (min[2] - OTHER_LOG_REACH)..=(max[2] + OTHER_LOG_REACH) {
                let next = [x, y, z];
                if tree_logs.contains(&next) {
                    continue;
                }
                let state = game.world.block(x, y, z);
                if is_log_name(&*game.res.facts().get(state).name) {
                    other_logs.push(next);
                }
            }
        }
    }

    let dist_sq = |a: [i32; 3], b: [i32; 3]| -> i64 {
        let dx = i64::from(a[0] - b[0]);
        let dy = i64::from(a[1] - b[1]);
        let dz = i64::from(a[2] - b[2]);
        dx * dx + dy * dy + dz * dz
    };

    let mut leaves_to_break = Vec::new();
    for leaf in leaf_candidates {
        if leaves_to_break.len() >= MAX_LEAVES {
            break;
        }
        let tree_dist = logs
            .iter()
            .map(|log| dist_sq(leaf, *log))
            .min()
            .unwrap_or(i64::MAX);
        let other_dist = other_logs
            .iter()
            .map(|log| dist_sq(leaf, *log))
            .min()
            .unwrap_or(i64::MAX);
        if tree_dist < other_dist {
            leaves_to_break.push(leaf);
        }
    }

    for log_pos in falling_logs {
        let _ = game.destroy_block_dropping(log_pos);
    }
    for leaf_pos in leaves_to_break {
        let _ = game.destroy_block_dropping(leaf_pos);
    }
}

fn is_log_name(name: &str) -> bool {
    matches!(
        name,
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
            | "minecraft:oak_wood"
            | "minecraft:spruce_wood"
            | "minecraft:birch_wood"
            | "minecraft:jungle_wood"
            | "minecraft:acacia_wood"
            | "minecraft:dark_oak_wood"
            | "minecraft:mangrove_wood"
            | "minecraft:cherry_wood"
            | "minecraft:pale_oak_wood"
            | "minecraft:crimson_hyphae"
            | "minecraft:warped_hyphae"
            | "minecraft:stripped_oak_log"
            | "minecraft:stripped_spruce_log"
            | "minecraft:stripped_birch_log"
            | "minecraft:stripped_jungle_log"
            | "minecraft:stripped_acacia_log"
            | "minecraft:stripped_dark_oak_log"
            | "minecraft:stripped_mangrove_log"
            | "minecraft:stripped_cherry_log"
            | "minecraft:stripped_pale_oak_log"
            | "minecraft:stripped_crimson_stem"
            | "minecraft:stripped_warped_stem"
            | "minecraft:stripped_oak_wood"
            | "minecraft:stripped_spruce_wood"
            | "minecraft:stripped_birch_wood"
            | "minecraft:stripped_jungle_wood"
            | "minecraft:stripped_acacia_wood"
            | "minecraft:stripped_dark_oak_wood"
            | "minecraft:stripped_mangrove_wood"
            | "minecraft:stripped_cherry_wood"
            | "minecraft:stripped_pale_oak_wood"
            | "minecraft:stripped_crimson_hyphae"
            | "minecraft:stripped_warped_hyphae"
    )
}
