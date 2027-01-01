//! Draw replacements and the reveal window for a first draw (CR 121, 702.52, 702.94).

use super::*;

/// CR 702.52. Only a card currently in this player's graveyard can
/// replace the draw. Read the layered keywords, including grants.
pub(super) fn dredge_options(st: &GameState, player: PlayerId) -> Vec<OptionDesc> {
    let mut options = Vec::new();
    for &card in st.zones.list(Zone::Graveyard, player) {
        for keyword in &chars(st, card).keywords {
            if let card_model::Keyword::Dredge(n) = *keyword
                && n > 0
                && crate::players::has_library_cards(st, player, n as usize)
            {
                let option = OptionDesc::Dredge { card, n };
                if !options.contains(&option) {
                    options.push(option);
                }
            }
        }
    }
    options
}

impl ApplyFrame {
    /// CR 121.6b, 614.5, 616.1. The affected player has selected a
    /// replacement, possibly among several. Offer its optional action
    /// only now. Resume the queue after the entire action is complete.
    pub(super) fn draw_instead(
        &mut self,
        st: &mut GameState,
        key: RepKey,
        answer: Option<bool>,
    ) -> Option<Flow> {
        let Proposed::Draw { player } = self.queue[0].event else {
            return None;
        };
        let (source, ability, once) = match key {
            RepKey::Static {
                source, ability, ..
            } => (source, ability, None),
            RepKey::Lasting { id, index } => {
                let e = st.lasting.iter().find(|e| e.id == id)?;
                (e.source, *e.abilities.get(usize::from(index))?, Some(id))
            }
            _ => return None,
        };
        let card_model::AbilityDef::Replacement {
            replaces: card_model::Replaces::Draw(_),
            with: card_model::ReplaceWith::DrawInstead(action),
        } = st.catalog.ability(ability)
        else {
            return None;
        };
        let action = *action;
        if action.optional() && answer.is_none() {
            self.choosing = Some(key);
            return Some(Flow::ask_one(
                self.suspend(),
                player,
                ChoiceKind::MayAbility,
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        if answer == Some(false) {
            self.queue[0].applied.push(key);
            return Some(Flow::then(self.suspend()));
        }
        self.queue.remove(0);
        st.emit(Event::Replaced { source });
        // CR 611.2a, 616.1. Only the replacement actually applied
        // is spent, even if the library is empty. Its source might
        // have left the battlefield before this draw.
        let card = if let Some(id) = once {
            execute(st, GameAction::ConsumeDrawReplacement { id });
            ability.card
        } else if matches!(action, card_model::DrawAction::ExileForTurn { .. }) {
            // D-2307, CR 707.2. The play permission belongs to
            // the replacement ability, even on a copy.
            ability.card
        } else {
            st.face_card(source)
        };
        let link = matches!(action, card_model::DrawAction::ExileHidden);
        let mut action = crate::frames::resolve::ResolveFrame::without_stack(
            player,
            source,
            card,
            action.effect(),
            None,
        );
        // CR 607.2b. The replacement may be on a copy. Its
        // printed ability identifies the pair for later returns.
        if link {
            action.ability = Some(ability);
        }
        Some(Flow::Continue(vec![
            self.suspend(),
            Frame::Resolve(alloc::boxed::Box::new(action)),
        ]))
    }
}

/// CR 702.94a. The player decides before the next instruction,
/// independently of whether casting the card will be legal later.
pub(in crate::frames) fn reveal_first_draw(
    st: &mut GameState,
    player: PlayerId,
    card: ObjectId,
    input: Option<Input>,
) -> Flow {
    if !st.in_game(player)
        || !st
            .objects
            .get(&card)
            .is_some_and(|o| o.owner == player && o.zone == Zone::Hand)
    {
        return Flow::done();
    }
    // CR 121.2, 701.20c. A pending miracle decision resumes here
    // with input. Never repeat a mandatory reveal on resumption.
    if input.is_none() {
        crate::triggers::reveal_first_draw(st, player, card);
        if !catalog_abilities(st).any(|a| a.miracle_trigger_index().is_some()) {
            return Flow::done();
        }
    }
    // CR 113.2c, 607.2h, 701.20c. Each miracle ability can
    // independently reveal the card, even when already revealed.
    let links: Vec<_> = crate::layers::abilities(st, card)
        .into_iter()
        .filter_map(|(id, a)| {
            a.miracle_trigger_index()
                .map(|index| (id, card_model::AbilityId::granted(id.card, index)))
        })
        .collect();
    if let Some(answer) = input {
        for option in answer.picked() {
            let index = match option {
                OptionDesc::Card { .. } => 0,
                OptionDesc::RevealMiracle { instance, .. } => *instance,
                _ => continue,
            };
            let Some(&(_, trigger)) = links.get(index) else {
                continue;
            };
            st.emit(Event::Revealed {
                player,
                cards: vec![card],
            });
            crate::triggers::queue_card_trigger(st, card, trigger);
        }
        return Flow::done();
    }
    if links.len() > 1 {
        let options = links
            .iter()
            .enumerate()
            .map(|(instance, &(id, _))| {
                let alt = crate::frames::altcost::alt_cost(st, id);
                let price = if let card_model::AltKind::ReducedMiracle { reduction, .. } = alt.kind
                {
                    st.card_def(card)
                        .mana_cost
                        .as_ref()
                        .map(|m| m.reduced_generic(reduction))
                } else {
                    alt.cost.mana.clone()
                };
                OptionDesc::RevealMiracle {
                    card,
                    instance,
                    price,
                }
            })
            .collect();
        return Flow::ask(
            Frame::RevealFirstDraw { player, card },
            player,
            ChoiceKind::RevealFirstDraw,
            Primitive::PickN {
                min: 0,
                max: links.len(),
            },
            options,
        );
    }
    let mut options = vec![OptionDesc::Decline];
    if !links.is_empty() {
        options.insert(0, OptionDesc::Card { card });
    }
    Flow::ask_one(
        Frame::RevealFirstDraw { player, card },
        player,
        ChoiceKind::RevealFirstDraw,
        options,
    )
}
