//! CR 401, 701.23–24. Library searches, private looks, ordering
//! and the information retained across those instructions.

use super::*;

impl ResolveFrame {
    /// CR 608.2d. The player may put one matching card from
    /// their hand onto the battlefield without revealing the rest.
    pub(super) fn optional_hand_entry(kind: CardType) -> Effect {
        Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Hand,
            cards: vec![Selector {
                types: vec![kind],
                ..Default::default()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Battlefield { tapped: false },
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }
    }

    /// CR 700.3. Keep the group in its library while it is divided.
    pub(super) fn reveal_piles(
        &mut self,
        st: &mut GameState,
        n: u32,
        rest_to_bottom: bool,
    ) -> Vec<Proposed> {
        let player = self.controller;
        let mut cards = top_cards(st, player, n);
        if !cards.is_empty() && st.in_game(player) {
            // Public identities, no information about library order.
            cards.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
            st.emit(Event::Revealed {
                player,
                cards: cards.clone(),
            });
            self.work.push(Work::Piles {
                cards,
                step: if rest_to_bottom {
                    PileStep::BottomOpponent
                } else {
                    PileStep::Opponent
                },
            });
        }
        Vec::new()
    }

    /// CR 701.20e, 406.3. Look at the whole group privately
    /// before the linked moves. An empty library contributes no card.
    pub(super) fn exile_opponents_top_privately(
        &self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        let Some(ability) = self.ability else {
            return Vec::new();
        };
        let cards: Vec<_> = self
            .players_apnap(st, k, PlayerRef::EachOpponent)
            .into_iter()
            .flat_map(|owner| top_cards(st, owner, 1))
            .collect();
        if !cards.is_empty() {
            st.emit(Event::LookedAt {
                player: self.controller,
                cards: cards.clone(),
            });
        }
        let cause = MoveCause::ExileLinkedPrivate {
            source: self.source,
            ability,
            viewer: self.controller,
        };
        cards
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Exile, cause))
            .collect()
    }

    /// CR 406.3. Each batch records only the cards that actually
    /// entered exile. No player looks until both batches finish.
    pub(super) fn exile_pile(
        &mut self,
        st: &GameState,
        count: u32,
        cards: Vec<ObjectId>,
        step: PrivatePileStep,
    ) -> Vec<Proposed> {
        self.noted.clear();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::PrivatePiles {
            cards,
            face_up: Vec::new(),
            step,
        });
        self.work.push(Work::EndNote);
        top_cards(st, self.controller, count)
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
            .collect()
    }

    pub(super) fn search_face_down(&mut self, st: &GameState, owner: PlayerId, after: Work) {
        // CR 701.23a,d–e. Search for one card with
        // no stated quality, without revealing it.
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(after);
        self.work.push(Work::EndNote);
        let spec = ChooseSpec {
            counts: Vec::new(),
            from: CardZone::Library,
            cards: vec![card_model::Selector::default()],
            count: 1,
            must: true,
            to: CardDest::Exile,
            exile_face_down: true,
            selection: None,
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            by: if owner == self.controller {
                Chooser::Owner
            } else {
                Chooser::Player(self.controller)
            },
            shown: card_model::HandShown::No,
            discard: false,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        self.begin_card_choices(vec![owner], spec);
    }

    pub(super) fn land_search_spec() -> ChooseSpec {
        ChooseSpec {
            counts: Vec::new(),
            from: CardZone::Library,
            cards: vec![Selector {
                types: vec![CardType::Land],
                ..Selector::default()
            }],
            count: 1,
            must: false,
            to: CardDest::Battlefield { tapped: false },
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Chooser::Owner,
            shown: card_model::HandShown::No,
            discard: false,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
            exile_face_down: false,
        }
    }

    /// D-742. All participants search before anything is moved.
    pub(super) fn land_search(&mut self, order: Vec<PlayerId>) {
        self.begin_card_choices(order, Self::land_search_spec());
    }

    pub(super) fn search_names(
        &mut self,
        owner: PlayerId,
        names: Vec<alloc::string::String>,
        count: u32,
    ) {
        self.begin_card_choices(
            vec![owner],
            ChooseSpec {
                counts: Vec::new(),
                from: CardZone::Library,
                search_also: vec![CardZone::Graveyard, CardZone::Hand],
                cards: vec![Selector {
                    names,
                    ..Default::default()
                }],
                count,
                must: false,
                to: CardDest::Exile,
                reveal: false,
                shuffle: true,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Chooser::Player(self.controller),
                shown: card_model::HandShown::LookedAt,
                discard: false,
                from_all: false,
                gain_control: false,
                exile_face_down: false,
            },
        );
    }

    /// D-1066, D-1112. Accumulate only actual arrivals.
    pub(super) fn next_total_exile(
        &self,
        st: &GameState,
        p: PlayerId,
        remaining: &mut u32,
        seen: usize,
        previous: Option<ObjectId>,
    ) -> Option<ObjectId> {
        if *remaining == 0 {
            return None;
        }
        self.next_exile(st, p, seen, previous, |id| {
            *remaining = remaining.saturating_sub(chars(st, id).mana_value());
            *remaining == 0
        })
    }

    /// CR 614.6. Only this player's cards which actually arrived in
    /// exile can finish a sequence. Stop if the same object is still
    /// on top after applying replacements.
    pub(super) fn next_exile(
        &self,
        st: &GameState,
        p: PlayerId,
        seen: usize,
        previous: Option<ObjectId>,
        mut stop: impl FnMut(ObjectId) -> bool,
    ) -> Option<ObjectId> {
        if !st.in_game(p)
            || self.noted.iter().skip(seen).any(|card| {
                st.objects
                    .get(&card.object)
                    .is_some_and(|o| o.zone == Zone::Exile && o.owner == p)
                    && stop(card.object)
            })
        {
            return None;
        }
        crate::players::library_top(st, p).filter(|&id| Some(id) != previous)
    }

    /// CR 406.3. Grant access only to the objects actually exiled
    /// face down by this batch, after all replacements and moves.
    pub(super) fn note_private_play(&mut self, st: &GameState, permission: card_model::ExilePlay) {
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::GrantPrivatePlay {
            player: self.controller,
            permission,
        });
        self.work.push(Work::EndNote);
    }

    /// D-569. Exile the top cards without milling them.
    pub(super) fn exile_top(
        &self,
        st: &GameState,
        k: usize,
        who: PlayerRef,
        n: &Amount,
    ) -> Vec<Proposed> {
        let players = self.players(st, k, who);
        let cause = if let Some(ability) = self.ability
            && !ability.granted
            && ability.gained_from.is_none()
            && st.catalog.get(ability.card).abilities.iter().any(|a| {
                a.shared_exile()
                    || matches!(
                        a,
                        AbilityDef::Triggered {
                            body: Body::Effect(card_model::Mode {
                                effect: Effect::ExileSpellForLinkedCast,
                                ..
                            }),
                            ..
                        } | AbilityDef::PlayerRule {
                            rule: card_model::PlayerRule::PlayLinked,
                            ..
                        } | AbilityDef::AlternativeCost(card_model::AltCost {
                            kind: card_model::AltKind::LimitedPrice(
                                card_model::LimitedPrice::LinkedThisTurn(..)
                            ),
                            ..
                        }) | AbilityDef::Triggered {
                            intervening_if: Some(Condition::HasLinkedExile),
                            ..
                        }
                    )
            }) {
            MoveCause::LinkedExile {
                source: self.source,
                ability,
            }
        } else {
            MoveCause::Rule
        };
        self.amounts_for(st, k, n, players)
            .into_iter()
            .flat_map(|(p, n)| top_cards(st, p, n))
            .map(|o| Proposed::moving(o, Zone::Exile, cause))
            .collect()
    }

    /// CR 701.20. Reveal the prefix through the nth match or
    /// library exhaustion. Keep the original order for later placement.
    pub(super) fn reveal_until(
        st: &mut GameState,
        player: PlayerId,
        n: u32,
        matches: impl Fn(&GameState, ObjectId) -> bool,
    ) -> (Vec<ObjectId>, Vec<ObjectId>) {
        let (mut revealed, mut found) = (Vec::new(), Vec::new());
        for id in crate::players::library_cards(st, player) {
            if found.len() as u32 >= n {
                break;
            }
            revealed.push(id);
            if matches(st, id) {
                found.push(id);
            }
        }
        if !revealed.is_empty() {
            st.emit(Event::Revealed {
                player,
                cards: revealed.clone(),
            });
        }
        (revealed, found)
    }

    /// CR 713.8a, 731.3a. An object can contribute several cards
    /// to a single library, even if its top component is a token.
    pub(super) fn library_order(
        st: &GameState,
        player: PlayerId,
        originals: Vec<ObjectId>,
        end: Option<CardDest>,
    ) -> Work {
        let additional = originals
            .iter()
            .flat_map(|&old| {
                st.object(old)
                    .remaining_parts()
                    .filter(|p| !p.is_token)
                    .map(move |p| (old, p.instance))
            })
            .collect();
        Work::OrderAtDepth {
            player,
            originals,
            additional,
            end,
        }
    }

    /// CR 401.4, 401.7. Move in public target order. Order survivors
    /// privately per owner, independent of controllers and target order.
    pub(super) fn put_library_group(
        &mut self,
        st: &GameState,
        objects: Vec<ObjectId>,
        to: CardDest,
        below: u32,
    ) {
        let bottom = to == CardDest::LibraryBottom;
        for player in st.apnap_order().into_iter().rev() {
            let originals: Vec<_> = objects
                .iter()
                .copied()
                .filter(|&id| {
                    let o = st.object(id);
                    o.owner == player && (!o.is_token || o.remaining_parts().any(|p| !p.is_token))
                })
                .collect();
            if originals.len() > 1 {
                self.work.push(Self::library_order(
                    st,
                    player,
                    originals,
                    bottom.then_some(to),
                ));
            }
        }
        let moves = objects
            .into_iter()
            .map(|o| {
                let mut mv = move_to(o, to);
                if below > 0
                    && !bottom
                    && let Proposed::Move { position, .. } = &mut mv
                {
                    *position = crate::zones::LibraryPosition::Beneath(below);
                }
                mv
            })
            .collect();
        self.queue_moves(moves);
    }

    pub(super) fn plan_scry(
        &mut self,
        st: &mut GameState,
        counts: impl IntoIterator<Item = (PlayerId, u32)>,
        surveil: bool,
        mut looking: Vec<ObjectId>,
    ) {
        let mut piles = Vec::new();
        for (player, n) in counts {
            if !st.in_game(player) {
                continue;
            }
            let cards = if looking.is_empty() {
                let cards = top_cards(st, player, n);
                if !cards.is_empty() {
                    st.emit(Event::LookedAtLibrary {
                        player,
                        count: cards.len() as u32,
                    });
                }
                cards
            } else {
                core::mem::take(&mut looking)
            };
            piles.push(LibraryGroup {
                player,
                looking: cards,
                taken: Vec::new(),
            });
        }
        self.work.push(Work::ScryPlan {
            piles,
            player: 0,
            step: ScryStep::Split,
            surveil,
        });
    }

    /// CR 701.22 / 701.25: the players scry (or surveil) N.
    pub(super) fn scry(
        &mut self,
        st: &GameState,
        k: usize,
        who: PlayerRef,
        amount: &Amount,
        surveil: bool,
    ) {
        let n = self.amount(st, k, amount);
        // CR 701.22b / 701.25c: scry 0 and surveil 0 aren't events.
        if n > 0 {
            let players = self.players_apnap(st, k, who);
            if surveil {
                let rules = crate::players::in_force(st);
                let mut pending = Vec::new();
                for (i, p) in players.iter().enumerate() {
                    for r in &rules {
                        if let card_model::PlayerRule::AdditionalSurveil(extra) = r.rule
                            && r.about(*p)
                            && st.in_game(*p)
                        {
                            pending.push((i, *extra));
                        }
                    }
                }
                if !pending.is_empty() {
                    pending.reverse();
                    self.work.push(Work::SurveilExtra {
                        counts: players.into_iter().map(|p| (p, n)).collect(),
                        pending,
                    });
                    return;
                }
            }
            self.work.push(Work::Scry {
                players,
                n,
                surveil,
                looking: Vec::new(),
            });
        }
    }
}

