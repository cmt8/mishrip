//! CR 101.4, 701.9. Hand choices, private information and discards.

use super::*;

pub(super) struct DiscardPlan {
    pub(super) who: PlayerRef,
    pub(super) amount: Amount,
    pub(super) cards: Vec<Selector>,
    pub(super) by: card_model::Picker,
    pub(super) shown: card_model::HandShown,
}

impl ResolveFrame {
    /// CR 701.50d-f. N is fixed before drawing. Discard N even
    /// if fewer were drawn. Only zero skips the action.
    pub(super) fn connive(
        &mut self,
        st: &GameState,
        actor: ActingPermanent,
        count: u32,
    ) -> Vec<Proposed> {
        self.connive_with_replacements(st, actor, count, Vec::new())
    }

    pub(super) fn connive_with_replacements(
        &mut self,
        st: &GameState,
        actor: ActingPermanent,
        count: u32,
        mut applied: Vec<crate::replacement::RepKey>,
    ) -> Vec<Proposed> {
        let player = actor.last.controller;
        if count == 0 || !st.in_game(player) {
            return Vec::new();
        }
        // CR 701.50b,d–e. Use the acting creature's current or
        // last controller. A zero instruction is no event.
        if actor.last.is(CardType::Creature)
            && let Some(key) = crate::replacement::connive_draw(st, player, &applied)
        {
            applied.push(key);
            self.work.push(Work::ConniveAfterDraw { actor, applied });
            return vec![Proposed::Draw { player }];
        }
        let choice = PlayerChoice::Connive(actor.object);
        self.work.push(Work::Connived { actor, count });
        self.begin_player_choices(choice, count, vec![player]);
        Proposed::draws(player, count).into_iter().collect()
    }

    pub(super) fn eval_discard_up_to(
        &mut self,
        st: &mut GameState,
        k: usize,
        limit: Option<u32>,
    ) -> Vec<Proposed> {
        let spec = ChooseSpec {
            counts: Vec::new(),
            exile_face_down: false,
            from: CardZone::Hand,
            cards: Vec::new(),
            count: limit.unwrap_or(u32::MAX),
            must: false,
            to: CardDest::Graveyard,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Chooser::Owner,
            shown: card_model::HandShown::No,
            discard: true,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        self.begin_card_choices(self.players_apnap(st, k, PlayerRef::You), spec);
        Vec::new()
    }

    pub(super) fn eval_owner_discard(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        amount: Amount,
        unless: Vec<Selector>,
    ) -> Vec<Proposed> {
        let n = self.amount(st, k, &amount);
        // "… unless they discard a [quality] card" (D-117).
        self.begin_player_choices(
            if unless.is_empty() {
                PlayerChoice::Discard
            } else {
                PlayerChoice::DiscardUnless {
                    unless,
                    declined: false,
                    paid: Vec::new(),
                }
            },
            n,
            self.players_apnap(st, k, who),
        );
        Vec::new()
    }

    pub(super) fn eval_discard(
        &mut self,
        st: &mut GameState,
        k: usize,
        DiscardPlan {
            who,
            amount,
            cards,
            by,
            shown,
        }: DiscardPlan,
    ) -> Vec<Proposed> {
        let count = self.amount(st, k, &amount);
        let cards = self.fix_mana_values(st, k, cards);
        let Some(by) = self.chooser(st, k, by) else {
            return Vec::new();
        };
        let spec = ChooseSpec {
            counts: Vec::new(),
            exile_face_down: false,
            from: CardZone::Hand,
            cards,
            count,
            // CR 701.9b: "discards a card" discards one if there is one.
            must: true,
            to: CardDest::Graveyard,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by,
            shown,
            discard: true,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        self.begin_card_choices(self.players_apnap(st, k, who), spec);
        Vec::new()
    }

    /// CR 701.20a. Show the entire group before any choices or moves.
    pub(super) fn reveal_hands(&mut self, st: &mut GameState, players: &[PlayerId]) {
        let mut showing = Vec::new();
        for &p in players {
            let hand = st.zones.hands[p.index()].clone();
            if st.in_game(p) && !hand.is_empty() {
                st.emit(Event::Revealed {
                    player: p,
                    cards: hand.clone(),
                });
                showing.extend(hand);
            }
        }
        if !showing.is_empty() {
            self.work.push(Work::EndShown { cards: showing });
        }
    }

    pub(super) fn eval_discard_hand(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        cards: Vec<Selector>,
        reveal: bool,
    ) -> Vec<Proposed> {
        let cards = self.fix_mana_values(st, k, cards);
        let players = self.players_apnap(st, k, who);
        // CR 701.20a: "reveals their hand and discards all nonland cards" — the
        // whole hand, to everyone; the rest is hidden again once they're discarded.
        if reveal {
            self.reveal_hands(st, &players);
        }
        players
            .into_iter()
            .flat_map(|p| st.zones.hands[p.index()].clone())
            .filter(|&card| self.fits(st, card, &cards))
            .map(|card| {
                Proposed::moving(
                    card,
                    Zone::Graveyard,
                    MoveCause::EffectDiscard { revealed: reveal },
                )
            })
            .collect()
    }

    pub(super) fn eval_random_hand_card(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        private: bool,
    ) -> Vec<Proposed> {
        if let Some(owner) = self.player(st, k, who) {
            let below = st.zones.hands[owner.index()].len() as u32;
            if below == 0 {
                return Vec::new();
            }
            let crate::actions::ActionResult::Random(i) = execute(st, GameAction::Random { below })
            else {
                unreachable!("random index")
            };
            let id = st.zones.hands[owner.index()][i as usize];
            if private {
                // Disclose a face to the observer, never the hand
                // position or the identity of a physical object.
                st.emit(Event::RandomHandLook {
                    player: self.controller,
                    owner,
                    card: Some(st.object(id).card),
                });
            } else {
                st.emit(Event::Revealed {
                    player: owner,
                    cards: vec![id],
                });
                if !st.revealed_in_hand(id) {
                    st.emit(Event::NoLongerRevealed { cards: vec![id] });
                }
            }
        }
        Vec::new()
    }
}
