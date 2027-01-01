//! CR 608.2c,f, 701.20 and 701.24. One set of public reveals
//! supplies two simultaneous entry batches and a private order
//! for each library's remainder.
use super::*;

impl ResolveFrame {
    pub(in crate::frames::resolve) fn shuffle_owned_permanents(
        &mut self,
        st: &GameState,
    ) -> Vec<Proposed> {
        let players = st.apnap_order();
        let mut counts: Vec<_> = players.iter().map(|&p| (p, 0u32)).collect();
        let mut moves = Vec::new();
        for &id in &st.zones.battlefield {
            // CR 111.7, 731.3, 903.9b. Count the original permanent
            // once, even when it is a token, splits into components,
            // or a replacement sends it to a different zone.
            let owner = st.object(id).owner;
            if let Some((_, count)) = counts.iter_mut().find(|(p, _)| *p == owner) {
                *count += 1;
                moves.push(move_to(id, CardDest::LibraryTop));
            }
        }
        // Shuffle each library once, even if its owner had no permanents.
        self.work.push(Work::RevealByPermanentCount(counts));
        self.work.push(Work::Shuffle { players });
        moves
    }

    pub(super) fn reveal_by_permanent_count(
        &mut self,
        st: &mut GameState,
        counts: Vec<(PlayerId, u32)>,
    ) {
        let mut revealed = Vec::new();
        for (player, n) in counts {
            if !st.in_game(player) {
                continue;
            }
            let cards = top_cards(st, player, n);
            if !cards.is_empty() {
                revealed.extend(&cards);
                st.emit(Event::Revealed { player, cards });
            }
        }
        if revealed.is_empty() {
            return;
        }
        let mut moves = Vec::new();
        for &id in &revealed {
            let c = chars(st, id);
            if c.is(CardType::Artifact) || c.is(CardType::Creature) || c.is(CardType::Land) {
                moves.push(move_to(id, CardDest::Battlefield { tapped: false }));
            }
        }
        self.work.push(Work::EnterRevealedEnchantments(revealed));
        self.queue_moves(moves);
    }

    pub(super) fn enter_revealed_enchantments(&mut self, st: &GameState, mut cards: Vec<ObjectId>) {
        // CR 303.4f–g. Only now check legal hosts. No spell targets
        // are needed and a simultaneous entry cannot supply a host.
        cards.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library));
        let moves = cards
            .iter()
            .copied()
            .filter(|&id| chars(st, id).is(CardType::Enchantment))
            .map(|id| move_to(id, CardDest::Battlefield { tapped: false }))
            .collect();
        self.work.push(Work::OrderUnplacedCards {
            cards,
            ordered: Vec::new(),
        });
        self.queue_moves(moves);
    }

    pub(super) fn order_unplaced_cards(
        &mut self,
        st: &GameState,
        input: &mut Option<Input>,
        mut cards: Vec<ObjectId>,
        mut ordered: Vec<(PlayerId, Vec<ObjectId>)>,
    ) -> Progress {
        // CR 101.4, 401.4. Keep announcement order public. The
        // permutations remain private until everyone has chosen.
        cards.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library));
        if let Some(inp) = input.take() {
            let selection = inp
                .order()
                .iter()
                .map(|&i| {
                    let OptionDesc::Card { card } = inp.decision.options[i] else {
                        unreachable!("revealed card")
                    };
                    card
                })
                .collect();
            ordered.push((inp.decision.player, selection));
        }
        for player in st.apnap_order().into_iter().skip(ordered.len()) {
            let own: Vec<_> = cards
                .iter()
                .copied()
                .filter(|&id| st.object(id).owner == player)
                .collect();
            if own.len() > 1 {
                let options = own
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::OrderUnplacedCards { cards, ordered });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::OrderBottom,
                    Primitive::Order,
                    options,
                ));
            }
            ordered.push((player, own));
        }
        for (player, cards) in ordered.into_iter().rev() {
            if !cards.is_empty() {
                self.work.push(Work::Place {
                    player,
                    by: player,
                    cards,
                    to: CardDest::LibraryBottom,
                    random: false,
                    ordered: true,
                });
            }
        }
        Continue(())
    }
}
