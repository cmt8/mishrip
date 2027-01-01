//! CR 601.2a, 602.2a. Move onto the stack and announce choices that precede modes.

use super::*;

impl CastFrame {
    pub(super) fn announce(mut self: Box<Self>, st: &mut GameState) -> StageResult {
        let p = self.player;

        if let Some(card) = self.source.spell() {
            let granted_flash = self.zone_permission.is_some_and(|(_, ability)| {
                matches!(
                    st.catalog.ability(ability),
                    AbilityDef::PlayerRule {
                        rule: card_model::PlayerRule::ZoneSpell(
                            card_model::ZoneSpell::TopNoncreatureAsFlash
                        ),
                        ..
                    }
                )
            });
            if self.while_resolving.is_none() && !granted_flash {
                self.must_offer =
                    crate::players::needs_offering(st, p, card, spell_face(st, &self.source).1);
                self.must_pay_flash = !crate::frames::altcost::sneak(st, self.alt)
                    && crate::players::required_flash_cost(
                        st,
                        p,
                        card,
                        spell_face(st, &self.source).1,
                    )
                    .is_some();
                self.needs_flash_target = !crate::frames::altcost::sneak(st, self.alt)
                    && crate::players::needs_flash_target(
                        st,
                        p,
                        card,
                        spell_face(st, &self.source).1,
                    );
                self.any_type |= crate::players::exile_any_type(st, p, card);
            }
            // CR 903.8 / 601.2f: commander tax, determined before the card moves.
            self.tax = commander_price(st, p, card, spell_face(st, &self.source).1).0;
            if st.object(card).zone == Zone::Command {
                self.from_command = Some(st.object(card).card_instance);
            }
        }
        // CR 602.2b, 601.2f: "this ability costs {1} less to activate for each
        // …", counted now, as the total cost is determined.
        if let CastSource::Ability { source, ability } = self.source {
            self.discount = ActivationDiscount::best(st, p, &self.source, 0).amount;
            if let Some(projected) = target_life::activation_price(st, p, ability) {
                self.discount = self.discount.saturating_add(projected);
                self.target_life = Some(0);
            }
            if !self.free
                && let AbilityDef::Activated { cost, .. } = st.catalog.ability(ability)
                && let Some(price) = cost.life_by
            {
                self.activation_life =
                    Some(calculated_life(st, p, source, price).expect("payable activation"));
            }
        }
        let put = |st: &mut GameState, a: GameAction| match execute(st, a) {
            crate::actions::ActionResult::Moved(id) => id,
            r => unreachable!("{r:?}"),
        };
        // D-112: a card cast from a graveyard leaves it ("whenever a creature card
        // leaves your graveyard", CR 603.10a: as it was there).
        let from_graveyard = match &self.source {
            CastSource::Card(card) | CastSource::Face { card, .. }
                if st.object(*card).zone == Zone::Graveyard =>
            {
                Some((*card, crate::triggers::snapshot(st, *card)))
            }
            _ => None,
        };
        let mark = st.out.len();
        self.object = Some(match &self.source {
            // CR 601.2a: move the card to the stack; the caster controls it.
            CastSource::Card(card) => {
                move_object(st, *card, Zone::Stack, LibraryPosition::Top, Some(p))
            }
            // CR 712.8b: put onto the stack with the chosen face up.
            CastSource::Face { card, face } => {
                let spell =
                    crate::actions::move_object_face(st, *card, Zone::Stack, Some(p), *face);
                self.source = CastSource::Card(*card);
                spell
            }
            // CR 602.2a: the ability is created on the stack.
            CastSource::Ability { source, ability } => {
                let source_card = st.face_card(*source);
                // CR 602.2a, 606.3. Lock the permission and
                // source type before payment can change either.
                if matches!(
                    st.catalog.ability(*ability),
                    AbilityDef::Activated {
                        timing: Timing::Loyalty,
                        ..
                    }
                ) {
                    let permission = crate::players::loyalty_use(st, p, *source, *ability)
                        .expect("legal loyalty activation");
                    execute(
                        st,
                        GameAction::NoteLoyalty {
                            source: *source,
                            player: p,
                            permission,
                        },
                    );
                }
                // CR 602.2a: a card whose ability is activated from a hidden
                // zone is revealed.
                if st.object(*source).zone == Zone::Hand {
                    st.emit(Event::Revealed {
                        player: p,
                        cards: vec![*source],
                    });
                }
                put(
                    st,
                    GameAction::PutAbilityOnStack {
                        controller: p,
                        source: *source,
                        source_card,
                        ability: *ability,
                        triggered: false,
                        source_lki: None,
                        subject: None,
                        subject_lki: None,
                        facts: Default::default(),
                        remembered: Vec::new(),
                        token_group: Vec::new(),
                    },
                )
            }
            CastSource::Payment { .. } => {
                unreachable!("a resolution payment skips announcement")
            }
            // CR 603.3: the triggered ability becomes the topmost object.
            CastSource::Trigger(t) => put(
                st,
                GameAction::PutAbilityOnStack {
                    controller: t.controller,
                    source: t.source,
                    source_card: t.source_card,
                    ability: t.ability,
                    triggered: true,
                    source_lki: t.source_lki.clone(),
                    subject: t.subject,
                    subject_lki: t.subject_lki.clone(),
                    facts: t.facts,
                    remembered: t.remembered.clone(),
                    token_group: t.token_group.clone(),
                },
            ),
        });
        // CR 601.2b, 702.103b. The alternative cost can change
        // the spell's types before the price is calculated.
        if let Some(ability) = self.alt {
            let object = self.object.expect("announced");
            execute(st, GameAction::SetCastAlt { object, ability });
            crate::frames::altcost::grant_paid_blitz(st, object, p, ability);
        }
        // CR 601.2f. Use the best available discount while
        // announcing choices. Lock a target-dependent cost
        // only after choosing its actual targets.
        if self.source.spell().is_some() {
            let spell = self.object.expect("just announced");
            crate::frames::mana::grant_next_spell_abilities(st, p, spell);
            if let Some((source, ability)) = self.zone_permission {
                grant_exile_affinity(st, p, spell, source, ability);
            }
            offspring::grant_as_cast(st, p, spell);
            // CR 601.2f. Only an opposing caster using
            // this permission has its ZoneCast identity.
            let increase = self
                .zone_permission
                .and_then(|(_, id)| st.catalog.ability(id).owner_exile_increase())
                .unwrap_or(0);
            let extra = spell_taxes(st, p, spell, st.object(spell).face).saturating_add(increase);
            if extra != 0 {
                self.commander_component = Some(self.tax);
                self.tax = self.tax.saturating_add(extra);
            }
            self.discount = cost_reduction(st, p, spell, st.object(spell).face, self.alt);
            // D-736. Strive also needs incremental choices.
            // Price each tentative target with both the
            // repeated mana cost and its own life tax.
            if st.card_def(spell).extra_target_cost().is_some()
                || target_life::applies(
                    st,
                    p,
                    spell,
                    st.object(spell).face,
                    self.proposal(st).body.as_ref(),
                    st.card_def(spell)
                        .gift()
                        .map(|(_, b)| b)
                        .or_else(|| st.card_def(spell).kicked_spell()),
                )
            {
                self.target_life = Some(0);
                self.discount = self
                    .discount
                    .saturating_add(crate::players::creature_discount(st, p));
            }
        }
        if let Some(was) = from_graveyard {
            let moved = st.out[mark..].to_vec();
            crate::triggers::detect_left_graveyard(st, was, &moved);
        }
        self.stage = if self.source.spell().is_some()
            && self.proposal(st).extra.reveal_from_hand.is_some()
        {
            CastStage::RevealCost
        } else if self.alt.is_some_and(|id| {
            matches!(
                crate::frames::altcost::alt_cost(st, id).kind,
                card_model::AltKind::Harmonize
            )
        }) {
            CastStage::Harmonize
        } else if self.has_mode_payment(st) || self.kicker_changes_modes(st) {
            CastStage::ChooseAdditional
        } else {
            CastStage::Modes
        };

        Continue(self)
    }

