pub fn register_items(items: &mut Vec<horizon_mods::content::Item>) {
    let mut components = std::collections::BTreeMap::new();
    components.insert(
        "minecraft:item_model".to_string(),
        serde_json::json!("recipes:leather_flask"),
    );
    components.insert(
        "minecraft:item_name".to_string(),
        serde_json::json!({"translate": "item.recipes.leather_flask"}),
    );
    components.insert(
        "minecraft:max_damage".to_string(),
        serde_json::json!(6),
    );
    components.insert(
        "minecraft:damage".to_string(),
        serde_json::json!(0),
    );
    items.push(horizon_mods::content::Item {
        id: "recipes:leather_flask".to_string(),
        template: "minecraft:glass_bottle".to_string(),
        max_stack_size: Some(1),
        rarity: None,
        components,
        crafting_remainder: None,
        place_block: None,
    });
}
