//! CR 702.131, 702.195. See rules notes D-436 and D-1708.

use crate::actions::{GameAction, execute};
use crate::ids::PlayerId;
use crate::state::GameState;
use card_model::Keyword;

/// CR 702.131a. On an instant or sorcery check the controller
/// during resolution, before any following instruction.
pub(crate) fn spell(st: &mut GameState, player: PlayerId) {
    let view = crate::layers::view(st);
    if !st.player(player).citys_blessing
        && st
            .zones
            .battlefield
            .iter()
            .filter(|&&id| view[&id].controller == player)
            .nth(9)
            .is_some()
    {
        execute(st, GameAction::GetCitysBlessing { player });
    }
}

/// CR 702.131b–d, 702.195a–c. Each designation invalidates the layer cache.
/// Consult one complete layered view for simultaneous entrants.
pub(crate) fn sync(st: &mut GameState) {
    if st.zones.battlefield.len() < 3 {
        return;
    }
    loop {
        let view = crate::layers::view(st);
        let mut eligible = alloc::vec::Vec::new();
        let mut stories = alloc::vec::Vec::new();
        for id in &st.zones.battlefield {
            let c = &view[id];
            let player = c.controller;
            if c.has(Keyword::Ascend)
                && st.in_game(player)
                && !st.player(player).citys_blessing
                && !eligible.contains(&player)
                && st
                    .zones
                    .battlefield
                    .iter()
                    .filter(|&&id| view[&id].controller == player)
                    .nth(9)
                    .is_some()
            {
                eligible.push(player);
            }
            if c.has(Keyword::Storied)
                && st.in_game(player)
                && !st.player(player).enduring_story
                && !stories.contains(&player)
                && st
                    .zones
                    .battlefield
                    .iter()
                    .filter(|&&id| view[&id].controller == player && view[&id].is_historic())
                    .nth(2)
                    .is_some()
            {
                stories.push(player);
            }
        }
        if eligible.is_empty() && stories.is_empty() {
            return;
        }
        for player in eligible {
            execute(st, GameAction::GetCitysBlessing { player });
        }
        for player in stories {
            execute(st, GameAction::GetEnduringStory { player });
        }
    }
}
