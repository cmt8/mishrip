//! CR 400.7, 607, 608.2h. Track linked, noted and previously moved
//! objects by identity through the instruction sequence.

use super::*;

impl ResolveFrame {
    /// CR 607.2a, 607.5. Both printed loyalty abilities use the
    /// same group of linked cards. A granted instance cannot see it.
    pub(super) fn restart_link(&self, st: &GameState) -> Option<MoveCause> {
        let ability = self.ability?;
        (!ability.granted
            && ability.gained_from.is_none()
            && st
                .catalog
                .get(ability.card)
                .abilities
                .iter()
                .any(AbilityDef::restarts_game)
            && matches!(
                st.catalog.ability(ability),
                AbilityDef::Activated {
                    timing: card_model::Timing::Loyalty,
                    ..
                }
            ))
        .then_some(MoveCause::LinkedExile {
            source: self.source,
            ability,
        })
    }

    // CR 702.99c, 400.7. Follow the specific card in exile, even if
    // the bearer has already left since combat damage was dealt.
    pub(super) fn encoded_card(&self, st: &GameState) -> Option<ObjectId> {
        let donor = ObjectId(self.ability?.gained_from?);
        let card = st.objects.get(&donor)?;
        (card.zone == Zone::Exile && card.face_down.is_none()).then_some(donor)
    }

    /// CR 607.2a, 607.3, 607.5. Read this original pair only.
    pub(super) fn linked_cards(&self, st: &GameState) -> Vec<ObjectId> {
        self.linked_group(st, false)
    }

    /// CR 406.3, 607.2a–b. Only an unfiltered group return can
    /// include face-down cards. No permission to look is needed.
    pub(super) fn linked_group(&self, st: &GameState, include_hidden: bool) -> Vec<ObjectId> {
        if self
            .ability
            .is_none_or(|a| a.granted || a.gained_from.is_some())
        {
            return Vec::new();
        }
        st.linked_exile(self.source, self.card)
            .filter(|&id| {
                let o = st.object(id);
                crate::copy::is_card(o)
                    && (o.face_down.is_none()
                        || include_hidden
                            && matches!(
                                o.face_down,
                                Some(card_model::FaceDown::Exiled | card_model::FaceDown::Hideaway)
                            ))
            })
            .collect()
    }

    /// CR 607.2a, 608.2d. Single-card choices exclude illegal entries
    /// before a player is asked, including for the optional instruction.
    pub(super) fn linked_entry_choices(&self, st: &GameState) -> Vec<ObjectId> {
        self.linked_cards(st)
            .into_iter()
            .filter(|&id| {
                chars(st, id).is(card_model::CardType::Creature)
                    && can_enter_under(st, id, None, Some(self.controller))
            })
            .collect()
    }

    /// Those of "those cards" that later instructions can act on: still where this
    /// resolution put them, in order.
    pub(super) fn findable_noted(&self, st: &GameState) -> Vec<ObjectId> {
        self.noted
            .iter()
            .filter(|n| n.findable && st.objects.get(&n.object).is_some_and(|o| o.zone == n.at))
            .map(|n| n.object)
            .collect()
    }

    /// CR 701.17c. Only actual cards in the first public
    /// destination are available. Never offer impossible entries.
    pub(super) fn offer_milled_entry(
        &mut self,
        st: &GameState,
        filters: &[Selector],
        up_to: Option<usize>,
        tapped: bool,
    ) {
        let cards: Vec<_> = self
            .findable_noted(st)
            .into_iter()
            .filter(|&id| {
                let o = st.object(id);
                matches!(o.zone, Zone::Graveyard | Zone::Exile)
                    && o.face_down.is_none()
                    && self.fits(st, id, filters)
                    && can_enter_under(st, id, None, Some(self.controller))
            })
            .collect();
        self.work.push(Work::ChooseEntry {
            up_to: up_to.map(|n| n.min(cards.len())),
            cards,
            tapped,
            counters: None,
            entering: Vec::new(),
        });
    }

    /// Is `id` one of "those cards" (as far as `sel` asks)?
    pub(super) fn noted_ok(&self, st: &GameState, sel: &Selector, id: ObjectId) -> bool {
        match sel.noted {
            None => true,
            Some(want) => self.findable_noted(st).contains(&id) == want,
        }
    }

    /// Every permanent matching `sel` right now, in timestamp order.
    pub(super) fn matching(&self, st: &GameState, sel: &Selector) -> Vec<ObjectId> {
        self.battlefield_context(st)
            .matching(st, sel, self.source, self.controller)
            .into_iter()
            .filter(|&id| self.noted_ok(st, sel, id))
            .collect()
    }

