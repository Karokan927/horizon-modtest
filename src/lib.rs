mod mechanics;

use mod_api::{self, BreakBlockEvent, Flow, Hooks, ServerHost};

#[derive(Default)]
struct MyMod;

#[mod_api::horizon_mod]
impl Hooks for MyMod {
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        // Передаём событие в модуль рубки деревьев
        mechanics::tree_chopper::on_break_block(host, event)
    }
}
