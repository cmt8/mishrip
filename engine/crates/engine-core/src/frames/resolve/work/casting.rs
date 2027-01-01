//! CR 608.2g. Resolve cast permissions and make the cast or play choice
//! before returning to the suspended instruction sequence.

use super::*;

pub(super) struct ExileForCastStep {
    pub(super) rule: card_model::ExileForCast,
    pub(super) players: Vec<PlayerId>,
    pub(super) found: Vec<ObjectId>,
    pub(super) seen: usize,
    pub(super) previous: Vec<ObjectId>,
    pub(super) value: u32,
}

#[derive(Clone, Copy)]
pub(super) enum PlayPool {
    Stored,
    ForLife(u16),
    SingleForPrice { card: ObjectId, price: u16 },
    OpponentsExile,
}

pub(super) struct PlayNowStep {
    pub(super) pool: PlayPool,
    pub(super) caster: Option<PlayerId>,
    pub(super) any_type: bool,
    pub(super) shared_limit: Option<u32>,
    pub(super) private_hand: bool,
    pub(super) cards: Vec<ObjectId>,
    pub(super) faces: bool,
    pub(super) cast_only: bool,
    pub(super) spells: Vec<card_model::Selector>,
    pub(super) free: bool,
    pub(super) optional: bool,
    pub(super) left: Option<u32>,
}