    // CR 608.2c. "Those permanents" refers to this set even if
    // a permanent was already tapped, goaded or had the ability.
    pub(super) fn note_permanents(&mut self, objects: &[ObjectId]) {
        if self.noting.is_some() {
            self.noted.extend(objects.iter().map(|&object| NotedCard {
                object,
                at: Zone::Battlefield,
                findable: true,
                before: None,
                was_source: false,
            }));
        }
    }

    /// One of "those cards" as an amount counts it: as it is now if it is on the
    /// battlefield, otherwise as it was before it moved (CR 608.2h).
    pub(super) fn noted_chars(&self, st: &GameState, n: &NotedCard) -> Option<Characteristics> {
        let here = st.objects.get(&n.object);
        // CR 701.9c. The discard still happened. Neither current
        // characteristics nor a saved copy may supply these values.
        if here.is_some_and(|o| o.arrived.discarded && matches!(o.zone, Zone::Hand | Zone::Library))
        {
            return None;
        }
        match (here, &n.before) {
            (Some(o), _) if o.zone == Zone::Battlefield => Some(chars(st, n.object)),
            (_, Some(before)) => Some(before.clone()),
            (Some(_), None) => Some(chars(st, n.object)),
            (None, None) => None,
        }
    }
}

/// A choice among "those cards" only: the cards were found or seen before.
pub(super) fn among_noted(spec: &ChooseSpec) -> bool {
    !spec.cards.is_empty() && spec.cards.iter().all(|s| s.noted == Some(true))
}

impl ResolveFrame {
    pub(super) fn mill_events(
        &self,
        st: &GameState,
        k: usize,
        who: PlayerRef,
        amount: &Amount,
        order: bool,
    ) -> Vec<Proposed> {
        self.amounts_for(st, k, amount, self.players(st, k, who))
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .map(|(player, count)| Proposed::Mill {
                player,
                count,
                order,
            })
            .collect()
    }