    pub(super) fn reveal_cost(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let object = self.object.expect("announced");
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                unreachable!()
            };
            execute(
                st,
                GameAction::ShowPayment {
                    object,
                    card: *card,
                },
            );
            // D-1785. A chosen reveal follows the mode and
            // payment choices, whereas a fixed one precedes them.
            self.stage = if self.additional.is_some() {
                CastStage::Splice
            } else {
                CastStage::Modes
            };
            return Continue(self);
        }
        let prop = self.proposal(st);
        let reveal = prop.extra.reveal_from_hand.as_ref().expect("required");
        // CR 601.2g–h. Reserving a particular card may leave
        // no way to pay for this cast. Test the full proposal
        // privately, including target-dependent prices.
        let options = st.zones.hands[p.index()]
            .iter()
            .copied()
            .filter(|&card| {
                reveal
                    .what
                    .iter()
                    .any(|s| crate::targeting::card_matches(st, card, s))
            })
            .filter(|&card| {
                let mut preview = st.clone();
                execute(&mut preview, GameAction::ShowPayment { object, card });
                if self.additional.is_some() {
                    self.chosen_payment(&preview, &prop, 0)
                } else {
                    self.clone().initial_price(&preview, &prop)
                }
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        Break(self.ask(
            ChoiceKind::RevealCost,
            Primitive::PickN { min: 1, max: 1 },
            options,
        ))
    }

    pub(super) fn choose_harmonize(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Harmonize {
                creature,
                reduction,
            }) = inp.picked_one()
            else {
                unreachable!()
            };
            self.harmonize = *creature;
            self.discount = self.discount.saturating_add(*reduction);
        } else {
            let options = self.harmonize_options(st);
            assert!(!options.is_empty(), "harmonize has an affordable choice");
            if !matches!(
                options.as_slice(),
                [OptionDesc::Harmonize { creature: None, .. }]
            ) {
                return Break(self.ask(
                    ChoiceKind::ChooseAdditionalCost,
                    Primitive::PickN { min: 1, max: 1 },
                    options,
                ));
            }
        }
        self.stage = CastStage::Modes;

        Continue(self)
    }
}