impl ResolveFrame {
    pub(super) fn resume_cast_for_discard(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        card: ObjectId,
    ) -> Progress {
        let p = self.controller;
        if let Some(inp) = input.take() {
            let face = match inp.picked_one() {
                None => return Continue(()),
                Some(OptionDesc::Card { .. }) => 0,
                Some(OptionDesc::CastFace { face, .. }) => *face,
                _ => unreachable!(),
            };
            let by = self.object.unwrap_or(self.source);
            let mut cast =
                crate::frames::cast::CastFrame::during_resolution(p, card, face, false, by);
            cast.discard_instead = true;
            return Break(Pause::push(Frame::cast(cast)));
        }
        // CR 601.3e, 118.9a. The card in exile qualified,
        // now check each spell. No second alternative price.
        if !st.in_game(p) {
            return Continue(());
        }
        let options: Vec<_> = core::iter::once(0)
            .chain(crate::frames::cast::castable_faces(st, card))
            .filter(|&face| crate::frames::cast::can_cast_for_discard(st, p, card, face))
            .map(|face| {
                if face == 0 {
                    OptionDesc::Card { card }
                } else {
                    OptionDesc::CastFace { card, face }
                }
            })
            .collect();
        if !options.is_empty() {
            self.work.push(Work::CastForDiscard { card });
            return Break(Pause::Ask(
                p,
                ChoiceKind::CastForDiscard,
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_exile_for_cast(
        &mut self,
        st: &mut GameState,
        ExileForCastStep {
            rule,
            players,
            mut found,
            seen,
            previous,
            value,
        }: ExileForCastStep,
    ) -> Progress {
        use card_model::ExileForCast;
        // CR 608.2f. Exile the next card from each unfinished
        // library together. Test the actual arrivals in exile.
        for n in &self.noted[seen..] {
            if !n.findable
                || !st
                    .objects
                    .get(&n.object)
                    .is_some_and(|o| o.zone == Zone::Exile)
            {
                continue;
            }
            let c = chars(st, n.object);
            if match rule {
                ExileForCast::FirstNonland(_)
                | ExileForCast::FreeFirstNonland
                | ExileForCast::SuspendNonland(_)
                | ExileForCast::DamagedPlayerNonlandForLife { .. }
                | ExileForCast::DiscardForNonland
                | ExileForCast::OpponentNonland
                | ExileForCast::ShuffleEachThenNonland => !c.is(CardType::Land),
                ExileForCast::LowerLegendary => {
                    !c.is(CardType::Land)
                        && c.supertypes.contains(&card_model::Supertype::Legendary)
                        && c.mana_value() < value
                }
                _ => c.is(CardType::Instant) || c.is(CardType::Sorcery),
            } {
                found.push(n.object);
            }
        }
        let tops: Vec<_> = players
            .iter()
            .copied()
            .filter(|p| {
                st.in_game(*p)
                    && !found
                        .iter()
                        .any(|id| st.objects.get(id).is_some_and(|o| o.owner == *p))
            })
            .filter_map(|p| crate::players::library_top(st, p))
            .filter(|id| !previous.contains(id))
            .collect();
        if !tops.is_empty() {
            let moves = tops
                .iter()
                .map(|&id| Proposed::moving(id, Zone::Exile, MoveCause::Rule))
                .collect();
            self.work.push(Work::ExileForCast {
                rule,
                players,
                found,
                seen: self.noted.len(),
                previous: tops,
                value,
            });
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        self.noting = None;
        if let ExileForCast::SuspendNonland(time) = rule {
            self.noted.clear();
            if let Some(&id) = found.first() {
                self.suspend_exiled_card(st, id, time);
            }
            return Continue(());
        }
        if let ExileForCast::DamagedPlayerNonlandForLife { price } = rule {
            // CR 118.9a. Offer this exact card at the mandatory price
            // and leave all other cards where they went.
            self.noted.clear();
            if let Some(&card) = found.first() {
                self.work.push(Work::PlayCopyForPrice { card, price });
            }
            return Continue(());
        }
        if rule == ExileForCast::DiscardForNonland {
            self.noted.clear();
            if let Some(&card) = found.first() {
                self.work.push(Work::CastForDiscard { card });
            }
            return Continue(());
        }
        if rule == ExileForCast::OpponentNonland {
            // CR 400.7, 611.2a. Preserve only the found card
            // for the following permission. Earlier cards stay
            // exiled and no play happens during resolution.
            self.noted.retain(|n| found.contains(&n.object));
            return Continue(());
        }
        if rule == ExileForCast::ShuffleEachThenNonland {
            // CR 608.2e–g. Finish every library first.
            // Offer casts in APNAP order even if the
            // players found matches in a different order.
            for player in players.into_iter().rev() {
                if let Some(&card) = found.iter().find(|&&id| st.object(id).owner == player) {
                    self.work.push(Work::PlayNow {
                        caster: Some(player),
                        any_type: false,
                        private_hand: false,
                        shared_limit: None,
                        cards: vec![card],
                        cast_only: true,
                        spells: Vec::new(),
                        free: true,
                        optional: true,
                        left: Some(1),
                        faces: true,
                    });
                }
            }
            self.noted.retain(|n| !found.contains(&n.object));
            self.work.push(Work::ReturnCascaded);
            return Continue(());
        }
        // CR 601.3e. Check restrictions on the spell
        // against each proposed face after a match.
        let (spells, limit) = match rule {
            ExileForCast::FreeFirstNonland => {
                self.noted.clear();
                (Vec::new(), 1)
            }
            ExileForCast::FirstNonland(max) => {
                use card_model::ExiledSpellLimit;
                self.noted.clear();
                if let Some(&card) = found.first() {
                    self.work.push(Work::DiscoverHand { card });
                }
                let cap = match max {
                    ExiledSpellLimit::Fixed(n) => n,
                    ExiledSpellLimit::BelowControlledLands(kind) => {
                        let view = crate::layers::view(st);
                        let count = st
                            .zones
                            .battlefield
                            .iter()
                            .filter(|id| {
                                let c = &view[id];
                                c.controller == self.controller && c.has_subtype(kind.name())
                            })
                            .count() as u32;
                        // A strict zero bound allows no spell. Leave just
                        // the hand fallback queued for any match.
                        let Some(cap) = count.checked_sub(1) else {
                            return Continue(());
                        };
                        cap
                    }
                    ExiledSpellLimit::LifeGainedThisTurn => {
                        st.player(self.controller).life_gained_this_turn
                    }
                };
                (
                    vec![Selector {
                        mana_value_max: Some(cap),
                        ..Selector::default()
                    }],
                    1,
                )
            }
            ExileForCast::EachOpponent(limit) => (
                [CardType::Instant, CardType::Sorcery]
                    .into_iter()
                    .map(|ty| Selector {
                        types: vec![ty],
                        ..Selector::default()
                    })
                    .collect(),
                limit,
            ),
            _ => {
                self.work.push(Work::ReturnCascaded);
                (Vec::new(), 1)
            }
        };
        if !found.is_empty() {
            self.work.push(Work::PlayNow {
                caster: None,
                any_type: false,
                private_hand: false,
                shared_limit: None,
                cards: found.clone(),
                cast_only: true,
                spells,
                free: true,
                optional: true,
                left: Some(limit),
                faces: true,
            });
        }
        if matches!(rule, ExileForCast::EachOpponent(_)) {
            // CR 701.24d. Shuffle even if every library had
            // a match on top. Uncast matches stay in exile.
            let moves: Vec<_> = self
                .findable_noted(st)
                .into_iter()
                .filter(|id| !found.contains(id))
                .map(|id| move_to(id, CardDest::LibraryBottom))
                .collect();
            self.noted.clear();
            self.work.push(Work::Shuffle { players });
            if !moves.is_empty() {
                let apply = self.apply(st, moves);
                return Break(Pause::push(apply));
            }
        }
        Continue(())
    }

    pub(super) fn resume_cascade(&mut self, st: &mut GameState, mut search: Work) -> Progress {
        let caster = if let Work::Discover { player, .. } = &search {
            *player
        } else if let Work::FindDifferent { player, .. } | Work::FindSpellType { player, .. } =
            &search
        {
            self.noting = Some(Noting {
                tokens_from: st.next_card_instance,
                only_to: Some(Zone::Exile),
                follow_actual: false,
                count_permanents: false,
            });
            Some(*player)
        } else {
            None
        };
        let p = caster.unwrap_or(self.controller);
        // Cascade uses a strict comparison, discover an
        // inclusive one. At zero only discover can match.
        let max = match search {
            Work::Discover { limit, .. } => Some(limit),
            Work::FindDifferent { .. } | Work::FindSpellType { .. } => None,
            _ if self.facts.spell_mana_value != 0 => {
                self.facts.spell_value(st, self.subject).checked_sub(1)
            }
            _ => self.facts.amount.checked_sub(1),
        };
        let hit = self.noted.last().map(|n| n.object).filter(|&card| {
            if !st.objects.get(&card).is_some_and(|o| o.zone == Zone::Exile) {
                return false;
            }
            // CR 702.85a. This first comparison uses the card
            // in exile, e.g. both halves of a split card.
            let c = chars(st, card);
            if let Work::FindSpellType {
                types, previous, ..
            } = &search
            {
                // CR 205.2a. A land can be a match (for
                // instance an artifact land) even though
                // there may be no legal face to cast.
                return previous.is_some_and(|(_, seen)| self.noted.len() > seen)
                    && types.iter().any(|&kind| c.is(kind));
            }
            if c.is(CardType::Land) {
                return false;
            }
            if let Work::FindDifferent { name, .. } = &search {
                // CR 201.2c. The exiled card must have at least
                // one name. A face-down spell can have none.
                let def = st.card_def(card);
                return printed_names(def).next().is_some()
                    && !printed_names(def).any(|s| name.split(" // ").any(|n| n == s));
            }
            max.is_some_and(|n| c.mana_value() <= n)
        });
        if hit.is_none()
                        && st.in_game(p)
                        // CR 111.8. A token shuffled in by a prior
                        // instruction is not a card and cannot move again.
                        && let Some(top) = crate::players::library_top(st, p)
                        && !matches!(&search,Work::FindSpellType{previous:Some((old,_)),..} if *old==top)
        {
            if let Work::FindSpellType { previous, .. } = &mut search {
                *previous = Some((top, self.noted.len()));
            }
            self.work.push(search);
            let apply = self.apply(
                st,
                vec![Proposed::moving(top, Zone::Exile, MoveCause::Rule)],
            );
            return Break(Pause::push(apply));
        }
        // CR 701.57c. Measure the last card in exile, before
        // a face is chosen or the card changes zones. A land
        // can be the last card if the library was exhausted.
        if let Work::Discover { limit, .. } = search
            && let Some(Work::Discovered {
                reward: Some((_, count)),
                ..
            }) = self.work.last_mut()
            && let Some(n) = self.noted.last()
            && st
                .objects
                .get(&n.object)
                .is_some_and(|o| o.zone == Zone::Exile)
        {
            *count = limit.saturating_sub(chars(st, n.object).mana_value());
        }
        self.noting = None;
        self.work.push(Work::ReturnCascaded);
        if let Some(card) = hit {
            if matches!(search, Work::Discover { .. }) {
                self.work.push(Work::DiscoverHand { card });
            }
            // CR 601.3e. Check the spell separately, including
            // each face that can be cast and any additional cost.
            self.work.push(Work::PlayNow {
                caster,
                any_type: false,
                private_hand: false,
                shared_limit: None,
                cards: vec![card],
                cast_only: true,
                spells: if matches!(
                    search,
                    Work::FindDifferent { .. } | Work::FindSpellType { .. }
                ) {
                    Vec::new()
                } else {
                    vec![Selector {
                        mana_value_max: max,
                        ..Selector::default()
                    }]
                },
                free: true,
                optional: true,
                left: Some(1),
                faces: true,
            });
        }
        // CR 702.85b. The work stack runs these choices before the
        // cast offer or, without a hit, before returning the group.
        // Each rule sees only lands still in this cascade's exile.
        if matches!(search, Work::Cascade) {
            self.work.extend(
                crate::players::in_force(st)
                    .into_iter()
                    .filter(|r| matches!(r.rule, card_model::PlayerRule::CascadeLand) && r.about(p))
                    .map(|_| Work::PutOneExiledLandTapped),
            );
        }
        Continue(())
    }

    pub(super) fn resume_miracle(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        card: ObjectId,
        ability: card_model::AbilityId,
    ) -> Progress {
        let miracle = st
            .catalog
            .ability(ability)
            .miracle_trigger_index()
            .is_some();
        let zone = if miracle { Zone::Hand } else { Zone::Exile };
        let Some(o) = st.objects.get(&card).filter(|o| o.zone == zone) else {
            return Continue(());
        };
        let p = if miracle { self.controller } else { o.owner };
        let object = self.object.expect("linked casting trigger on the stack");
        if let Some(inp) = input.take() {
            if let Some(OptionDesc::CastWith { face, .. }) = inp.picked_one() {
                let mut cast = crate::frames::cast::CastFrame::during_resolution(
                    p, card, *face, false, object,
                );
                cast.alt = Some(ability);
                return Break(Pause::push(Frame::cast(cast)));
            }
        } else {
            // CR 709.3. A split card or Room can only
            // cast one half. Check and price each as a spell.
            let mut faces = vec![0];
            if miracle {
                faces.extend(crate::frames::cast::castable_faces(st, card));
            }
            let options: Vec<_> = faces
                .into_iter()
                .filter(|&face| {
                    crate::frames::cast::can_cast_during_resolution(
                        st,
                        p,
                        card,
                        face,
                        false,
                        Some(ability),
                    )
                })
                .map(|face| OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                })
                .collect();
            if !options.is_empty() {
                self.work.push(if miracle {
                    Work::Miracle { card, ability }
                } else {
                    Work::Madness { card, ability }
                });
                return Break(Pause::Ask(
                    p,
                    ChoiceKind::PlayNow {
                        object,
                        free: false,
                    },
                    Primitive::PickN { min: 0, max: 1 },
                    options,
                ));
            }
        }
        // A declined miracle remains in the player's hand.
        if miracle {
            return Continue(());
        }
        // CR 702.35a. Same result when declined or impossible.
        let mv = Proposed::moving(card, Zone::Graveyard, MoveCause::MadnessUncast);
        let apply = self.apply(st, vec![mv]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_bargain_cast(&mut self, st: &mut GameState, max_mana_value: u32) {
        let [card] = self.findable_noted(st)[..] else {
            return;
        };
        let o = st.object(card);
        if o.zone != Zone::Exile || o.face_down != Some(card_model::FaceDown::Exiled) {
            return;
        }
        execute(
            st,
            GameAction::LookInExile {
                object: card,
                player: self.controller,
            },
        );
        self.work.push(Work::UncastToHand { card });
        if st
            .stack_object(self.source)
            .is_some_and(|s| s.optional == Some(card_model::OptionalCostKind::Bargain))
        {
            self.work.push(Work::PlayNow {
                caster: None,
                any_type: false,
                private_hand: false,
                shared_limit: None,
                cards: vec![card],
                faces: true,
                cast_only: true,
                spells: vec![card_model::Selector {
                    mana_value_max: Some(max_mana_value),
                    ..Default::default()
                }],
                free: true,
                optional: true,
                left: Some(1),
            });
        }
    }

    pub(super) fn resume_play_now(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        PlayNowStep {
            pool,
            caster,
            any_type,
            shared_limit,
            private_hand,
            mut cards,
            faces,
            cast_only,
            spells,
            free,
            optional,
            left,
        }: PlayNowStep,
    ) -> Progress {
        let p = caster.unwrap_or(self.controller);
        if shared_limit.is_some() {
            // CR 601.2h. Costs paid for the previous cast may
            // have put a fresh card into either zone.
            cards.clear();
            cards.extend_from_slice(&st.zones.hands[p.index()]);
            cards.extend_from_slice(&st.zones.graveyards[p.index()]);
        }
        // What can be played now: a spell that can be cast (608.2g: whatever
        // its timing), or — "play" — a land, only on the player's turn with a
        // land play left (CR 305.2b, 305.3; it is that land play).
        let playable =
            |st: &GameState, c: ObjectId, face: u8, alt: Option<card_model::AbilityId>| {
                let Some(o) = st.objects.get(&c) else {
                    return false;
                };
                if !matches!(
                    o.zone,
                    Zone::Hand | Zone::Graveyard | Zone::Exile | Zone::Library | Zone::Command
                ) {
                    return false;
                }
                let proposed = crate::layers::chars_as(st, c, face);
                if shared_limit.is_some_and(|left| {
                    !(proposed.is(CardType::Instant) || proposed.is(CardType::Sorcery))
                        || proposed.mana_value() > left
                }) {
                    return false;
                }
                if proposed.is(CardType::Land) {
                    return alt.is_none()
                        && !cast_only
                        && st.turn.active == p
                        && crate::players::land_play_left(st, p);
                }
                (spells.is_empty()
                    || spells.iter().any(|s| {
                        let s = crate::chosen::bind_for(st, s, self.source);
                        crate::targeting::card_matches_as(st, c, face, &s)
                    }))
                    && crate::frames::cast::can_cast_payment(st, p, c, face, free, alt, any_type)
            };
        if let Some(inp) = input.take() {
            let mut alt = None;
            let (card, face) = match inp.picked_one() {
                None => return Continue(()), // declined
                Some(OptionDesc::LimitedCast {
                    source,
                    ability,
                    card,
                    face,
                    ..
                }) => {
                    alt = Some(*ability);
                    execute(
                        st,
                        GameAction::UsePrice {
                            source: *source,
                            ability: *ability,
                            player: p,
                        },
                    );
                    (*card, *face)
                }
                Some(OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                }) => {
                    alt = Some(*ability);
                    (*card, *face)
                }
                Some(OptionDesc::Card { card }) => (*card, 0),
                Some(
                    OptionDesc::CastFace { card, face } | OptionDesc::PlayLandFace { card, face },
                ) => (*card, *face),
                Some(OptionDesc::CastFaceDown { card, how }) => {
                    execute(
                        st,
                        GameAction::FaceDown {
                            object: *card,
                            how: *how,
                        },
                    );
                    (*card, 0)
                }
                o => unreachable!("not a playable card: {o:?}"),
            };
            // CR 406.3a. Only the chosen play makes the card public.
            if matches!(
                st.object(card).face_down,
                Some(
                    card_model::FaceDown::Hideaway
                        | card_model::FaceDown::Exiled
                        | card_model::FaceDown::Foretell
                )
            ) {
                execute(st, GameAction::RevealInExile { object: card });
            }
            cards.retain(|c| *c != card);
            let left = left.map(|n| n.saturating_sub(1));
            if let (PlayPool::OpponentsExile, Some(left @ 1..)) = (pool, left) {
                self.work.push(Work::PlayOpponentsExile { left });
            } else if left != Some(0) {
                self.work.push(Work::PlayNow {
                    caster,
                    any_type,
                    private_hand,
                    shared_limit: shared_limit.map(|left| {
                        left.saturating_sub(crate::layers::chars_as(st, card, face).mana_value())
                    }),
                    cards,
                    faces,
                    cast_only,
                    spells: spells.clone(),
                    free,
                    optional,
                    left,
                });
            }
            if crate::layers::chars_as(st, card, face).is(CardType::Land) {
                // CR 305.2a: it counts as the turn's land play.
                st.record_land_play(p, card);
                let mut mv = Proposed::moving(card, Zone::Battlefield, MoveCause::PlayLand);
                if let Proposed::Move {
                    controller,
                    face: up,
                    ..
                } = &mut mv
                {
                    *controller = Some(p);
                    *up = face;
                }
                let apply = self.apply(st, vec![mv]);
                return Break(Pause::push(apply));
            }
            // CR 608.2g: cast now; this resolution goes on after it (no
            // priority in between).
            let by = self.object.unwrap_or(self.source);
            let mut frame = crate::frames::cast::CastFrame::during_resolution_with_mana(
                p, card, face, free, by, any_type,
            );
            frame.alt = alt;
            // A resolving spell can grant the same graveyard
            // replacement as a triggered ability. Bind the
            // grant to this cast, including on a spell copy.
            if (shared_limit.is_some()
                || (self.ability.is_none() && st.object(card).zone == Zone::Graveyard))
                && let Some(index) =
                    st.catalog.get(self.card).abilities.iter().position(|a| {
                        matches!(a, AbilityDef::Spell(_)) && a.recast_exile().is_some()
                    })
            {
                frame.zone_permission = Some((
                    self.source,
                    card_model::AbilityId::printed(self.card, index as u16),
                ));
            }
            return Break(Pause::push(Frame::cast(frame)));
        }
        let mut options = Vec::new();
        // CR 701.20e. Spectators cannot infer that
        // a private group contained no legal spell.
        let mut hidden = ((private_hand
            || shared_limit.is_some()
            || matches!(self.work.last(), Some(Work::LandUnlessCast { .. })))
            && !st.zones.hands[p.index()].is_empty())
            || matches!(self.work.last(), Some(Work::FinishHandLook(_)))
            || matches!(self.work.last(), Some(Work::FinishLibraryCast { kind, .. }) if kind.private());
        for &card in &cards {
            // CR 406.3a. Determine legal faces, targets and costs
            // privately. Even an unplayable card gets a decision,
            // so spectators cannot infer its playability.
            let mut preview;
            if st.objects.get(&card).is_some_and(|o| {
                o.face_down == Some(card_model::FaceDown::Exiled) && !o.exile_viewers.contains(&p)
            }) {
                continue;
            }
            let st = if st.objects.get(&card).is_some_and(|o| {
                matches!(
                    o.face_down,
                    Some(
                        card_model::FaceDown::Hideaway
                            | card_model::FaceDown::Exiled
                            | card_model::FaceDown::Foretell
                    )
                )
            }) {
                hidden = true;
                preview = st.clone();
                execute(&mut preview, GameAction::RevealInExile { object: card });
                &preview
            } else {
                &*st
            };
            if let PlayPool::ForLife(price) | PlayPool::SingleForPrice { price, .. } = pool {
                // CR 118.9a. The permission itself prescribes the price.
                // Check the proposed face before offering that exact cast.
                let ability = card_model::AbilityId::granted(self.card, price);
                for face in core::iter::once(0).chain(crate::frames::cast::castable_faces(st, card))
                {
                    if playable(st, card, face, Some(ability)) {
                        options.push(OptionDesc::CastWith {
                            card,
                            face,
                            ability,
                        });
                    }
                }
                continue;
            }
            let limited = |face, opts: &mut Vec<OptionDesc>| {
                if free {
                    return;
                }
                for (source, ability) in crate::players::battlefield_prices(st, p, card, face) {
                    if playable(st, card, face, Some(ability)) {
                        opts.push(OptionDesc::LimitedCast {
                            card,
                            face,
                            source,
                            ability,
                            route: crate::decision::PriceRoute::Normal,
                        });
                    }
                }
            };
            let alternatives = |face, opts: &mut Vec<OptionDesc>| {
                if !free {
                    for ability in crate::frames::altcost::compatible_prices(st, p, card, face) {
                        if crate::frames::altcost::may_begin(st, p, card, face, ability, true)
                            && playable(st, card, face, Some(ability))
                        {
                            opts.push(OptionDesc::CastWith {
                                card,
                                face,
                                ability,
                            });
                        }
                    }
                }
            };
            limited(0, &mut options);
            alternatives(0, &mut options);
            if playable(st, card, 0, None) {
                options.push(OptionDesc::Card { card });
            }
            // CR 118.9a, 708.4. A free cast already has
            // its alternative cost. Otherwise check the
            // resolving permission on the face-down spell.
            if !free
                && let Some((how, preview)) = crate::frames::cast::face_down_preview(st, card)
                && playable(&preview, card, 0, None)
            {
                options.push(OptionDesc::CastFaceDown { card, how });
            }
            if faces && st.objects.contains_key(&card) {
                for face in crate::frames::cast::castable_faces(st, card) {
                    limited(face, &mut options);
                    alternatives(face, &mut options);
                    if playable(st, card, face, None) {
                        options.push(
                            if crate::layers::chars_as(st, card, face).is(CardType::Land) {
                                OptionDesc::PlayLandFace { card, face }
                            } else {
                                OptionDesc::CastFace { card, face }
                            },
                        );
                    }
                }
            }
        }
        if (!options.is_empty() || hidden && optional) && st.in_game(p) {
            let object = self.object.unwrap_or(self.source);
            let max = usize::from(!options.is_empty());
            // CR 118.3c. Recheck after every cast. A required copy
            // payable with existing resources prevents stopping here.
            let may_stop = optional
                || (free
                    && cast_only
                    && !any_type
                    && options.iter().all(|offer| {
                        crate::frames::cast::copy_needs_mana_activation(st, p, offer)
                    }));
            self.work.push(if let PlayPool::ForLife(price) = pool {
                Work::PlayForLife { price, spells }
            } else if let PlayPool::SingleForPrice { card, price } = pool {
                Work::PlayCopyForPrice { card, price }
            } else if let (PlayPool::OpponentsExile, Some(left)) = (pool, left) {
                Work::PlayOpponentsExile { left }
            } else {
                Work::PlayNow {
                    caster,
                    any_type,
                    shared_limit,
                    private_hand,
                    cards,
                    faces,
                    cast_only,
                    spells,
                    free,
                    optional,
                    left,
                }
            });
            return Break(Pause::Ask(
                p,
                ChoiceKind::PlayNow { object, free },
                Primitive::PickN {
                    min: usize::from(!may_stop),
                    max,
                },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_repeat_exile_cast(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        limit: u16,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        // Only actual arrivals in exile are noted. Count the
        // cards as they exist there before choosing any faces.
        let total = self
            .findable_noted(st)
            .into_iter()
            .fold(0u32, |n, id| n.saturating_add(chars(st, id).mana_value()));
        if crate::players::library_top(st, player).is_some() {
            if let Some(inp) = input.take() {
                if matches!(inp.picked_one(), Some(OptionDesc::Accept)) {
                    self.work.push(Work::RepeatExileCast { k, limit });
                    self.queue_effect(
                        k,
                        Effect::Note(Box::new(Effect::ExileTop {
                            who: PlayerRef::You,
                            count: Amount::Fixed(1),
                        })),
                    );
                    return Continue(());
                }
            } else {
                self.work.push(Work::RepeatExileCast { k, limit });
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::ExileAgain { total, limit },
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            }
        }
        if total <= u32::from(limit) && !self.noted.is_empty() {
            self.work.push(Work::ForgetNoted);
            self.queue_effect(
                k,
                Effect::PlayNow {
                    from: card_model::PlaySource::Objects(ObjRef::Noted),
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: None,
                },
            );
        } else {
            self.noted.clear();
        }
        Continue(())
    }
}