    pub(super) fn eval_note(
        &mut self,
        st: &mut GameState,
        k: usize,
        inner: Box<Effect>,
    ) -> Vec<Proposed> {
        let only_to = match &*inner {
            // D-2013. Only the returned permanent gains haste.
            Effect::PutLinkedCreatureWithCounters { .. } => Some(Zone::Battlefield),
            // D-1831. A permanent that failed to enter cannot
            // gain the state trigger.
            Effect::PutInto {
                to: CardDest::BattlefieldAttacking { .. },
                ..
            } => Some(Zone::Battlefield),
            // D-1245, D-2290. A follow-up contingent on a
            // return needs the actual entrants (CR 614.6).
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { .. },
                ..
            } => Some(Zone::Battlefield),
            // D-677. The original cards are the input, only
            // the cards actually put into a graveyard count.
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Graveyard,
                ..
            } => Some(Zone::Graveyard),
            // CR 614.6. A permanent exiled instead of being
            // returned wasn't returned to its owner's hand.
            Effect::ReturnToHand {
                what: ObjRef::Target(_),
            }
            | Effect::ChooseCards {
                from: CardZone::Battlefield,
                to: CardDest::Hand,
                ..
            }
            | Effect::MoveAll {
                from: CardZone::Battlefield,
                to: CardDest::Hand,
                ..
            } => Some(Zone::Hand),
            // CR 614.6, 903.9b. A commander redirected to
            // command is neither put on the bottom nor shuffled in.
            Effect::MoveAll {
                from: CardZone::Hand,
                to: CardDest::LibraryBottom,
                ..
            }
            | Effect::MoveAll {
                from: CardZone::Hand,
                to: CardDest::LibraryTop,
                shuffle: true,
                ..
            } => Some(Zone::Library),
            // CR 701.40f. Count only entrants after replacements.
            Effect::Manifest {
                how: ManifestMode::Hand { .. },
                ..
            } => Some(Zone::Battlefield),
            // CR 614.6. A graveyard return only succeeds if
            // the chosen object actually enters (D-652).
            Effect::ReturnDestroyedCreatures { .. }
            | Effect::ChooseCards {
                from: CardZone::Graveyard,
                to: CardDest::Battlefield { .. },
                ..
            }
            | Effect::ChooseCards {
                from: CardZone::Hand,
                to: CardDest::BattlefieldAttacking { .. } | CardDest::AttackDefenderOrWalker,
                ..
            } => Some(Zone::Battlefield),
            // CR 614.6, 903.9b. Check the actual destination of
            // each card in a batch just like a single return.
            Effect::EachTarget(inner) if matches!(inner.as_ref(), Effect::ReturnToHand { .. }) => {
                Some(Zone::Hand)
            }
            Effect::EachTarget(inner)
                if matches!(
                    inner.as_ref(),
                    Effect::Exile { .. } | Effect::ExileUntilSourceLeaves { .. }
                ) =>
            {
                Some(Zone::Exile)
            }
            Effect::RecoverMilled { .. }
            | Effect::RecoverAnyMilled(_)
            | Effect::RecoverAllMilled(_)
            | Effect::LinkedToHands
            | Effect::ReturnWithLinkedCards
            | Effect::LinkedGroupToHands => Some(Zone::Hand),
            // CR 701.25a–b. An expanded surveil can send several
            // cards. Ignore cards redirected away from the graveyard.
            Effect::Surveil { .. } | Effect::LinkedToGraveyards => Some(Zone::Graveyard),
            // CR 614.6. Track both halves here. The following
            // graveyard count tests actual destinations.
            Effect::Dig {
                note_revealed: true,
                ..
            } => None,
            Effect::Dig { to, .. } | Effect::DigUntil { found_to: to, .. } => {
                Some(card_dest(*to).0)
            }
            Effect::MoveAll {
                from: CardZone::Battlefield | CardZone::Hand | CardZone::Graveyard,
                to: CardDest::Exile,
                ..
            }
            | Effect::ChooseCards {
                who: PlayerRef::Each,
                from: CardZone::Library,
                to: CardDest::Exile,
                by: card_model::Picker::Player(PlayerRef::You),
                ..
            }
            | Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Exile,
                selection: Some(card_model::CardSelectionRule::DifferentNames),
                ..
            }
            | Effect::ChooseCards {
                selection: Some(card_model::CardSelectionRule::ExileUntilSourceLeaves),
                ..
            }
            | Effect::CounterTo {
                to: CardDest::Exile,
                ..
            }
            | Effect::ExileHandsFaceDown
            | Effect::ExileTopFaceDown
            | Effect::ExileTopForTargetDamage
            | Effect::ExileTopAndRandom
            | Effect::ExileDamagedTop
            | Effect::DivideThree(card_model::ThreeDestinations::HandBottomExile)
            | Effect::Exile { .. }
            | Effect::ExileUntilSourceLeaves { .. }
            | Effect::ExileGraveyard { .. }
            | Effect::ExileThroughType(_)
            | Effect::ExileToManaValue(_)
            | Effect::OpponentsExileToManaValue(_)
            | Effect::OpponentsExileStrongest
            | Effect::ExileTop { .. } => Some(Zone::Exile),
            _ => None,
        };
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to,
            // CR 118.12, 400.7j. The card found by the search is
            // still the model if it goes to another public zone.
            follow_actual: matches!(
                inner.as_ref(),
                Effect::Mill { .. }
                    | Effect::ChooseCards {
                        from: CardZone::Library,
                        to: CardDest::Graveyard,
                        ..
                    }
            ),
            // CR 713.8c, 731.3c. Count the original permanents
            // for these rewards, even when several cards leave.
            count_permanents: matches!(
                inner.as_ref(),
                Effect::SacrificeChoice {
                    amount: None,
                    up_to: true,
                    ..
                } | Effect::ChooseCards {
                    selection: Some(card_model::CardSelectionRule::ExileUntilSourceLeaves),
                    ..
                }
            ) || matches!(self.work.last(), Some(Work::Eval { k: next, effect })
                if k == *next && (effect.copies_destroyed_group()
                    || matches!(effect.as_ref(), Effect::TokensForMoved { .. }
                        | Effect::RevealCreaturePerExile | Effect::SearchForExiledCreatures)
                    || (matches!(inner.as_ref(), Effect::DestroyAll(_))
                        && effect.token_per_noted_permanent().is_some()))),
        });
        // CR 404.3. For this complete sequence the owner orders
        // actual graveyard arrivals after replacements, before the
        // recovery. Keep older ordinary mill decisions stable (D-718).
        let ordered = matches!(self.work.last(), Some(Work::Eval { k: next, effect })
            if k == *next && matches!(**effect, Effect::RecoverAllMilled(_)));
        self.work.push(Work::EndNote);
        if ordered && let Effect::Mill { who, amount } = inner.as_ref() {
            return self.mill_events(st, k, *who, amount, true);
        }
        self.work.push(Work::Eval { k, effect: inner });
        Vec::new()
    }
}
