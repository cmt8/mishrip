//! CR 701.23–24. Resolve search conditions, limits and choices before
//! queuing the search or destination steps.

use super::*;

pub(super) struct ChooseCardsPlan {
    pub(super) who: PlayerRef,
    pub(super) from: CardZone,
    pub(super) cards: Vec<Selector>,
    pub(super) count: Amount,
    pub(super) must: bool,
    pub(super) to: CardDest,
    pub(super) reveal: bool,
    pub(super) shuffle: bool,
    pub(super) optional: bool,
    pub(super) share_land_type: bool,
    pub(super) selection: Option<card_model::CardSelectionRule>,
    pub(super) by: card_model::Picker,
    pub(super) shown: card_model::HandShown,
    pub(super) from_all: bool,
    pub(super) gain_control: bool,
    pub(super) search_also: Vec<CardZone>,
}

impl ResolveFrame {
    pub(super) fn eval_search_while_behind(
        &mut self,
        k: usize,
        kind: card_model::BasicLandType,
    ) -> Vec<Proposed> {
        // D-628. The first entry (including replacements)
        // completes before the repeat condition is tested.
        let land = Selector {
            types: vec![CardType::Land],
            ..Default::default()
        };
        let search = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: vec![Selector {
                subtypes: vec![kind.name().into()],
                ..land.clone()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Battlefield { tapped: true },
            reveal: false,
            shuffle: false,
            optional: true,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            from_all: false,
            gain_control: false,
            search_also: Vec::new(),
        };
        let repeat = Effect::If {
            test: Condition::OpponentControlsMore(land),
            then: Box::new(search.clone()),
        };
        self.work.push(Work::ShuffleSearchers(Vec::new()));
        self.queue_effect(k, repeat);
        self.queue_effect(k, search);
        Vec::new()
    }

    pub(super) fn eval_divide_search(
        &mut self,
        st: &mut GameState,
        k: usize,
        limit: u32,
        choose: u32,
        different_names: bool,
        to_hand: bool,
    ) -> Vec<Proposed> {
        if let Some(Target::Player(opponent)) = self.target_at(st, k, 0) {
            let search = Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                cards: Vec::new(),
                count: Amount::Fixed(limit),
                must: !different_names,
                to: CardDest::Stay,
                reveal: true,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: different_names.then_some(card_model::CardSelectionRule::DifferentNames),
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            };
            self.work.push(Work::Shuffle {
                players: vec![self.controller],
            });
            self.work.push(Work::DivideFound {
                opponent,
                choose,
                to_hand,
            });
            self.queue_effect(k, Effect::Note(Box::new(search)));
        }
        Vec::new()
    }

    pub(super) fn eval_offer_target_exile_for_lands(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        let targets: Vec<_> = (0..self.targets[k].len())
            .filter_map(|i| match self.target_at(st, k, i)? {
                Target::Object(id) => Some(id),
                _ => None,
            })
            .collect();
        let order = st
            .apnap_order()
            .into_iter()
            .filter(|&p| {
                targets
                    .iter()
                    .any(|&id| crate::layers::controller_of(st, id) == p)
            })
            .collect();
        self.begin_player_choices(PlayerChoice::OfferTargetExile(targets), 1, order);
        Vec::new()
    }

    pub(super) fn eval_search_exile_rest(
        &mut self,
        st: &mut GameState,
        k: usize,
        count: u32,
    ) -> Vec<Proposed> {
        // CR 101.2, 609.3. Even if the library search
        // is barred, the graveyard is still searchable.
        let (from, search_also) = if crate::players::own_search_prohibited(st, self.controller) {
            (CardZone::Graveyard, Vec::new())
        } else {
            (CardZone::Library, vec![CardZone::Graveyard])
        };
        let search = Effect::ChooseCards {
            who: PlayerRef::You,
            from,
            cards: Vec::new(),
            count: Amount::Fixed(count),
            must: true,
            to: CardDest::Stay,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also,
            from_all: false,
            gain_control: false,
        };
        self.work.push(Work::ExileUnchosen);
        self.queue_effect(k, Effect::Note(Box::new(search)));
        Vec::new()
    }

    pub(super) fn eval_choose_cards(
        &mut self,
        st: &mut GameState,
        k: usize,
        ChooseCardsPlan {
            who,
            from,
            cards,
            count,
            must,
            to,
            reveal,
            shuffle,
            optional,
            share_land_type,
            selection,
            by,
            shown,
            from_all,
            gain_control,
            search_also,
        }: ChooseCardsPlan,
    ) -> Vec<Proposed> {
        // CR 701.20a. Reveal all hands before choosing in any of
        // them. This instruction still happens if the exile cannot.
        if from == CardZone::Hand
            && shown == card_model::HandShown::Revealed
            && selection == Some(card_model::CardSelectionRule::ExileUntilSourceLeaves)
        {
            self.reveal_hands(st, &self.players_apnap(st, k, who));
        }
        // CR 610.3b. A source that already left cannot start
        // this duration. Phasing did not cause a zone change.
        if selection == Some(card_model::CardSelectionRule::ExileUntilSourceLeaves)
            && !st
                .objects
                .get(&self.source)
                .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
        {
            return Vec::new();
        }
        // CR 608.2h: how many is worked out once, now.
        let count = self.amount(st, k, &count);
        if from == CardZone::Hand && !search_also.is_empty() && count == 0 {
            return Vec::new();
        }
        let cards = self.fix_mana_values(st, k, cards);
        let Some(by) = self.chooser(st, k, by) else {
            return Vec::new();
        };
        // CR 508.5. Use the current defending player or
        // the last before removal. The chosen hand then
        // identifies the permitted attack destinations.
        let order = if to == CardDest::AttackDefenderOrWalker {
            st.combat
                .as_ref()
                .and_then(|combat| combat.defending_player(self.source))
                .or(self.facts.player)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect()
        } else if selection == Some(card_model::CardSelectionRule::RandomPlayer) {
            // CR 608.2d. Commit the selected seat before filtering
            // its zone. A miss is final. The pending choice retains
            // this order across saves without drawing again.
            let players = self.players_apnap(st, k, who);
            if players.is_empty() {
                return Vec::new();
            }
            let crate::actions::ActionResult::Random(index) = execute(
                st,
                GameAction::Random {
                    below: players.len() as u32,
                },
            ) else {
                unreachable!("random player")
            };
            let player = players[index as usize];
            st.emit(Event::RandomPlayerChosen {
                chooser: self.controller,
                player,
            });
            vec![player]
        } else {
            self.players_apnap(st, k, who)
        };
        let spec = ChooseSpec {
            counts: Vec::new(),
            exile_face_down: false,
            from,
            cards,
            count,
            must,
            to,
            reveal,
            shuffle,
            optional,
            share_land_type,
            selection,
            by,
            shown,
            discard: false,
            search_also,
            from_all,
            gain_control,
        };
        if selection == Some(card_model::CardSelectionRule::GiveOneLand) {
            // D-2713. Complete each optional search and its tapped
            // entries before the next opponent decides. The usual
            // search tracking records misses but excludes declines.
            self.work.push(Work::ShuffleSearchers(Vec::new()));
            for player in order.into_iter().rev() {
                self.begin_card_choices(
                    vec![player],
                    ChooseSpec {
                        shuffle: false,
                        ..spec.clone()
                    },
                );
            }
        } else {
            self.begin_card_choices(order, spec);
        }
        Vec::new()
    }
}
