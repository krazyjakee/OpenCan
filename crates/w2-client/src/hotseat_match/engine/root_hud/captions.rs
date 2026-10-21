//!427990's single simulation-stream draw precedes formatting and42d.
//!The selected original text remains external; a synthetic source without
//!that data still executes the same gameplay draw and bounded producer state.
use super::RootHud;
use crate::hotseat_match::resources::root_captions::{CaptionCatalog, CaptionKind};
use w2_sim::{random::GameRandomStream, worm_movement::MovementMatchServices};

impl RootHud {
    pub(in crate::hotseat_match) fn emit_variant(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
        catalog: &CaptionCatalog,
        kind: CaptionKind,
        selector: u32,
        name: &[u8],
    ) -> Result<(), String> {
        let draw = services
            .with_random(|random| Ok::<_, String>(random.next_u32(GameRandomStream::State1138)))?;
        if let Some(text) = catalog.format(kind, draw, name)? {
            //A full ring refuses the event AFTER its original RNG draw.
            self.caption_42d(selector, &text);
        }
        Ok(())
    }
}
