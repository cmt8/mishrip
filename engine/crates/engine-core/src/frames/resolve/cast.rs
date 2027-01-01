//! CR 608.2g. Identify playable objects, permissions and cast choices
//! before a spell can be announced during resolution.

use super::*;

pub(super) struct PlayNowPlan {
    pub(super) from: card_model::PlaySource,
    pub(super) cast_only: bool,
    pub(super) spells: Vec<Selector>,
    pub(super) free: bool,
    pub(super) optional: bool,
    pub(super) count: Option<u32>,
}

impl ResolveFrame {
    pub(super) fn eval_miracle(&mut self, st: &mut GameState) -> Vec<Proposed> {
        // CR 607.2h. Use the cost paired with this exact
        // reveal, even if the grant has since disappeared.
        let trigger = self.ability.expect("miracle trigger");
        let def = st.catalog.get(trigger.card);
        let linked = |a: &card_model::AbilityDef| a.miracle_trigger_index() == Some(trigger.index);
        let ability = if let Some(index) = def.granted.iter().position(linked) {
            card_model::AbilityId::granted(trigger.card, index as u16)
        } else {
            let index = def
                .abilities
                .iter()
                .position(linked)
                .expect("the validated miracle cost");
            card_model::AbilityId::printed(trigger.card, index as u16)
        };
        self.work.push(Work::Miracle {
            card: self.source,
            ability,
        });
        Vec::new()
    }