/// CR 202.3e, 608.2d. Choices remain in their original
/// zone until the player completes the entire selection.
pub(super) fn remaining_mana_value(st: &GameState, chosen: &[ObjectId], limit: u32) -> u32 {
    chosen.iter().fold(limit, |left, &id| {
        left.saturating_sub(chars(st, id).mana_value())
    })
}

/// CR 205.3i: do the two cards have a land type in common (a basic land type, or another
/// subtype of a land)?
pub(super) fn shares_land_type(st: &GameState, a: ObjectId, b: ObjectId) -> bool {
    let (ca, cb) = (chars(st, a), chars(st, b));
    let land = |c: &Characteristics| c.card_types.contains(&CardType::Land);
    ca.land_types.iter().any(|t| cb.land_types.contains(t))
        || (land(&ca) && land(&cb) && ca.subtypes.iter().any(|t| cb.subtypes.contains(t)))
}

pub(super) fn zone_cards(st: &GameState, zone: CardZone, player: PlayerId) -> Vec<ObjectId> {
    match zone {
        CardZone::Library => crate::players::library_cards(st, player).rev().collect(),
        // CR 111.6, 111.8. A bounced token can be waiting for SBAs
        // when a later instruction asks for a card in that hand.
        CardZone::Hand => st
            .zones
            .list(Zone::Hand, player)
            .iter()
            .copied()
            .filter(|&id| crate::copy::is_card(st.object(id)))
            .collect(),
        CardZone::Graveyard => st.zones.list(Zone::Graveyard, player).clone(),
        // CR 406.3. Ownership and public status are checked at resolution.
        CardZone::Exile => st
            .zones
            .exile
            .iter()
            .copied()
            .filter(|&id| {
                let o = st.object(id);
                o.owner == player && crate::copy::is_face_up_card(o)
            })
            .collect(),
        // CR 114.3, 408.1. Only cards owned by this player in the
        // shared zone. Commander designation is a separate filter.
        CardZone::Command => st
            .zones
            .command
            .iter()
            .copied()
            .filter(|&id| {
                let o = st.object(id);
                o.owner == player && o.emblem.is_none() && crate::copy::is_card(o)
            })
            .collect(),
        CardZone::Battlefield => st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| crate::layers::controller_of(st, id) == player)
            .collect(),
    }
}

/// Does the card or permanent match any of the selectors (no selectors: anything does)?
/// Outside the battlefield a card has its printed characteristics and its owner stands in
/// for its controller.
pub(super) fn card_fits(
    st: &GameState,
    id: ObjectId,
    selectors: &[card_model::Selector],
    source: ObjectId,
    controller: PlayerId,
) -> bool {
    if selectors.is_empty() {
        return true;
    }
    let c = chars(st, id);
    selectors
        .iter()
        .any(|s| crate::layers::matches(st, s, &c, st.object(id), source, controller))
}