    pub(super) fn eval_exile_for_cast(
        &mut self,
        st: &mut GameState,
        k: usize,
        rule: card_model::ExileForCast,
    ) -> Vec<Proposed> {
        use card_model::ExileForCast;
        let mut shuffle = None;
        let (players, value) = match rule {
            ExileForCast::TargetOpponent | ExileForCast::OpponentNonland => {
                (self.players_apnap(st, k, PlayerRef::Target(0)), 0)
            }
            ExileForCast::DamagedPlayer | ExileForCast::DamagedPlayerNonlandForLife { .. } => {
                (self.players_apnap(st, k, PlayerRef::TriggeringPlayer), 0)
            }
            ExileForCast::LowerLegendary => (
                self.players_apnap(st, k, PlayerRef::You),
                self.amount(st, k, &Amount::TriggeringSpellManaValue),
            ),
            ExileForCast::EachOpponent(_) => {
                (self.players_apnap(st, k, PlayerRef::EachOpponent), 0)
            }
            ExileForCast::FirstNonland(_)
            | ExileForCast::SuspendNonland(_)
            | ExileForCast::DiscardForNonland
            | ExileForCast::FreeFirstNonland => (self.players_apnap(st, k, PlayerRef::You), 0),
            ExileForCast::ShuffleEachThenNonland => {
                // CR 608.2b,h. Owners shuffle once. The
                // controllers get the subsequent actions.
                let cards: Vec<_> = (0..self.targets[k].len())
                    .filter_map(|i| match self.target_at(st, k, i)? {
                        Target::Object(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                let mut owners = st.apnap_order();
                owners.retain(|&p| cards.iter().any(|&id| st.object(id).owner == p));
                let mut players = st.apnap_order();
                players.retain(|&p| {
                    cards
                        .iter()
                        .any(|&id| crate::layers::controller_of(st, id) == p)
                });
                let moves = cards
                    .into_iter()
                    .map(|o| move_to(o, CardDest::LibraryTop))
                    .collect();
                shuffle = Some((owners, moves));
                (players, 0)
            }
        };
        self.noted.clear();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::ExileForCast {
            rule,
            players,
            found: Vec::new(),
            seen: 0,
            previous: Vec::new(),
            value,
        });
        if let Some((players, moves)) = shuffle {
            self.work.push(Work::Shuffle { players });
            self.queue_moves(moves);
        }
        Vec::new()
    }

    pub(super) fn eval_cascade(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
    ) -> Vec<Proposed> {
        // Read N once before isolating this search's exile list
        // from other notes in the same resolution.
        let mut player = None;
        let discover = match effect {
            Effect::TargetOwnerDiscovers => {
                let Some(target) = self.target_known(k, 0).filter(|t| st.in_game(t.owner)) else {
                    return Vec::new();
                };
                player = Some(target.owner);
                Some((target.mana_value, None))
            }
            Effect::Discover(count) => Some((self.amount(st, k, &count), None)),
            Effect::DiscoverForTokens { limit, token } => {
                let id = st.catalog.find(&token).expect("validated by card-db");
                Some((limit, Some((id, 0))))
            }
            _ => None,
        };
        let search = if let Some((limit, reward)) = discover {
            self.work.push(Work::Discovered {
                limit,
                player,
                reward,
                noted: core::mem::take(&mut self.noted),
                noting: self.noting.take(),
            });
            Work::Discover { limit, player }
        } else {
            Work::Cascade
        };
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(search);
        Vec::new()
    }

    pub(super) fn eval_library_cast(
        &mut self,
        st: &mut GameState,
        k: usize,
        kind: card_model::LibraryCast,
    ) -> Vec<Proposed> {
        use card_model::LibraryCast;
        let player = self.controller;
        let mv = self.amount(st, k, &Amount::TriggeringSpellManaValue);
        let n = match kind {
            LibraryCast::Look { count, .. }
            | LibraryCast::InstantOrSorceryByPower { count }
            | LibraryCast::Ripple(count) => count,
            LibraryCast::CountedLook { subtype, .. } => self
                .matching(
                    st,
                    &Selector {
                        controller: card_model::Who::You,
                        subtypes: vec![subtype.name().into()],
                        ..Selector::default()
                    },
                )
                .len() as u32,
            LibraryCast::UpToTrigger => mv,
            _ => 1,
        };
        let mut cards = top_cards(st, player, n);
        if cards.is_empty() {
            // CR 609.3, 121.4. Nothing was cast, so the draw is
            // attempted even when there was nothing to reveal.
            if kind == LibraryCast::OddOrDraw {
                return vec![Proposed::Draw { player }];
            }
            return Vec::new();
        }
        st.emit(Event::LookedAtLibrary {
            player,
            count: cards.len() as u32,
        });
        if kind.private() {
            st.emit(Event::LookedAt {
                player,
                cards: cards.clone(),
            });
        } else {
            st.emit(Event::Revealed {
                player,
                cards: cards.clone(),
            });
        }
        self.work.push(Work::FinishLibraryCast {
            kind,
            cards: cards.clone(),
        });
        let mut spells = Vec::new();
        let mut cap = |min, max| {
            spells.push(Selector {
                mana_value_min: min,
                mana_value_max: Some(max),
                ..Selector::default()
            })
        };
        match kind {
            LibraryCast::Look {
                by_attackers: true, ..
            } => {
                let max = st
                    .combat
                    .as_ref()
                    .into_iter()
                    .flat_map(|combat| &combat.attackers)
                    .filter_map(|a| {
                        let c = chars(st, a.attacker);
                        (c.controller == player && c.is(CardType::Creature))
                            .then_some(c.power)
                            .flatten()
                    })
                    .max()
                    .unwrap_or(0);
                // CR 107.1b. Keep the sign for a comparison.
                // No spell can have negative mana value.
                if max < 0 {
                    cap(Some(1), 0);
                } else {
                    cap(None, max as u32);
                }
            }
            LibraryCast::InstantOrSorceryByPower { .. } => {
                // CR 601.3e. Apply the bound to the announced face.
                let mut spell = Selector {
                    types: vec![CardType::Instant, CardType::Sorcery],
                    mana_value_at_most: Some(alloc::boxed::Box::new(Amount::SourcePower)),
                    ..Selector::default()
                };
                self.fix_mana_value(st, k, &mut spell);
                spells.push(spell);
            }
            LibraryCast::Look { .. } | LibraryCast::LookTop => {}
            LibraryCast::Ripple(_) => {
                // CR 201.2a, 702.60a. Check names on the
                // revealed cards. Keep the complete group
                // for display and bottom ordering.
                let Some(spell) = self.source_chars(st) else {
                    return Vec::new();
                };
                cards.retain(|&id| {
                    printed_names(st.card_def(id))
                        .any(|name| spell.name.split(" // ").any(|s| s == name))
                });
            }
            LibraryCast::OddOrDraw => {
                // CR 202.3d, 608.2h. Test the card before proposing
                // any spell face. Both halves of an odd split card qualify.
                if chars(st, cards[0]).mana_value().is_multiple_of(2) {
                    return Vec::new();
                }
            }
            LibraryCast::SharedType => {
                // CR 608.2h. The condition asks about the
                // revealed creature card before choosing a face.
                let c = chars(st, cards[0]);
                if !c.is(CardType::Creature)
                    || !st.zones.battlefield.iter().any(|&id| {
                        let other = chars(st, id);
                        other.controller == player
                            && other.is(CardType::Creature)
                            && other.shares_creature_type(&c)
                    })
                {
                    return Vec::new();
                }
            }
            LibraryCast::CountedLook { max, .. } => cap(None, max),
            LibraryCast::UpToTrigger => cap(None, mv),
            LibraryCast::EqualTrigger => cap(Some(mv), mv),
            LibraryCast::BelowTrigger if mv == 0 => return Vec::new(),
            LibraryCast::BelowTrigger => cap(None, mv - 1),
        }
        self.work.push(Work::PlayNow {
            caster: None,
            any_type: false,
            private_hand: false,
            shared_limit: None,
            cards,
            cast_only: true,
            spells,
            free: true,
            optional: true,
            left: (!matches!(kind, LibraryCast::Ripple(_))).then_some(1),
            faces: true,
        });
        Vec::new()
    }

    pub(super) fn eval_next_flash(
        &mut self,
        st: &mut GameState,
        spell_type: Option<CardType>,
    ) -> Vec<Proposed> {
        use crate::state::NextFlash;
        let kind = if let Some(kind) = spell_type {
            NextFlash::CardType(kind)
        } else {
            // CR 607.2d, 608.2h. Use the original source's
            // linked choice even after it has left play.
            let Some(kind) = crate::chosen::of_source(st, self.source)
                .iter()
                .find_map(|choice| match choice {
                    card_model::Chosen::CreatureType(kind) => Some(*kind),
                    _ => None,
                })
            else {
                return Vec::new();
            };
            NextFlash::CreatureType(kind)
        };
        execute(
            st,
            GameAction::NextFlash {
                player: self.controller,
                kind,
            },
        );
        Vec::new()
    }

    pub(super) fn eval_play_now(
        &mut self,
        st: &mut GameState,
        k: usize,
        PlayNowPlan {
            from,
            cast_only,
            spells,
            free,
            optional,
            count,
        }: PlayNowPlan,
    ) -> Vec<Proposed> {
        // D-190. The new free-cast comparison is a restriction
        // on the proposed spell face, including a split half
        // or an Adventure (CR 601.3e, 709.3, 716.3).
        let any_type = matches!(
            from,
            card_model::PlaySource::GraveyardAnyMana | card_model::PlaySource::LinkedChapterSpells
        );
        let private_hand = matches!(
            from,
            card_model::PlaySource::OwnedSpellZones
                | card_model::PlaySource::HandSharedTypeOrToken { .. }
        );
        let shared_limit = match from {
            card_model::PlaySource::HandOrGraveyardSpells { total, .. } => Some(total),
            _ => None,
        };
        let faces = shared_limit.is_some() || any_type
                    // CR 608.2g. Runestone Caverns offers each legal face.
                    || self.card == card_model::CardDefId::MAD_MAGE
                    // D-877, D-1540. Target the card, then propose its
                    // legal faces. Playing a land still uses a land play.
                    || (free && spells.is_empty() && match from {
                        card_model::PlaySource::Objects(ObjRef::Target(_))=>count==Some(1),
                        card_model::PlaySource::Objects(ObjRef::Noted)=>cast_only&&matches!(count,None|Some(1)),
                        _=>false,
                    })
                    || matches!(
                        from,
                        card_model::PlaySource::Hideaway
                            | card_model::PlaySource::Zone {zone:card_model::CardZone::Command,..}
                            | card_model::PlaySource::ImprintedCopies
                            | card_model::PlaySource::DelayedExiledCopy
                            | card_model::PlaySource::LinkedSpellCards
                            | card_model::PlaySource::RandomLinkedSpell
                            | card_model::PlaySource::ExiledCopyThenLoss(_)
                            | card_model::PlaySource::ExiledCopy
                            | card_model::PlaySource::ExiledCopies
                            | card_model::PlaySource::RepeatedExiledCopy(_)
                            | card_model::PlaySource::GraveyardPair { .. }
                            | card_model::PlaySource::GraveyardTargets { .. }
                            | card_model::PlaySource::TargetGraveyardSpell { .. }
                            | card_model::PlaySource::GraveyardSpell { .. }
                            | card_model::PlaySource::Discarded
                            | card_model::PlaySource::LookAtHand(_)
                            | card_model::PlaySource::MarkedExile(_)
                            | card_model::PlaySource::ExiledSpellOrPutLand
                            | card_model::PlaySource::ExiledOwnerLoss
                            | card_model::PlaySource::OwnedSpellZones
                            | card_model::PlaySource::HandPermanentOrLand
                            | card_model::PlaySource::HandSharedTypeOrToken { .. }
                            | card_model::PlaySource::ExiledOrToken { .. }
                            | card_model::PlaySource::ExiledOrDamage(_)
                    )
                    || (cast_only && free && matches!(from,card_model::PlaySource::Zone{..})
                        && spells.iter().any(|s|!s.types.is_empty()))
                    || spells.iter().any(|s| s.resolving_mana_value().is_some());
        let mut spells = self.fix_mana_values(st, k, spells);
        let cards = match from {
            card_model::PlaySource::OpponentsExile => {
                if let Some(left @ 1..) = count {
                    self.work.push(Work::PlayOpponentsExile { left });
                }
                return Vec::new();
            }
            card_model::PlaySource::HandOrGraveyardLife { price } => {
                self.work.push(Work::PlayForLife { price, spells });
                return Vec::new();
            }
            card_model::PlaySource::OwnedSpellZones => {
                // CR 406.3b. Ownership alone does not let the
                // caster look at an arbitrary face-down exile.
                let p = self.controller;
                st.zones.hands[p.index()]
                    .iter()
                    .chain(&st.zones.graveyards[p.index()])
                    .copied()
                    .chain(st.zones.exile.iter().copied().filter(|&id| {
                        let o = st.object(id);
                        o.owner == p
                            && crate::copy::is_card(o)
                            && match o.face_down {
                                None | Some(card_model::FaceDown::Foretell) => true,
                                Some(
                                    card_model::FaceDown::Exiled | card_model::FaceDown::Hideaway,
                                ) => o.exile_viewers.contains(&p),
                                _ => false,
                            }
                    }))
                    .collect()
            }
            card_model::PlaySource::HandSharedTypeOrToken { token } => {
                // CR 118.12. Queue the fallback before checking the
                // limit. Even a zero-mana-value spell gets its token.
                self.work.push(Work::CastResult {
                    k,
                    before: st.player(self.controller).cast_this_turn.len(),
                    if_cast: false,
                    then: Box::new(Effect::GrantCreatedTokens {
                        create: Box::new(Effect::CreateToken {
                            token,
                            count: Amount::Fixed(1),
                            who: PlayerRef::You,
                        }),
                        keywords: vec![Keyword::Haste],
                        until_end_of_turn: true,
                    }),
                });
                let Some(max) = self.facts.spell_value(st, self.subject).checked_sub(1) else {
                    return Vec::new();
                };
                let Some((_, types)) = self.subject_spell_types(st) else {
                    return Vec::new();
                };
                if types.is_empty() {
                    return Vec::new();
                }
                spells.push(Selector {
                    types,
                    mana_value_max: Some(max),
                    ..Default::default()
                });
                st.zones.hands[self.controller.index()].clone()
            }
            card_model::PlaySource::HandPermanentOrLand => {
                self.work.push(Work::LandUnlessCast {
                    k,
                    before: st.player(self.controller).cast_this_turn.len(),
                });
                // CR 601.3e. Filter spell faces, not cards in
                // hand. This includes eligible modal back faces.
                spells.push(Selector {
                    types: card_model::KeepByType::PERMANENT_TYPES.to_vec(),
                    mana_value_max: Some(self.facts.spell_value(st, self.subject)),
                    ..Default::default()
                });
                st.zones.hands[self.controller.index()].clone()
            }
            card_model::PlaySource::HandOrGraveyardSpells { .. } => Vec::new(),
            card_model::PlaySource::EncodedCopy => {
                let cards = self.encoded_card(st).into_iter().collect();
                self.exile_copies(st, cards)
            }
            card_model::PlaySource::ParadigmCopy => {
                match execute(
                    st,
                    GameAction::CopyResolvedSpell {
                        original: self.source,
                        player: self.controller,
                        card: self.card,
                    },
                ) {
                    crate::actions::ActionResult::Moved(id) => vec![id],
                    _ => unreachable!("a copy in exile has an object ID"),
                }
            }
            card_model::PlaySource::RandomLinkedSpell => {
                let linked = self.linked_cards(st);
                crate::actions::pick_at_random(st, linked, 1)
            }
            card_model::PlaySource::ExiledCopies => self.exile_copies(st, self.findable_noted(st)),
            card_model::PlaySource::DelayedExiledCopy
            | card_model::PlaySource::ExiledCopy
            | card_model::PlaySource::ExiledCopyForPrice { .. }
            | card_model::PlaySource::ExiledCopyThenLoss(_) => {
                if let card_model::PlaySource::ExiledCopyThenLoss(amount) = from {
                    self.work.push(Work::CastResult {
                        k,
                        before: st.player(self.controller).cast_this_turn.len(),
                        if_cast: true,
                        then: Box::new(Effect::LoseLife {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(amount),
                        }),
                    });
                }
                let copies = match self.findable_noted(st).as_slice() {
                    [card] => self.exile_copies(st, vec![*card]),
                    _ => Vec::new(),
                };
                if let card_model::PlaySource::ExiledCopyForPrice { price, .. } = from {
                    if let [card] = copies.as_slice() {
                        self.work
                            .push(Work::PlayCopyForPrice { card: *card, price });
                    }
                    return Vec::new();
                }
                copies
            }
            card_model::PlaySource::RepeatedExiledCopy(n) => {
                // CR 707.12a. Create all the copies before casting
                // any of them. Only the actual exiled card qualifies.
                match self.findable_noted(st).as_slice() {
                    [card] => self.exile_copies(st, vec![*card; usize::from(n)]),
                    _ => Vec::new(),
                }
            }
            card_model::PlaySource::LinkedChapterSpells
            | card_model::PlaySource::LinkedSpellCards => self.linked_cards(st),
            card_model::PlaySource::ImprintedCopies => {
                let linked: Vec<_> = st.linked_exile(self.source, self.card).collect();
                self.exile_copies(st, linked)
            }
            card_model::PlaySource::Hideaway => st
                .linked_exile(self.source, self.card)
                .filter(|&id| st.object(id).face_down == Some(card_model::FaceDown::Hideaway))
                .collect(),
            // D-469. One pool, so the caster can choose
            // the order and can stop after any cast.
            card_model::PlaySource::TargetGraveyardSpell { .. } => self
                .player(st, k, PlayerRef::Target(0))
                .filter(|&p| st.in_game(p))
                .map(|p| st.zones.list(Zone::Graveyard, p).to_vec())
                .unwrap_or_default(),
            card_model::PlaySource::GraveyardSpell { .. } => {
                st.zones.list(Zone::Graveyard, self.controller).to_vec()
            }
            card_model::PlaySource::GraveyardPair { exile } => {
                if self.x >= 10 {
                    self.work.push(Work::CopyRecastPair(exile));
                }
                // CR 115.3, 709.4. Both slots may legally
                // identify one split card. Offer its faces once.
                // Use printed slots even if slot zero was omitted.
                let mut cards: Vec<_> = (0..2)
                    .filter_map(|i| match self.target_at(st, k, i)? {
                        Target::Object(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                cards.dedup();
                cards
            }
            card_model::PlaySource::GraveyardAnyMana
            | card_model::PlaySource::GraveyardTargets { .. } => (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) => Some(id),
                    _ => None,
                })
                .collect(),
            card_model::PlaySource::MarkedExile(kind) => st
                .zones
                .exile
                .iter()
                .copied()
                .filter(|&id| {
                    let card = st.object(id);
                    crate::copy::is_face_up_card(card) && card.counters_of(kind) > 0
                })
                .collect(),
            card_model::PlaySource::ExiledOwnerLoss => {
                self.work.push(Work::CastOwnerLoss {
                    before: st.player(self.controller).cast_this_turn.len(),
                });
                self.findable_noted(st)
                    .into_iter()
                    .filter(|&id| st.object(id).zone == Zone::Exile)
                    .collect()
            }
            card_model::PlaySource::LookAtHand(who) => {
                let Some(owner) = self.player(st, k, who) else {
                    return Vec::new();
                };
                let cards = st.zones.hands[owner.index()].clone();
                if !cards.is_empty() {
                    st.emit(Event::LookedAt {
                        player: self.controller,
                        cards: cards.clone(),
                    });
                    self.work.push(Work::FinishHandLook(cards.clone()));
                }
                cards
            }
            card_model::PlaySource::ExiledSpellOrPutLand => {
                // CR 305.4, 400.7j. Fix the branch now. Declining
                // to put a land into play cannot then offer a spell.
                let cards = self.findable_noted(st);
                let [id] = cards.as_slice() else {
                    return Vec::new();
                };
                if st.object(*id).zone != Zone::Exile || st.object(*id).face_down.is_some() {
                    return Vec::new();
                }
                if chars(st, *id).is(CardType::Land) {
                    let put = Effect::PutInto {
                        what: ObjRef::Noted,
                        to: CardDest::Battlefield { tapped: false },
                        controller: Some(PlayerRef::You),
                        shuffle: false,
                        counters: Vec::new(),
                        transformed: false,
                        below: 0,
                        entering: Vec::new(),
                    };
                    self.queue_effect(k, Effect::May(Box::new(put)));
                    return Vec::new();
                }
                cards
            }
            card_model::PlaySource::ExiledOrToken { token } => {
                // CR 118.12. Even an impossible cast leads to the
                // fallback. An earlier trigger cannot satisfy this one.
                self.work.push(Work::CastResult {
                    k,
                    before: st.player(self.controller).cast_this_turn.len(),
                    if_cast: false,
                    then: Box::new(Effect::CreateToken {
                        token,
                        count: Amount::Fixed(1),
                        who: PlayerRef::You,
                    }),
                });
                self.findable_noted(st)
                    .into_iter()
                    .filter(|id| st.object(*id).zone == Zone::Exile)
                    .collect()
            }
            card_model::PlaySource::ExiledOrDamage(amount) => {
                self.work.push(Work::UnlessCast {
                    k,
                    before: st.player(self.controller).cast_this_turn.len(),
                    amount,
                });
                self.findable_noted(st)
                    .into_iter()
                    .filter(|id| st.object(*id).zone == Zone::Exile)
                    .collect()
            }
            // CR 400.7j, 701.9 (2026-11-06). Follow this discard's
            // new identity into a public zone, even if a replacement
            // changed the expected graveyard destination to exile.
            card_model::PlaySource::Discarded => self
                .noted
                .iter()
                .filter_map(|note| {
                    let object = st.objects.get(&note.object)?;
                    (matches!(object.zone, Zone::Graveyard | Zone::Exile)
                        && object.face_down.is_none())
                    .then_some(note.object)
                })
                .collect(),
            // D-976. A named object never supplies permission
            // to cast from the command zone.
            card_model::PlaySource::Objects(r) => {
                let mut objects = self.objs(st, k, r);
                objects.retain(|c| st.objects.get(c).is_some_and(|o| o.zone != Zone::Command));
                objects
            }
            card_model::PlaySource::Zone { zone, cards } => {
                let zone = match zone {
                    card_model::CardZone::Hand => Zone::Hand,
                    card_model::CardZone::Graveyard => Zone::Graveyard,
                    card_model::CardZone::Library => Zone::Library,
                    card_model::CardZone::Battlefield => Zone::Battlefield,
                    card_model::CardZone::Command => Zone::Command,
                    card_model::CardZone::Exile => Zone::Exile,
                };
                st.zones
                    .list(zone, self.controller)
                    .iter()
                    .copied()
                    // CR 903.8. This zone is shared, unlike
                    // a player's own hand or graveyard.
                    .filter(|&c| match zone {
                        Zone::Command => {
                            st.object(c).owner == self.controller && st.is_commander(c)
                        }
                        Zone::Exile => {
                            st.object(c).owner == self.controller
                                && crate::copy::is_face_up_card(st.object(c))
                        }
                        _ => true,
                    })
                    .filter(|&c| {
                        cards.is_empty()
                            || cards.iter().any(|s| {
                                let s = crate::chosen::bind_for(st, s, self.source);
                                crate::targeting::card_matches(st, c, &s)
                            })
                    })
                    .collect()
            }
        };
        self.work.push(Work::PlayNow {
            caster: None,
            any_type,
            shared_limit,
            private_hand,
            cards,
            cast_only,
            spells,
            free,
            optional,
            left: count,
            faces,
        });
        Vec::new()
    }

    pub(super) fn eval_until_cast_land_mana(
        &mut self,
        st: &mut GameState,
        k: usize,
        grant: u16,
        permission: u16,
    ) -> Vec<Proposed> {
        let Some(land) = self.obj(st, k, ObjRef::Target(0)) else {
            return Vec::new();
        };
        let exiled = self
            .obj(st, k, ObjRef::Noted)
            .filter(|id| st.object(*id).zone == Zone::Exile);
        execute(
            st,
            GameAction::LandManaUntilCast {
                source: self.source,
                controller: self.controller,
                land,
                card: self.card,
                grant,
                exiled,
            },
        );
        // CR 611.2a. Only the permission depends on this
        // card still being in exile.
        self.eval(
            st,
            k,
            Effect::Lasting {
                abilities: vec![permission],
                about: Some(ObjRef::Noted),
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        )
    }

    pub(super) fn eval_graveyard_grant(
        &mut self,
        st: &mut GameState,
        k: usize,
        ability: u16,
        target: Option<u8>,
        included: impl Fn(&GameState, ObjectId) -> bool,
    ) -> Vec<Proposed> {
        // CR 611.2c. Only cards present as this instruction
        // resolves gain the ability. The spell itself is still
        // on the stack. Later zone changes leave the set fixed.
        let affected = match target {
            Some(slot) => self.objs(st, k, ObjRef::Target(slot)),
            None => st.zones.graveyards[self.controller.index()]
                .iter()
                .copied()
                .filter(|&id| included(st, id))
                .collect(),
        };
        self.add_continuous(
            st,
            k,
            affected,
            vec![ContinuousEffect::GrantAbilities(vec![ability])],
            true,
            None,
        );
        Vec::new()
    }
}
