//! Compile related trigger records together when they share a link,
//! such as an imprinted card or an earlier group of tokens.

use super::{
    Face, Given, Rd, Record, Tx, cost_tokens, positive_keyword_number, require_fields,
    spell_event_origin,
};
use card_model::{
    AbilityDef, ActivationZone, Affected, Amount, Body, CardDest, CardType, CardZone, CombatRule,
    Condition, CopyExcept, CopyWhat, DamagePer, DamageTo, Effect, HandShown, ManaExtra, ManaTo,
    Mode, ObjFilter, ObjRef, Picker, PlayerRef, PlayerRule, Selector, TargetFilter, Trigger,
    TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 509.3a,d, 607.2a. Require the whole link. Both
    /// blocking directions share one effect and the same tracker.
    pub(super) fn linked_combat_exile(&mut self) -> Option<(usize, AbilityDef, AbilityDef)> {
        let [blocks, blocked, moved, left] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.equipment || self.in_effect || self.granting != 0 {
            return None;
        }
        let attack = blocks.get("Execute")?;
        let defend = blocked.get("Execute")?;
        require_fields(
            blocks,
            &[
                ("Mode", "Blocks"),
                ("ValidCard", "Card.EquippedBy"),
                ("ValidBlocked", "Creature"),
                ("Execute", attack),
                ("OptionalDecider", "You"),
            ],
        )?;
        require_fields(
            blocked,
            &[
                ("Mode", "AttackerBlocked"),
                ("ValidCard", "Card.EquippedBy"),
                ("ValidBlocker", "Creature"),
                ("Execute", defend),
                ("OptionalDecider", "You"),
                ("Secondary", "True"),
            ],
        )?;
        let first = self.sub(attack)?;
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChooseCard"),
                ("DefinedCards", "TriggeredAttackers"),
                ("SubAbility", exile),
            ],
        )?;
        require_fields(
            self.sub(defend)?,
            &[
                ("DB", "ChooseCard"),
                ("DefinedCards", "TriggeredBlockers"),
                ("SubAbility", exile),
            ],
        )?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ChosenCard"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
            ],
        )?;
        let forget = moved.get("Execute")?;
        let clear = left.get("Execute")?;
        require_fields(
            moved,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Exile"),
                ("Destination", "Any"),
                ("Static", "True"),
                ("ValidCard", "Card.IsRemembered+ExiledWithSource"),
                ("Execute", forget),
            ],
        )?;
        require_fields(
            self.sub(forget)?,
            &[("DB", "Pump"), ("ForgetObjects", "TriggeredCard")],
        )?;
        require_fields(
            left,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("Execute", clear),
                ("Static", "True"),
                ("Secondary", "True"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = self.face.statics.iter().position(|r| {
            require_fields(
                r,
                &[
                    ("Mode", "CantBeCast"),
                    (
                        "ValidCard",
                        "Card.nonLand+sharesNameWith Remembered.ExiledWithSource",
                    ),
                    ("Caster", "Opponent"),
                ],
            )
            .is_some()
        })?;
        Some((
            index,
            AbilityDef::Triggered {
                when: Trigger::EquippedBlocksOrBlockedByGroup,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![],
                    groups: vec![],
                    effect: Effect::MayExileCombatPartner,
                }),
            },
            AbilityDef::PlayerRule {
                who: Who::Opponent,
                rule: PlayerRule::CantCastLinkedName,
                only_if: None,
            },
        ))
    }

    /// D-2492. Two events, one instruction about the card moved by
    /// either. Sacrifice watches the old permanent, arrival the new card.
    fn delayed_land_return(&mut self) -> Option<(usize, usize, AbilityDef)> {
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let records = &self.face.triggers;
        let first = records.iter().position(|r| {
            r.get("Mode") == Some("Sacrificed")
                && r.get("ValidCard")
                    .and_then(|v| v.strip_suffix(".YouCtrl"))
                    .is_some_and(|name| card_model::supports_subtype(&[CardType::Land], name))
        })?;
        let cost = &records[first];
        let valid = cost.get("ValidCard")?;
        let subtype = valid.strip_suffix(".YouCtrl")?;
        let exec = cost.get("Execute")?;
        require_fields(
            cost,
            &[
                ("Mode", "Sacrificed"),
                ("ValidCard", valid),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let second = records.iter().position(|r| {
            r.get("Mode") == Some("ChangesZone")
                && r.get("Execute") == Some(exec)
                && r.get("Secondary") == Some("True")
        })?;
        let owned = format!("{subtype}.YouOwn");
        require_fields(
            &records[second],
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", &owned),
                ("Origin", "Hand,Library"),
                ("Destination", "Graveyard"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
                ("Secondary", "True"),
            ],
        )?;
        let delay = self.sub(exec)?;
        let action = delay.get("Execute")?;
        require_fields(
            delay,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "You"),
                ("Execute", action),
            ],
        )?;
        require_fields(
            self.sub(action)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
                ("Defined", "Spawner>TriggeredCard"),
            ],
        )?;
        let effect = self.next_step_for(
            TriggerStep::EndStep,
            Who::You,
            ObjRef::TriggeringCard,
            true,
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                controller: Some(PlayerRef::You),
                shuffle: false,
                transformed: false,
                counters: Vec::new(),
                below: 0,
                entering: Vec::new(),
            },
        );
        let subtype = Selector {
            subtypes: vec![subtype.into()],
            ..Default::default()
        };
        let when = Trigger::Any(vec![
            Trigger::Sacrifices {
                who: Who::You,
                what: ObjFilter::Matching(subtype.clone()),
            },
            Trigger::ChangesZone {
                from: vec![
                    card_model::AffectZone::Hand,
                    card_model::AffectZone::Library,
                ],
                to: vec![card_model::AffectZone::Graveyard],
                one_or_more: false,
                what: ObjFilter::Matching(Selector {
                    owner: Who::You,
                    ..subtype
                }),
            },
        ]);
        Some((
            first,
            second,
            AbilityDef::Triggered {
                when,
                body: Body::Effect(Mode {
                    groups: Vec::new(),
                    targets: Vec::new(),
                    effect,
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        ))
    }

    /// D-358. Forge uses a chain of temporary remembered objects
    /// across two triggers. Recognize all the links as a unit, with
    /// no assumptions about the SVar names or displayed descriptions.
    fn reanimation(&mut self) -> Option<(usize, usize, AbilityDef)> {
        let triggers = &self.face.triggers;
        let enter = triggers
            .iter()
            .position(|r| r.get("IsPresent") == Some("Card.StrictlySelf"))?;
        let first = &triggers[enter];
        let raise = first.get("Execute")?;
        require_fields(
            first,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("IsPresent", "Card.StrictlySelf"),
                ("Execute", raise),
            ],
        )?;
        let cleanup = triggers.iter().position(|r| {
            r.get("Static") == Some("True")
                && r.get("Origin") == Some("Battlefield")
                && r.get("ValidCard") == Some("Card.Self")
        })?;
        let last = &triggers[cleanup];
        let clear = last.get("Execute")?;
        require_fields(
            last,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", clear),
                ("Static", "True"),
            ],
        )?;
        let record = |name| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        require_fields(
            record(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mv = record(raise)?;
        let change = mv.get("SubAbility")?;
        let targeted = self.enchant.is_none();
        let mut moving = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Graveyard"),
            ("Destination", "Battlefield"),
            ("GainControl", "True"),
            ("RememberChanged", "True"),
            ("SubAbility", change),
        ];
        let tapped = mv.get("Tapped") == Some("True");
        if tapped {
            moving.push(("Tapped", "True"));
        }
        let animate = record(change)?;
        let attach = animate.get("SubAbility")?;
        let mut changing = vec![
            ("DB", "Animate"),
            ("Duration", "Permanent"),
            ("SubAbility", attach),
        ];
        let keyword = animate.get("Keywords")?;
        if !keyword.starts_with("Enchant:Creature.IsRemembered:") || keyword.contains(" & ") {
            return None;
        }
        changing.push(("Keywords", keyword));
        if targeted {
            moving.extend([("ValidTgts", "Creature"), ("ChangeNum", "1")]);
            changing.push(("Types", "Aura"));
        } else {
            if self.enchant != Some("Creature.inZoneGraveyard") {
                return None;
            }
            let remove = animate.get("RemoveKeywords")?;
            if remove.contains(" & ")
                || !remove.starts_with("Enchant:Creature.inZoneGraveyard:")
                || !self.face.keywords.iter().any(|kw| kw == remove)
            {
                return None;
            }
            moving.push(("Defined", "Enchanted"));
            changing.extend([("Defined", "Self"), ("RemoveKeywords", remove)]);
        }
        require_fields(mv, &moving)?;
        require_fields(animate, &changing)?;
        let bind = record(attach)?;
        let delay = bind.get("SubAbility")?;
        require_fields(
            bind,
            &[
                ("DB", "Attach"),
                ("Defined", "Remembered"),
                ("SubAbility", delay),
            ],
        )?;
        let delayed = record(delay)?;
        let sac = delayed.get("Execute")?;
        require_fields(
            delayed,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Battlefield"),
                ("Execute", sac),
                ("RememberObjects", "RememberedLKI"),
            ],
        )?;
        let sacrifice = record(sac)?;
        let defined @ ("DelayTriggerRememberedLKI" | "DirectRemembered") =
            sacrifice.get("Defined")?
        else {
            return None;
        };
        require_fields(sacrifice, &[("DB", "SacrificeAll"), ("Defined", defined)])?;
        self.used_svars
            .extend([raise, change, attach, delay, sac, clear].map(str::to_owned));
        let enchant = self.granted.len() as u16;
        self.granted
            .push(AbilityDef::Enchant(TargetFilter::ReanimatedCreature));
        let leave = self.granted.len() as u16;
        self.granted.push(card_model::reanimation_departure());
        Some((
            enter,
            cleanup,
            card_model::reanimation_aura(targeted, tapped, enchant, leave),
        ))
    }

    pub(super) fn return_linked_group(r: &Record) -> bool {
        r.head() == Some(("AB", "ChangeZoneAll"))
            && r.get("Origin") == Some("Exile")
            && r.get("Destination") == Some("Hand")
            && r.get("ChangeType") == Some("Card.ExiledWithSource")
    }

    pub(super) fn return_link(r: &Record) -> bool {
        r.head() == Some(("AB", "ChangeZone"))
            && r.get("Origin") == Some("Exile")
            && r.get("Destination") == Some("Hand")
            && r.get("Defined") == Some("ExiledWith")
    }

    /// CR 607.2a. Only the source's own printed graveyard activation
    /// feeds this grant. Keep one pair, with no competing exile.
    pub(super) fn imprinted_activated(face: &Face) -> bool {
        let ([reader], [activation]) = (face.statics.as_slice(), face.abilities.as_slice()) else {
            return false;
        };
        reader.get("Mode") == Some("Continuous")
            && reader.get("AffectedDefined") == Some("Self")
            && reader.get("GainsAbilitiesOf") == Some("Card.IsImprinted+ExiledWithSource")
            && reader.get("GainsAbilitiesOfZones") == Some("Exile")
            && activation.head() == Some(("AB", "ChangeZone"))
            && activation.get("Origin") == Some("Graveyard")
            && activation.get("Destination") == Some("Exile")
            && activation.get("ValidTgts") == Some("Artifact")
            && activation.get("SubAbility").is_none()
            && activation.get("Imprint") == Some("True")
    }

    pub(super) fn reads_imprint(face: &Face) -> bool {
        face.abilities.iter().any(Self::imprint_reader)
            || face.statics.iter().any(|r| {
                r.get("Mode") == Some("ReduceCost")
                    && r.get("ValidCard") == Some("Card.sharesCardTypeWith Imprinted")
            })
    }

    fn imprint_reader(r: &Record) -> bool {
        (r.head() == Some(("AB", "CopyPermanent"))
            && r.get("Defined") == Some("Imprinted.ExiledWithSource"))
            || matches!(
                (r.head(), r.get("Valid")),
                (Some(("AB", "ManaReflected")), Some("Defined.Imprinted"))
                    | (
                        Some(("AB", "Play")),
                        Some("Card.IsImprinted+ExiledWithSource")
                    )
            )
    }

    /// Forge clears its imprint list in two immediate bookkeeping
    /// triggers. CR 400.7 gives us both operations automatically. Check
    /// both forms and all their parameters before consuming them.
    fn imprint_cleanup(&mut self, rec: &'a Record) -> Option<bool> {
        let rd = Rd::new(rec, "imprint cleanup");
        if rd.get("Mode") != Some("ChangesZone")
            || rd.get("Static") != Some("True")
            || !(rd.get("Destination") == Some("Any")
                || rd.rec.get("Destination").is_none() && rd.rec.get("Origin") == Some("Exile"))
        {
            return None;
        }
        let action = Rd::new(self.sub(rd.get("Execute")?)?, "imprint cleanup action");
        let source = match (rd.get("Origin"), rd.get("ValidCard"), action.rec.head()) {
            (Some("Battlefield"), Some("Card.Self"), Some(("DB", "Cleanup")))
                if action.get("ClearImprinted") == Some("True") =>
            {
                true
            }
            (
                Some("Exile"),
                Some("Card.IsImprinted+ExiledWithSourceLKI" | "Card.IsImprinted+ExiledWithSource"),
                Some(("DB", "Pump")),
            ) if action.get("ForgetImprinted") == Some("TriggeredCard") => false,
            _ => return None,
        };
        rd.finish(&mut self.blockers);
        action.finish(&mut self.blockers);
        Some(source)
    }

    /// D-449. All these instructions can affect only the original
    /// source permanent. A bare battlefield existence test is redundant.
    pub(super) fn entrant_source_only(&self, body: &Body) -> bool {
        let Body::Effect(m) = body else { return false };
        if !m.targets.is_empty() {
            return false;
        }
        match &m.effect {
            Effect::Untap { what: ObjRef::This }
            | Effect::PutCounters {
                what: ObjRef::This, ..
            } => true,
            Effect::Seq(parts) => {
                let [
                    Effect::PutCounters {
                        what: ObjRef::This, ..
                    },
                    Effect::Lasting {
                        about: Some(ObjRef::This),
                        abilities,
                        until_end_of_turn: true,
                        ..
                    },
                ] = parts.as_slice()
                else {
                    return false;
                };
                let [i] = abilities.as_slice() else {
                    return false;
                };
                matches!(
                    self.granted.get(usize::from(*i)),
                    Some(AbilityDef::CombatRule {
                        affected: Affected::Remembered,
                        rule: CombatRule::CantBeBlocked { by: None },
                    })
                )
            }
            _ => false,
        }
    }

    /// CR 607.2a, 605.4a. A targeted land exile on entry and
    /// a mana trigger that reads the name of the linked card.
    fn linked_land_mana(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let mut out = Vec::new();
        // Two cleanup records, the reader and the entry trigger.
        let mut counts = [0; 4];
        for (line, rec) in self.face.triggers.iter().enumerate() {
            let exec = rec.get("Execute")?;
            if rec.get("Mode") == Some("TapsForMana") {
                require_fields(
                    rec,
                    &[
                        ("Mode", "TapsForMana"),
                        ("ValidCard", "Land.sharesNameWith Imprinted"),
                        ("Execute", exec),
                        ("TriggerZones", "Battlefield"),
                        ("Static", "True"),
                    ],
                )?;
                let mana = self.sub(exec)?;
                if mana.head() != Some(("DB", "ManaReflected"))
                    || self.mana_trigger_body(mana)?
                        != (ManaExtra::SameType, ManaTo::TappedController)
                {
                    return None;
                }
                counts[2] += 1;
                out.push((
                    line,
                    AbilityDef::ManaTrigger {
                        tapped: Affected::All(self.selector("Land")?),
                        by: Who::Any,
                        adds: ManaExtra::SameTypeIfLinkedName,
                        to: ManaTo::TappedController,
                        monarch: None,
                    },
                ));
            } else if rec.get("Static") == Some("True") {
                counts[usize::from(self.imprint_cleanup(rec)?)] += 1;
            } else {
                require_fields(
                    rec,
                    &[
                        ("Mode", "ChangesZone"),
                        ("ValidCard", "Card.Self"),
                        ("Origin", "Any"),
                        ("Destination", "Battlefield"),
                        ("Execute", exec),
                        ("OptionalDecider", "You"),
                    ],
                )?;
                require_fields(
                    self.sub(exec)?,
                    &[
                        ("DB", "ChangeZone"),
                        ("Imprint", "True"),
                        ("Origin", "Battlefield"),
                        ("Destination", "Exile"),
                        ("ValidTgts", "Land.YouCtrl"),
                    ],
                )?;
                counts[3] += 1;
                out.push((
                    line,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(ObjFilter::This),
                        body: Body::Effect(Mode {
                            targets: vec![TargetFilter::Permanent(vec![
                                self.selector("Land.YouCtrl")?,
                            ])],
                            groups: Vec::new(),
                            effect: Effect::May(Box::new(Effect::Imprint(Box::new(
                                Effect::Exile {
                                    what: ObjRef::Target(0),
                                },
                            )))),
                        }),
                        intervening_if: None,
                        once_each_turn: false,
                    },
                ));
            }
        }
        (counts == [1; 4]).then_some(out)
    }

    /// CR 607.2a. Accept only a single, unambiguous printed link.
    fn linked_graveyard_exile(abilities: &mut [(usize, AbilityDef)]) -> Option<&mut Mode> {
        let mut links = abilities.iter_mut().filter_map(|(_, a)| match a {
            AbilityDef::Activated {
                from: ActivationZone::Battlefield,
                body: Body::Effect(mode),
                ..
            } if matches!(
                mode.targets.as_slice(),
                [TargetFilter::CardInGraveyard { .. }]
            ) && mode.groups.is_empty()
                && matches!(
                    mode.effect,
                    Effect::Exile {
                        what: ObjRef::Target(0)
                    }
                ) =>
            {
                Some(mode)
            }
            _ => None,
        });
        let link = links.next()?;
        if links.next().is_some() {
            return None;
        }
        Some(link)
    }

    /// D-2229. The payment belongs to the chosen permission.
    pub(super) fn linked_counter_permission(
        &self,
        abilities: &mut [(usize, AbilityDef)],
    ) -> Option<AbilityDef> {
        let [permission] = self.face.statics.as_slice() else {
            return None;
        };
        if !self.permanent() || !self.face.triggers.is_empty() {
            return None;
        }
        let price = permission.get("RaiseCost")?;
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Creature.YouOwn+ExiledWithSource"),
                ("AffectedZone", "Exile"),
                ("EffectZone", "Battlefield"),
                ("Condition", "PlayerTurn"),
                ("RaiseCost", price),
            ],
        )?;
        let count = positive_keyword_number(
            price
                .strip_prefix("RemoveAnyCounter<")?
                .strip_suffix("/Any/Creature>")?,
        )?;
        let link = Self::linked_graveyard_exile(abilities)?;
        link.effect = Effect::Imprint(Box::new(link.effect.clone()));
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: Some(Condition::YourTurn),
            rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::LinkedCreatureCounters { count }),
        })
    }

    /// D-1848. An activation exiles one targeted card from a
    /// graveyard. A continuous permission and its static spell hook
    /// refer to that same group and only to spells cast through it.
    pub(super) fn linked_creature_finality(
        &mut self,
        abilities: &mut [(usize, AbilityDef)],
    ) -> Option<AbilityDef> {
        let [permission] = self.face.statics.as_slice() else {
            return None;
        };
        let [trigger] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() {
            return None;
        }
        let affected = permission.get("Affected")?;
        let kind =
            card_model::CreatureType::named(affected.strip_suffix(".ExiledWithSource+YouOwn")?)?;
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", affected),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let next = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Card.CastSa Spell.MayPlaySource"),
                ("Execute", next),
                ("Static", "True"),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let grant = self.sub(next)?;
        let replacement = grant.get("ReplacementEffects")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", replacement),
                ("RememberObjects", "TriggeredCard"),
            ],
        )?;
        let link = Self::linked_graveyard_exile(abilities)?;
        let replacement = self.finality_replacement(replacement)?;
        link.effect = Effect::Imprint(Box::new(link.effect.clone()));
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::LinkedCreatureFinality {
                kind,
                replacement,
            }),
        })
    }

    /// CR 607.2a. Check the entry instruction, continuing permission
    /// and spending rule together. Only the printed trigger supplies
    /// the cards the permission can see.
    pub(super) fn linked_play(&mut self) -> Option<[AbilityDef; 2]> {
        let ([entry], [rule]) = (self.face.triggers.as_slice(), self.face.statics.as_slice())
        else {
            return None;
        };
        if !self.permanent() {
            return None;
        }
        let first = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", first),
            ],
        )?;
        if rule.get("MayPlayIgnoreColor") == Some("True") {
            require_fields(
                rule,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.ExiledWithSource"),
                    ("MayPlay", "True"),
                    ("MayPlayIgnoreColor", "True"),
                    ("AffectedZone", "Exile"),
                ],
            )?;
            require_fields(
                self.sub(first)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Hand"),
                    ("Destination", "Exile"),
                    ("ChangeType", "Card"),
                    ("DefinedPlayer", "Opponent"),
                    ("Mandatory", "True"),
                    ("Hidden", "True"),
                    ("Duration", "UntilHostLeavesPlay"),
                ],
            )?;
            return Some([
                AbilityDef::Triggered {
                    when: Trigger::Enters(ObjFilter::This),
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::Imprint(Box::new(Effect::opponents_exile_from_hand())),
                    }),
                },
                AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: PlayerRule::PlayLinkedAnyColor,
                    only_if: None,
                },
            ]);
        }
        // Hidden here makes the targeted player choose on
        // resolution even though both pools are public.
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.ExiledWithSource"),
                ("Condition", "PlayerTurn"),
                ("MayPlay", "True"),
                ("MayPlayWithFlash", "True"),
                ("MayPlayIgnoreType", "True"),
                ("EffectZone", "Battlefield"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let one = self.sub(first)?;
        let next = one.get("SubAbility")?;
        require_fields(
            one,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", "Opponent"),
                ("DefinedPlayer", "Targeted"),
                ("Mandatory", "True"),
                ("ChangeType", "Creature.!token"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("Chooser", "Targeted"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("DefinedPlayer", "Targeted"),
                ("Chooser", "Targeted"),
                ("ChangeType", "Card.nonLand"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
            ],
        )?;
        Some([
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode::opponent_exiles_in_sequence()),
            },
            AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::CastLinkedWithFlash,
                only_if: Some(Condition::YourTurn),
            },
        ])
    }

    /// D-1729. A single linked pool, with a separate refill trigger
    /// that responds only to using this specific permission (603.11).
    pub(super) fn shared_exile(&mut self) -> Option<[AbilityDef; 3]> {
        let [permission] = self.face.statics.as_slice() else {
            return None;
        };
        let [enter, loss, cast, land] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() {
            return None;
        }
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.ExiledWithSource"),
                ("MayPlay", "True"),
                ("MayPlayLimit", "1"),
                ("MayPlayIgnoreColor", "True"),
                ("MayPlayPlayer", "ActivePlayer"),
                ("EffectZone", "Battlefield"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let first = enter.get("Execute")?;
        let refill = cast.get("Execute")?;
        require_fields(
            enter,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", first),
            ],
        )?;
        require_fields(
            loss,
            &[
                ("Mode", "LosesGame"),
                ("ValidPlayer", "Player.Opponent"),
                ("TriggerZones", "Battlefield"),
                ("Secondary", "True"),
                ("Execute", first),
            ],
        )?;
        for (record, mode, valid, action) in [
            (cast, "SpellCast", "Card", "Spell.MayPlaySource"),
            (land, "LandPlayed", "Land", "SpellAbility.MayPlaySource"),
        ] {
            require_fields(
                record,
                &[
                    ("Mode", mode),
                    ("ValidCard", valid),
                    ("ValidSA", action),
                    ("TriggerZones", "Battlefield"),
                    ("Execute", refill),
                    ("Secondary", "True"),
                ],
            )?;
        }
        let mut exile = |name, defined, who, when| {
            let dig = self.sub(name)?;
            let n = dig.get("DigNum")?;
            require_fields(
                dig,
                &[
                    ("DB", "Dig"),
                    ("DigNum", n),
                    ("ChangeNum", "All"),
                    ("Defined", defined),
                    ("DestinationZone", "Exile"),
                ],
            )?;
            let count = n.parse::<u32>().ok().filter(|&x| x > 0)?;
            Some(AbilityDef::Triggered {
                when,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::ExileTop {
                        who,
                        count: Amount::Fixed(count),
                    },
                }),
                intervening_if: None,
                once_each_turn: false,
            })
        };
        Some([
            exile(
                first,
                "Player",
                PlayerRef::Each,
                Trigger::Any(vec![
                    Trigger::Enters(ObjFilter::This),
                    Trigger::PlayerLoses(card_model::LosingPlayer::Opponent),
                ]),
            )?,
            AbilityDef::PlayerRule {
                who: Who::Any,
                only_if: None,
                rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::SharedExile),
            },
            exile(
                refill,
                "TriggeredCardController",
                PlayerRef::TriggeringPlayer,
                Trigger::PlayedLinkedCard,
            )?,
        ])
    }

    /// D-882. Forge's static MayPlaySource events describe the
    /// immediate result of using one permission. Require the
    /// linked lines together. No responding trigger is created.
    pub(super) fn play_benefit(&mut self) -> Option<(usize, AbilityDef)> {
        if !self.permanent()
            || self
                .face
                .statics
                .iter()
                .filter(|s| s.get("MayPlay").is_some())
                .count()
                != 1
        {
            return None;
        }
        let (index, permission) = self
            .face
            .statics
            .iter()
            .enumerate()
            .find(|(_, s)| s.get("MayPlay") == Some("True"))?;
        let filter = permission.get("ValidAfterStack")?;
        if let Some(cap) = filter.strip_prefix("Spell.cmcLE") {
            // D-883. Both records must use the same linked grant.
            let max_mana_value = cap.parse::<u32>().ok()?;
            require_fields(
                permission,
                &[
                    ("Mode", "Continuous"),
                    (
                        "Affected",
                        &format!("Permanent.YouOwn+cmcLE{cap},Land.YouOwn"),
                    ),
                    ("ValidAfterStack", filter),
                    ("Condition", "PlayerTurn"),
                    ("MayPlay", "True"),
                    ("MayPlayLimit", "1"),
                    ("EffectZone", "Battlefield"),
                    ("AffectedZone", "Graveyard"),
                ],
            )?;
            let [cast, land] = self.face.triggers.as_slice() else {
                return None;
            };
            let apply = cast.get("Execute")?;
            for (record, mode, valid, action) in [
                (cast, "SpellCast", "Card", "Spell.MayPlaySource"),
                (land, "LandPlayed", "Land", "SpellAbility.MayPlaySource"),
            ] {
                require_fields(
                    record,
                    &[
                        ("Mode", mode),
                        ("ValidCard", valid),
                        ("ValidSA", action),
                        ("Static", "True"),
                        ("TriggerZones", "Battlefield"),
                        ("Execute", apply),
                        ("Secondary", "True"),
                    ],
                )?;
            }
            let change = self.sub(apply)?;
            let trigger = change.get("Triggers")?;
            require_fields(
                change,
                &[
                    ("DB", "Animate"),
                    ("Defined", "TriggeredCardLKICopy"),
                    ("Duration", "Permanent"),
                    ("Triggers", trigger),
                ],
            )?;
            let grants = self.grant(Given::Triggered, trigger, ',')?;
            let &[grant] = grants.as_slice() else {
                return None;
            };
            if !matches!(
                &self.granted[grant as usize],
                AbilityDef::Triggered {
                    when: Trigger::Dies(ObjFilter::This),
                    intervening_if: None,
                    once_each_turn: false,
                    ..
                }
            ) {
                return None;
            }
            return Some((
                index,
                AbilityDef::PlayerRule {
                    who: Who::You,
                    only_if: Some(Condition::YourTurn),
                    rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::GraveyardPermanent {
                        max_mana_value,
                        grant,
                    }),
                },
            ));
        }
        let [cast] = self.face.triggers.as_slice() else {
            return None;
        };
        let min_power = filter
            .strip_prefix("Spell.Creature+powerGE")?
            .parse::<i32>()
            .ok()?;
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("AffectedZone", "Library"),
                ("Affected", "Card.TopLibrary+YouOwn+nonLand"),
                ("ValidAfterStack", filter),
            ],
        )?;
        let apply = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Creature"),
                ("ValidActivatingPlayer", "You"),
                ("ValidSA", "Spell.MayPlaySource"),
                ("TriggerZones", "Battlefield"),
                ("Secondary", "True"),
                ("Static", "True"),
                ("Execute", apply),
            ],
        )?;
        require_fields(
            self.sub(apply)?,
            &[
                ("DB", "Animate"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Keywords", "Haste"),
            ],
        )?;
        Some((
            index,
            AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::TopCreatureHaste { min_power }),
                only_if: None,
            },
        ))
    }

    /// D-1200. The two bookkeeping triggers describe the links'
    /// lifetime. Object identities implement that lifetime without
    /// adding cleanup triggers to the stack (CR 400.7, 607.2a).
    fn linked_creature_entry(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let mut cleanup = [false; 2];
        let mut entry = None;
        for (i, trigger) in self.face.triggers.iter().enumerate() {
            let action = trigger.get("Execute")?;
            let body = self.sub(action)?;
            if trigger.get("Static").is_some() {
                let (index, origin, valid) = match trigger.get("Origin")? {
                    "Battlefield" => (0, "Battlefield", "Card.Self"),
                    "Exile" => (1, "Exile", "Card.IsImprinted"),
                    _ => return None,
                };
                if std::mem::replace(&mut cleanup[index], true) {
                    return None;
                }
                require_fields(
                    trigger,
                    &[
                        ("Mode", "ChangesZone"),
                        ("Origin", origin),
                        ("Destination", "Any"),
                        ("Static", "True"),
                        ("ValidCard", valid),
                        ("Execute", action),
                    ],
                )?;
                require_fields(body, &[("DB", "Cleanup"), ("ClearImprinted", "True")])?;
            } else {
                if entry.replace(i).is_some() {
                    return None;
                }
                require_fields(
                    trigger,
                    &[
                        ("Mode", "ChangesZone"),
                        ("Origin", "Any"),
                        ("Destination", "Battlefield"),
                        ("ValidCard", "Card.Self"),
                        ("Execute", action),
                        ("OptionalDecider", "You"),
                    ],
                )?;
                require_fields(
                    body,
                    &[
                        ("DB", "ChangeZone"),
                        ("Origin", "Battlefield"),
                        ("Destination", "Exile"),
                        ("ValidTgts", "Creature.!token"),
                        ("Imprint", "True"),
                        ("Unimprint", "True"),
                        ("ImprintLast", "True"),
                    ],
                )?;
            }
        }
        if cleanup != [true, true] {
            return None;
        }
        Some(vec![(
            entry?,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::Permanent(vec![Selector {
                        types: vec![CardType::Creature],
                        token: Some(false),
                        ..Selector::default()
                    }])],
                    groups: Vec::new(),
                    effect: Effect::May(Box::new(Effect::Imprint(Box::new(Effect::Exile {
                        what: ObjRef::Target(0),
                    })))),
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        )])
    }

    // D-1292. One action shared across both event alternatives. The
    // cleanup records model its lifetime and do not go on the stack.
    fn scry_surveil_cast(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let [scry, surveil, leave, turn] = self.face.triggers.as_slice() else {
            return None;
        };
        let exec = scry.get("Execute")?;
        for (mode, r) in [("Scry", scry), ("Surveil", surveil)] {
            let mut fields = vec![
                ("Mode", mode),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
                ("PresentDefined", "Remembered"),
                ("IsPresent", "Card"),
                ("PresentCompare", "EQ0"),
            ];
            if mode == "Surveil" {
                fields.push(("Secondary", "True"));
            }
            require_fields(r, &fields)?;
        }
        let cleanup = leave.get("Execute")?;
        require_fields(
            leave,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", cleanup),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            turn,
            &[
                ("Mode", "TurnBegin"),
                ("ValidPlayer", "Player"),
                ("Execute", cleanup),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let look = self.sub(exec)?;
        let play = look.get("SubAbility")?;
        require_fields(
            look,
            &[
                ("DB", "PeekAndReveal"),
                ("NoReveal", "True"),
                ("SubAbility", play),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("DB", "Play"),
                ("Defined", "TopOfLibrary"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("RememberPlayed", "True"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
            ],
        )?;
        Some(vec![(
            0,
            AbilityDef::Triggered {
                when: Trigger::UntilActionTaken(Box::new(Trigger::Any(vec![
                    Trigger::Scry,
                    Trigger::Surveil,
                ]))),
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::LibraryCast(card_model::LibraryCast::LookTop),
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        )])
    }

    /// All `T:` lines. Two lines that run the same ability, one marked `Secondary$`, are
    /// one ability with two events ("enters or attacks").
    // D-1299. The two rows specify the active zones of one
    // intervening-if trigger. Recognize the complete pair or neither.
    fn eminence_cast(&mut self) -> Option<(usize, usize, AbilityDef)> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let records = &self.face.triggers;
        let first = records.iter().position(|r| {
            r.get("Mode") == Some("SpellCast") && r.get("TriggerZones") == Some("Command")
        })?;
        let r = &records[first];
        let valid = r.get("ValidCard")?;
        let kind =
            card_model::CreatureType::named(valid.strip_prefix("Card.")?.strip_suffix("+Other")?)?;
        let exec = r.get("Execute")?;
        let second = records.iter().position(|r| {
            r.get("Execute") == Some(exec) && r.get("TriggerZones") == Some("Battlefield")
        })?;
        for (index, zone) in [(first, "Command"), (second, "Battlefield")] {
            let mut fields = vec![
                ("Mode", "SpellCast"),
                ("ValidCard", valid),
                ("ValidActivatingPlayer", "You"),
                ("TriggerZones", zone),
                ("IsPresent", "Card.StrictlySelf"),
                ("PresentZone", zone),
                ("Execute", exec),
            ];
            if index == second {
                fields.push(("Secondary", "True"));
            }
            require_fields(&records[index], &fields)?;
        }
        let make = self.sub(exec)?;
        let token = make.get("TokenScript")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
            ],
        )?;
        self.ordinary_token(token);
        Some((
            first,
            second,
            AbilityDef::Triggered {
                when: Trigger::Cast {
                    by: Who::You,
                    types: Vec::new(),
                    spells: vec![Selector {
                        subtypes: vec![kind.name().into()],
                        ..Selector::default()
                    }],
                    nth: None,
                    copies: false,
                },
                intervening_if: Some(Condition::SourceInCommandOrBattlefield),
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Amount::Fixed(1),
                        token: token.into(),
                    },
                }),
                once_each_turn: false,
            },
        ))
    }

    /// D-1396. Forge implements one symmetric link with two
    /// complementary triggers. The cleanup only clears the choice
    /// when this object changes zones, already implicit in CR 400.7.
    fn paired_damage(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [first, second, cleanup] = self.face.triggers.as_slice() else {
            return None;
        };
        for (record, recipient, other, secondary) in [
            (first, "Player.Chosen", "Player.IsRemembered", false),
            (second, "Player.IsRemembered", "Player.Chosen", true),
        ] {
            let exec = record.get("Execute")?;
            let mut fields = vec![
                ("Mode", "DamageDoneOnce"),
                ("ActiveZones", "Battlefield"),
                ("ValidTarget", recipient),
                ("Execute", exec),
            ];
            if secondary {
                fields.push(("Secondary", "True"));
            }
            require_fields(record, &fields)?;
            let loss = self.sub(exec)?;
            let n = loss.get("LifeAmount")?;
            require_fields(
                loss,
                &[("DB", "LoseLife"), ("Defined", other), ("LifeAmount", n)],
            )?;
            if self.svar(n)? != "TriggerCount$DamageAmount" {
                return None;
            }
        }
        let clear = cleanup.get("Execute")?;
        require_fields(
            cleanup,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", clear),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(vec![(
            0,
            AbilityDef::Triggered {
                when: Trigger::Damage {
                    by: None,
                    to: DamageTo::OneOfChosenPlayers,
                    combat: None,
                    per: DamagePer::Recipient,
                },
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::LoseLife {
                        who: PlayerRef::OtherChosenPlayer,
                        amount: Amount::TriggeringAmount,
                    },
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        )])
    }

    /// CR 607.1c, 607.2c. Forge transfers the previous token
    /// group to an imprint list before it creates the new group.
    /// Require the complete sequence, including source cleanup.
    fn replace_prior_tokens(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let [entry, cleanup] = self.face.triggers.as_slice() else {
            return None;
        };
        let first = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Creature.!token+OppCtrl"),
                ("TriggerZones", "Battlefield"),
                ("Execute", first),
            ],
        )?;
        let imprint = self.sub(first)?;
        let make = imprint.get("SubAbility")?;
        require_fields(
            imprint,
            &[
                ("DB", "Pump"),
                ("ImprintCards", "Remembered"),
                ("SubAbility", make),
            ],
        )?;
        let copy = self.sub(make)?;
        let exile = copy.get("SubAbility")?;
        require_fields(
            copy,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Controller", "You"),
                ("AddTypes", "Artifact"),
                ("RememberTokens", "True"),
                ("SubAbility", exile),
            ],
        )?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Card.IsImprinted"),
            ],
        )?;
        let clear = cleanup.get("Execute")?;
        require_fields(
            cleanup,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("TriggerZones", "Battlefield"),
                ("Execute", clear),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(vec![(
            0,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::Matching(Selector {
                    types: vec![CardType::Creature],
                    controller: Who::Opponent,
                    token: Some(false),
                    ..Selector::default()
                })),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::CopyPermanent {
                        what: CopyWhat::ReplacePriorTokens,
                        count: Amount::Fixed(1),
                        except: vec![CopyExcept::AddTypes {
                            card_types: vec![CardType::Artifact],
                            subtypes: Vec::new(),
                        }],
                        gains: Vec::new(),
                        tapped: false,
                        attacking: false,
                    },
                }),
            },
        )])
    }

    /// D-1836. The static damage marker encodes public history,
    /// not a trigger that goes onto the stack. Validate both ends.
    fn named_combat_loss(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [record, end] = self.face.triggers.as_slice() else {
            return None;
        };
        if self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let source = record.get("ValidSource")?;
        let name = source.strip_prefix("Card.named")?.replace(';', ",");
        if name != self.face.name {
            return None;
        }
        let damaged = record.get("Execute")?;
        require_fields(
            record,
            &[
                ("Mode", "DamageDone"),
                ("CombatDamage", "True"),
                ("ValidSource", source),
                ("ValidTarget", "Player"),
                ("Static", "True"),
                ("Execute", damaged),
            ],
        )?;
        let marker = format!("Damaged by {name}");
        require_fields(
            self.sub(damaged)?,
            &[
                ("DB", "Effect"),
                ("Name", &marker),
                ("Duration", "Permanent"),
                ("EffectOwner", "TriggeredTarget"),
                ("Unique", "True"),
            ],
        )?;
        let action = end.get("Execute")?;
        require_fields(
            end,
            &[
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "You"),
                ("Execute", action),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let lose = self.sub(action)?;
        let life = lose.get("LifeAmount")?;
        let recipients = format!(
            "Opponent.HasCardsInCommand_Effect.named{}_GE1",
            marker.replace(',', ";")
        );
        require_fields(
            lose,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", life),
                ("Defined", &recipients),
            ],
        )?;
        let amount = if let Ok(n) = life.parse::<u32>() {
            Amount::Fixed(n)
        } else if self.svar(life)? == "Count$LifeYouGainedThisTurn" {
            Amount::LifeThisTurn {
                players: Who::You,
                gained: true,
            }
        } else {
            return None;
        };
        Some(vec![(
            1,
            AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step: TriggerStep::EndStep,
                    whose: Who::You,
                },
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::NamedCombatLifeLoss { name, amount },
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        )])
    }

    /// D-2157. The entry and cast instructions share an imprint
    /// group. Only the most recent stack move is remembered separately.
    fn linked_spell_exchange(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [entry, cast, leaving, reset] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() || self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let top = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("Execute", top),
            ],
        )?;
        let top = self.sub(top)?;
        let n = top.get("DigNum")?;
        require_fields(
            top,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("Defined", "Player"),
                ("DestinationZone", "Exile"),
                ("Imprint", "True"),
            ],
        )?;
        let n = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let take = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Card.wasCastFromTheirHand"),
                ("Execute", take),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let take = self.sub(take)?;
        let offer = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("Imprint", "True"),
                ("SubAbility", offer),
                ("RememberChanged", "True"),
            ],
        )?;
        let offer = self.sub(offer)?;
        let clear = offer.get("SubAbility")?;
        require_fields(
            offer,
            &[
                ("DB", "Play"),
                ("ValidZone", "Exile"),
                ("Valid", "Card.IsImprinted+!IsRemembered+nonLand"),
                ("Controller", "TriggeredCardController"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("ConditionDefined", "TriggeredCard"),
                ("ConditionPresent", "Card.IsRemembered"),
                ("ConditionCompare", "EQ1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        // CR 400.7. Only cards still in exile and the original
        // permanent's identity survive in this trigger's link.
        for (listener, origin, valid, action) in [
            (
                leaving,
                "Exile",
                "Card.IsImprinted",
                &[
                    ("DB", "Pump"),
                    ("Defined", "TriggeredCard"),
                    ("ForgetImprinted", "TriggeredCard"),
                ][..],
            ),
            (
                reset,
                "Battlefield",
                "Card.Self",
                &[("DB", "Cleanup"), ("ClearImprinted", "True")][..],
            ),
        ] {
            let exec = listener.get("Execute")?;
            require_fields(
                listener,
                &[
                    ("Mode", "ChangesZone"),
                    ("Origin", origin),
                    ("Destination", "Any"),
                    ("Static", "True"),
                    ("ValidCard", valid),
                    ("Execute", exec),
                ],
            )?;
            require_fields(self.sub(exec)?, action)?;
        }
        let trigger = |when, effect| AbilityDef::Triggered {
            when,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        };
        Some(vec![
            (
                0,
                trigger(
                    Trigger::Enters(ObjFilter::This),
                    Effect::ExileTop {
                        who: PlayerRef::Each,
                        count: Amount::Fixed(n),
                    },
                ),
            ),
            (
                1,
                trigger(
                    Trigger::Cast {
                        by: Who::Any,
                        types: Vec::new(),
                        spells: vec![Selector {
                            cast: Some(spell_event_origin("wasCastFromTheirHand")?),
                            ..Selector::default()
                        }],
                        nth: None,
                        copies: false,
                    },
                    Effect::ExileSpellForLinkedCast,
                ),
            ),
        ])
    }

    /// CR 607.2a, 607.3. Only this spell exile and the matching
    /// attack trigger share the public group. Casting moves the
    /// card itself, unlike the abilities that copy imprinted cards.
    fn cast_linked_spells_on_attack(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [entry, attack] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting!=0
            || !self.oracle_says("if a card is exiled with it, you may cast the exiled card without paying its mana cost") {
            return None;
        }
        let first = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", first),
            ],
        )?;
        require_fields(
            self.sub(first)?,
            &[
                ("DB", "ChangeZone"),
                ("TargetType", "Spell.OppCtrl"),
                ("ValidTgts", "Card"),
                ("TgtZone", "Stack"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
            ],
        )?;
        let second = attack.get("Execute")?;
        require_fields(
            attack,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("Execute", second),
                ("IsPresent", "Card.ExiledWithSource"),
                ("PresentZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(second)?,
            &[
                ("DB", "Play"),
                ("Defined", "ExiledWithSource"),
                ("Amount", "All"),
                ("Controller", "You"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
            ],
        )?;
        Some(vec![
            (
                0,
                AbilityDef::Triggered {
                    when: Trigger::Enters(ObjFilter::This),
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: vec![TargetFilter::SpellMatching(Selector {
                            controller: Who::Opponent,
                            ..Default::default()
                        })],
                        groups: Vec::new(),
                        effect: Effect::Imprint(Box::new(Effect::Exile {
                            what: ObjRef::Target(0),
                        })),
                    }),
                },
            ),
            (
                1,
                AbilityDef::Triggered {
                    when: Trigger::Attacks(ObjFilter::This),
                    intervening_if: Some(Condition::HasLinkedExile),
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::PlayNow {
                            from: card_model::PlaySource::LinkedSpellCards,
                            spells: Vec::new(),
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: None,
                        },
                    }),
                },
            ),
        ])
    }

    /// D-2234. Recognize the pair as a unit. Only a successful
    /// resolution can supply a card for the later upkeep offer.
    fn random_linked_spell(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [cast, upkeep] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() {
            return None;
        }
        let watch = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                (
                    "ValidCard",
                    "Instant.wasCastFromTheirHand,Sorcery.wasCastFromTheirHand",
                ),
                ("TriggerZones", "Battlefield"),
                ("Execute", watch),
            ],
        )?;
        let grant = self.sub(watch)?;
        let rule = grant.get("ReplacementEffects")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", rule),
                ("RememberObjects", "TriggeredCard"),
            ],
        )?;
        let rule = self.sub(rule)?;
        let store = rule.get("ReplaceWith")?;
        require_fields(
            rule,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Card.IsRemembered"),
                ("Origin", "Stack"),
                ("Destination", "Graveyard"),
                ("Fizzle", "False"),
                ("ReplaceWith", store),
            ],
        )?;
        let store = self.sub(store)?;
        let end = store.get("SubAbility")?;
        require_fields(
            store,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ReplacedCard"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("ExiledWithEffectSource", "True"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        let choose = upkeep.get("Execute")?;
        let check = upkeep.get("CheckSVar")?;
        let minimum = upkeep.get("SVarCompare")?;
        let n = positive_keyword_number(minimum.strip_prefix("GE")?)?;
        if self.svar(check)? != "ExiledWith$Amount" {
            return None;
        }
        require_fields(
            upkeep,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("CheckSVar", check),
                ("SVarCompare", minimum),
                ("TriggerZones", "Battlefield"),
                ("Execute", choose),
            ],
        )?;
        let choose = self.sub(choose)?;
        let offer = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("ChoiceZone", "Exile"),
                ("AtRandom", "True"),
                ("Choices", "Card.ExiledWithSource"),
                ("SubAbility", offer),
            ],
        )?;
        let offer = self.sub(offer)?;
        let clear = offer.get("SubAbility")?;
        require_fields(
            offer,
            &[
                ("DB", "Play"),
                ("Defined", "ChosenCard"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;

        let origin = spell_event_origin("wasCastFromTheirHand")?;
        let replacement = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: card_model::Replaces::RememberedSpellToGraveyard,
            with: card_model::ReplaceWith::LinkedExile,
        });
        let trigger = |when, intervening_if, effect| AbilityDef::Triggered {
            when,
            intervening_if,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        };
        Some(vec![
            (
                0,
                trigger(
                    Trigger::Cast {
                        by: Who::Any,
                        types: Vec::new(),
                        spells: vec![Selector {
                            types: vec![CardType::Instant, CardType::Sorcery],
                            cast: Some(origin),
                            ..Default::default()
                        }],
                        nth: None,
                        copies: false,
                    },
                    None,
                    Effect::Lasting {
                        abilities: vec![replacement],
                        about: Some(ObjRef::Triggering),
                        until_end_of_turn: false,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                    },
                ),
            ),
            (
                1,
                trigger(
                    Trigger::BeginningOf {
                        step: TriggerStep::Upkeep,
                        whose: Who::You,
                    },
                    Some(Condition::Compare {
                        amount: Amount::LinkedCardCount,
                        cmp: card_model::Cmp::AtLeast,
                        n,
                    }),
                    Effect::PlayNow {
                        from: card_model::PlaySource::RandomLinkedSpell,
                        cast_only: true,
                        spells: Vec::new(),
                        free: true,
                        optional: true,
                        count: Some(1),
                    },
                ),
            ),
        ])
    }

    // D-2224. A search and a repeated end-step trigger share exactly
    // the cards this instance exiled. Hidden$ selects from a zone and
    // does not conceal cards in this face-up exile group.
    fn random_land_entries(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [entry, end] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() || self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let search = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", search),
            ],
        )?;
        let find = self.sub(search)?;
        let n = find.get("ChangeNum")?;
        require_fields(
            find,
            &[
                ("DB", "ChangeZone"),
                ("ChangeType", "Land.YouOwn"),
                ("ChangeNum", n),
                ("DifferentNames", "True"),
                ("Origin", "Library"),
                ("Destination", "Exile"),
            ],
        )?;
        let put = end.get("Execute")?;
        require_fields(
            end,
            &[
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", put),
            ],
        )?;
        require_fields(
            self.sub(put)?,
            &[
                ("DB", "ChangeZone"),
                ("Hidden", "True"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
                ("AtRandom", "True"),
                ("ChangeType", "Card.ExiledWithSource"),
            ],
        )?;
        let trigger = |when, effect| AbilityDef::Triggered {
            when,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
            intervening_if: None,
            once_each_turn: false,
        };
        let exile = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            to: CardDest::Exile,
            cards: vec![Selector {
                types: vec![CardType::Land],
                ..Default::default()
            }],
            count: Amount::Fixed(positive_keyword_number(n)?),
            must: false,
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            selection: Some(card_model::CardSelectionRule::DifferentNames),
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(vec![
            (
                0,
                trigger(
                    Trigger::Enters(ObjFilter::This),
                    Effect::Imprint(Box::new(exile)),
                ),
            ),
            (
                1,
                trigger(
                    Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::You,
                    },
                    Effect::RandomLinkedEntry,
                ),
            ),
        ])
    }

    /// CR 701.20a, 610.3. The revealed hands supply the choices,
    /// while only the cards actually exiled supply the later copies.
    fn temporary_hand_exile(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [entry] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() {
            return None;
        }
        let reveal = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", reveal),
            ],
        )?;
        let reveal = self.sub(reveal)?;
        let each = reveal.get("SubAbility")?;
        require_fields(
            reveal,
            &[
                ("DB", "RevealHand"),
                ("Defined", "Player.Opponent"),
                ("ImprintRevealed", "True"),
                ("SubAbility", each),
            ],
        )?;
        let each = self.sub(each)?;
        let exile = each.get("RepeatSubAbility")?;
        let cleanup = each.get("SubAbility")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("RepeatSubAbility", exile),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("DefinedPlayer", "Remembered"),
                ("ChangeType", "Creature.IsImprinted"),
                ("ChangeNum", "1"),
                ("AlreadyRevealed", "True"),
                ("Chooser", "You"),
                ("Duration", "UntilHostLeavesPlay"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        Some(vec![(
            0,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Imprint(Box::new(Effect::temporary_hand_exile())),
                }),
            },
        )])
    }

    /// D-2242. The dying permanent supplies the model. Only the
    /// graveyard cards actually exiled by this trigger can return.
    fn linked_death_copy(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let [death] = self.face.triggers.as_slice() else {
            return None;
        };
        let first = death.get("Execute")?;
        require_fields(
            death,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ValidCard", "Creature.Other+!token+YouCtrl"),
                ("Execute", first),
            ],
        )?;
        let exile = self.sub(first)?;
        let make = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("Defined", "TriggeredNewCardLKICopy"),
                ("RememberChanged", "True"),
                ("SubAbility", make),
            ],
        )?;
        let copy = self.sub(make)?;
        let kind = card_model::CreatureType::named(copy.get("AddTypes")?)?;
        let leave = copy.get("AddTriggers")?;
        let restore = copy.get("AddSVars")?;
        let clear = copy.get("SubAbility")?;
        require_fields(
            copy,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredCardLKICopy"),
                ("AddTypes", kind.name()),
                ("AddSVars", restore),
                ("AddTriggers", leave),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("TokenRemembered", "Remembered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(leave)?,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", restore),
            ],
        )?;
        require_fields(
            self.sub(restore)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Graveyard"),
                ("Defined", "Remembered"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let slot = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::token_exile_return());
        Some(vec![(0, AbilityDef::linked_death_copy(kind, slot))])
    }

    /// D-2244. Bind the optional death exile to the end-step
    /// count and mandatory sacrifice, including the cost's payer.
    fn linked_death_return(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let [death, end] = self.face.triggers.as_slice() else {
            return None;
        };
        let first = death.get("Execute")?;
        let filter = death.get("ValidCard")?;
        let threshold = filter
            .strip_prefix("Creature.toughnessGE")?
            .strip_suffix("+YouOwn")?;
        let toughness = i32::try_from(positive_keyword_number(threshold)?).ok()?;
        require_fields(
            death,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("TriggerZones", "Battlefield"),
                ("ValidCard", filter),
                ("OptionalDecider", "You"),
                ("Execute", first),
            ],
        )?;
        require_fields(
            self.sub(first)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("Defined", "TriggeredNewCardLKICopy"),
            ],
        )?;
        let restore = end.get("Execute")?;
        let check = end.get("CheckSVar")?;
        let comparison = end.get("SVarCompare")?;
        let count = positive_keyword_number(comparison.strip_prefix("GE")?)?;
        if self.svar(check)? != "ExiledWith$Amount" {
            return None;
        }
        require_fields(
            end,
            &[
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("TriggerZones", "Battlefield"),
                ("CheckSVar", check),
                ("SVarCompare", comparison),
                ("Execute", restore),
            ],
        )?;
        require_fields(
            self.sub(restore)?,
            &[
                ("AB", "ChangeZone"),
                ("Cost", "Mandatory Sac<1/CARDNAME>"),
                ("Defined", "ExiledWith"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
            ],
        )?;
        let trigger = |when, intervening_if, effect| AbilityDef::Triggered {
            when,
            intervening_if,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        };
        Some(vec![
            (
                0,
                trigger(
                    Trigger::Dies(ObjFilter::Matching(Selector {
                        types: vec![CardType::Creature],
                        owner: Who::You,
                        toughness_min: Some(toughness),
                        ..Default::default()
                    })),
                    None,
                    Effect::May(Box::new(Effect::Imprint(Box::new(Effect::Exile {
                        what: ObjRef::EventGraveyardCard,
                    })))),
                ),
            ),
            (
                1,
                trigger(
                    Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::Any,
                    },
                    Some(Condition::Compare {
                        amount: Amount::LinkedCardCount,
                        cmp: card_model::Cmp::AtLeast,
                        n: count,
                    }),
                    Effect::IfDone {
                        first: Box::new(Effect::SacrificeThis),
                        then: Box::new(Effect::LinkedToBattlefield { tapped: false }),
                    },
                ),
            ),
        ])
    }

    /// CR 508.1, 608.2i. The two static records are Forge bookkeeping.
    /// Use actual direct declarations from the previous combat instead.
    fn attack_random_new_opponent(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.face.types.iter().any(|t| t == "Creature")
        {
            return None;
        }
        let [begin, attack, end] = self.face.triggers.as_slice() else {
            return None;
        };
        let choose = begin.get("Execute")?;
        require_fields(
            begin,
            &[
                ("Mode", "Phase"),
                ("Phase", "BeginCombat"),
                ("ValidPlayer", "You"),
                ("Execute", choose),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let decision = self.sub(choose)?;
        let chosen = decision.get("ChooseSubAbility")?;
        let none = decision.get("CantChooseSubAbility")?;
        require_fields(
            decision,
            &[
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", "Player.Opponent+!IsRemembered"),
                ("Random", "True"),
                ("ChooseSubAbility", chosen),
                ("CantChooseSubAbility", none),
            ],
        )?;
        let grant = self.sub(chosen)?;
        let rule = grant.get("StaticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("Defined", "Self"),
                ("StaticAbilities", rule),
                ("Duration", "UntilEndOfCombat"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "MustAttack"),
                ("ValidCreature", "Card.EffectSource"),
                ("MustAttack", "ChosenPlayer"),
            ],
        )?;
        let tap = self.sub(none)?;
        let cleanup = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[("DB", "Tap"), ("Defined", "Self"), ("SubAbility", cleanup)],
        )?;
        let log = attack.get("Execute")?;
        require_fields(
            attack,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("Execute", log),
                ("Static", "True"),
            ],
        )?;
        let clear = self.sub(log)?;
        let record = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", record),
            ],
        )?;
        require_fields(
            self.sub(record)?,
            &[
                ("DB", "Pump"),
                ("RememberObjects", "TriggeredDefendingPlayer"),
            ],
        )?;
        require_fields(
            end,
            &[
                ("Mode", "Phase"),
                ("Phase", "EndCombat"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", cleanup),
                ("IsPresent", "Card.!attackedThisTurn+Self"),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenPlayer", "True"),
                ("ClearRemembered", "True"),
            ],
        )?;
        Some(vec![(
            0,
            AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step: TriggerStep::BeginCombat,
                    whose: Who::You,
                },
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    effect: Effect::AttackRandomNewOpponent,
                    targets: Vec::new(),
                    groups: Vec::new(),
                }),
            },
        )])
    }

    /// CR 508.3d. Compile the linked attack and reset records into
    /// one first-occurrence event. Verify all uses of the switch.
    fn first_power_attack(&mut self) -> Option<AbilityDef> {
        let [attack, entry, turn] = self.face.triggers.as_slice() else {
            return None;
        };
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let power = attack.get("CheckSVar")?;
        let comparison = attack.get("SVarCompare")?;
        let threshold = positive_keyword_number(comparison.strip_prefix("GE")?)?;
        if !self.oracle_says(&format!("whenever you attack with creatures with total power {threshold} or greater for the first time each turn")) {
            return None;
        }
        let untap = attack.get("Execute")?;
        require_fields(
            attack,
            &[
                ("Mode", "AttackersDeclared"),
                ("ValidAttackers", "Creature.YouCtrl"),
                ("Execute", untap),
                ("TriggerZones", "Battlefield"),
                ("CheckSVar", power),
                ("SVarCompare", comparison),
                ("NoResolvingCheck", "True"),
            ],
        )?;
        let flag = self
            .svar(power)?
            .strip_prefix("Count$Valid Creature.attacking$CardPower/Times.")?;
        if flag.is_empty()
            || !flag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || self.face.svars.contains_key(flag)
        {
            return None;
        }
        let reset = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", reset),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            turn,
            &[
                ("Mode", "TurnBegin"),
                ("Execute", reset),
                ("Static", "True"),
            ],
        )?;
        let start = self.sub(reset)?;
        require_fields(
            start,
            &[
                ("DB", "StoreSVar"),
                ("SVar", flag),
                ("Type", "Number"),
                ("Expression", "1"),
            ],
        )?;
        let all = self.sub(untap)?;
        let extra = all.get("SubAbility")?;
        let creatures = "Creature.YouCtrl+attacking";
        require_fields(
            all,
            &[
                ("DB", "UntapAll"),
                ("ValidCards", creatures),
                ("SubAbility", extra),
            ],
        )?;
        let phase = self.sub(extra)?;
        let used = phase.get("SubAbility")?;
        require_fields(
            phase,
            &[
                ("DB", "AddPhase"),
                ("ExtraPhase", "Combat"),
                ("AfterPhase", "EndCombat"),
                ("SubAbility", used),
            ],
        )?;
        require_fields(
            self.sub(used)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", flag),
                ("Type", "Number"),
                ("Expression", "0"),
            ],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::PlayerAttacksWhen {
                by: Who::You,
                check: Box::new(card_model::AttackCheck::FirstWithTotalPower {
                    at_least: threshold,
                }),
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: vec![],
                groups: vec![],
                effect: Effect::Seq(vec![
                    Effect::UntapAll(self.selector(creatures)?),
                    Effect::ExtraPhases {
                        phase: card_model::AddedPhase::Combat,
                        after: card_model::PhaseBoundary::Combat,
                        count: Amount::Fixed(1),
                        followed_by_main: false,
                        untap_trigger: None,
                    },
                ]),
            }),
        })
    }

    /// D-2811. CR 603.4, 607.2a. Combine only a paired land play
    /// and cast with the same intervening condition and damage recipient.
    fn linked_type_damage(&mut self) -> Option<Vec<(usize, AbilityDef)>> {
        let [entry, land, cast] = self.face.triggers.as_slice() else {
            return None;
        };
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let action = land.get("Execute")?;
        const MATCH: &str = "Card.sharesCardTypeWith ValidExile Card.ExiledWithSource";
        require_fields(
            land,
            &[
                ("Mode", "LandPlayed"),
                (
                    "ValidCard",
                    "Land.sharesCardTypeWith ValidExile Card.ExiledWithSource",
                ),
                ("TriggerZones", "Battlefield"),
                ("Execute", action),
            ],
        )?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", MATCH),
                ("ValidActivatingPlayer", "Player"),
                ("TriggerZones", "Battlefield"),
                ("Execute", action),
                ("Secondary", "True"),
            ],
        )?;
        let damage = self.sub(action)?;
        let n = damage.get("NumDmg")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "TriggeredCardController"),
                ("NumDmg", n),
                ("ConditionDefined", "TriggeredCardLKICopy"),
                ("ConditionPresent", MATCH),
            ],
        )?;
        let amount = Amount::Fixed(positive_keyword_number(n)?);
        let mut entries = Vec::new();
        self.trigger(0, entry, &mut entries);
        if entries.len() != 1 {
            return None;
        }
        let (_, _, mut first) = entries.pop()?;
        let AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(m),
        } = &mut first
        else {
            return None;
        };
        if !crate::validation::links::linked_graveyard_choice(m, &m.effect) {
            return None;
        }
        m.effect = Effect::Imprint(Box::new(m.effect.clone()));
        let watch = AbilityDef::Triggered {
            when: Trigger::plays_land_or_casts_spell(),
            intervening_if: Some(Condition::SharesCardTypeWithLinkedExile),
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::DealDamage {
                    amount,
                    by: card_model::DamageBy::This,
                    to: card_model::TargetRef::Players(PlayerRef::TriggeringPlayer),
                },
            }),
        };
        Some(vec![(0, first), (1, watch)])
    }

    pub(super) fn triggers(&mut self) -> Vec<(usize, AbilityDef)> {
        if self.face.triggers.iter().any(|t| {
            t.get("ValidCard") == Some("Land.sharesCardTypeWith ValidExile Card.ExiledWithSource")
        }) {
            return self.linked_type_damage().unwrap_or_else(|| {
                self.block("trig:unpaired linked type damage");
                Vec::new()
            });
        }
        if self
            .face
            .triggers
            .first()
            .is_some_and(|r| r.get("Mode") == Some("AttackersDeclared"))
            && self.oracle_says("attack with creatures with total power")
            && self.oracle_says("for the first time each turn")
        {
            return self
                .first_power_attack()
                .map(|a| vec![(0, a)])
                .unwrap_or_else(|| {
                    self.block("trig:first attack power and combat sequence");
                    Vec::new()
                });
        }
        let mut out: Vec<(usize, &str, AbilityDef)> = Vec::new();
        let face = self.face;
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("Attacks") && r.get("IsPresent") == Some("Card.ExiledWithSource")
        }) && let Some(pair) = self.cast_linked_spells_on_attack()
        {
            return pair;
        }
        if self.records.iter().any(|(_, r)| {
            r.head() == Some(("DB", "ChoosePlayer"))
                && r.get("Choices") == Some("Player.Opponent+!IsRemembered")
                && r.get("CantChooseSubAbility").is_some()
        }) {
            return self.attack_random_new_opponent().unwrap_or_else(|| {
                self.block("ChoosePlayer:unsupported random opponent or combat tracking");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Phase") == Some("End of Turn")
                && r.get("Execute").is_some_and(|name| {
                    self.records.iter().any(|(n, rec)| {
                        n == name
                            && rec.head() == Some(("AB", "ChangeZone"))
                            && rec.get("Defined") == Some("ExiledWith")
                    })
                })
        }) {
            return self.linked_death_return().unwrap_or_else(|| {
                self.block("imprint:unsupported end-step sacrifice and group return");
                Vec::new()
            });
        }
        if self.records.iter().any(|(_, r)| {
            r.head() == Some(("DB", "CopyPermanent")) && r.get("TokenRemembered").is_some()
        }) {
            return self.linked_death_copy().unwrap_or_else(|| {
                self.block("CopyPermanent:unsupported linked token return");
                Vec::new()
            });
        }
        if face.abilities.iter().any(|r| {
            r.head() == Some(("AB", "Clone"))
                && r.get("Choices") == Some("Card.Creature+ExiledWithSource+cmcEQX")
        }) {
            return self.temporary_hand_exile().unwrap_or_else(|| {
                self.block("imprint:expected a linked temporary exile from revealed hands");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("Phase")
                && r.get("Execute").is_some_and(|name| {
                    self.records.iter().any(|(n, rec)| {
                        n == name
                            && rec.head() == Some(("DB", "ChooseCard"))
                            && rec.get("Choices") == Some("Card.ExiledWithSource")
                            && rec.get("AtRandom").is_some()
                    })
                })
        }) {
            return self.random_linked_spell().unwrap_or_else(|| {
                self.block("imprint:expected a resolution replacement and a random upkeep cast");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("Phase")
                && r.get("Execute").is_some_and(|name| {
                    self.records.iter().any(|(n, rec)| {
                        n == name
                            && rec.get("ChangeType") == Some("Card.ExiledWithSource")
                            && rec.get("AtRandom") == Some("True")
                            && rec.get("Destination") == Some("Battlefield")
                    })
                })
        }) {
            return self.random_land_entries().unwrap_or_else(|| {
                self.block("imprint:expected distinct land search and random end step");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("SpellCast")
                && r.get("ValidCard") == Some("Card.wasCastFromTheirHand")
                && r.get("Execute").is_some_and(|name| {
                    self.records.iter().any(|(n, r)| {
                        n == name
                            && r.get("Imprint") == Some("True")
                            && r.get("RememberChanged") == Some("True")
                    })
                })
        }) {
            return self.linked_spell_exchange().unwrap_or_else(|| {
                self.block("imprint:expected linked exile and another spell from exile");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("DamageDone")
                && r.get("Static") == Some("True")
                && r.get("ValidSource")
                    .is_some_and(|s| s.starts_with("Card.named"))
        }) {
            return self.named_combat_loss().unwrap_or_else(|| {
                self.block("trigger:unsupported combat damage history by name");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("DamageDoneOnce") && r.get("ValidTarget") == Some("Player.Chosen")
        }) {
            return self.paired_damage().unwrap_or_else(|| {
                self.block("entry players:expected paired damage triggers and cleanup");
                Vec::new()
            });
        }
        if face
            .triggers
            .iter()
            .any(|r| r.get("Mode") == Some("Scry") && r.get("PresentDefined") == Some("Remembered"))
        {
            return self.scry_surveil_cast().unwrap_or_else(|| {
                self.block("trigger:unsupported scry and surveil cast");
                Vec::new()
            });
        }
        if face.triggers.iter().any(|r| {
            r.get("Mode") == Some("TapsForMana")
                && r.get("ValidCard") == Some("Land.sharesNameWith Imprinted")
        }) {
            return self.linked_land_mana().unwrap_or_else(|| {
                self.block("imprint:unsupported linked land or mana trigger");
                Vec::new()
            });
        }
        if face
            .statics
            .iter()
            .any(|r| r.get("AddType") == Some("ImprintedCreatureType"))
        {
            return self.linked_creature_entry().unwrap_or_else(|| {
                self.block("imprint:unsupported creature entry or cleanup");
                Vec::new()
            });
        }
        if let Some(ability) = self.replace_prior_tokens() {
            return ability;
        }
        let link = self.reanimation();
        let delayed_land = self.delayed_land_return();
        let eminence = self.eminence_cast();
        if self.enchant == Some("Creature.inZoneGraveyard") && link.is_none() {
            self.block("enchant:incomplete graveyard reanimation link");
        }
        let activated_imprint = Self::imprinted_activated(face);
        let imprint = activated_imprint || Self::reads_imprint(face);
        let mut cleanup = [0; 2];
        let clear_last = if face.abilities.iter().any(Self::previous_play_effect) {
            self.play_cleanup()
        } else {
            None
        };
        let mut seen_added = false;
        for (line, rec) in face.triggers.iter().enumerate() {
            if clear_last == Some(line) {
                continue;
            }
            if rec.get("Mode") == Some("ManaAdded") {
                if !seen_added {
                    match self.land_mana_bonus() {
                        Some((exec, a)) => out.push((line, exec, a)),
                        None => {
                            self.block("trig:ManaAdded expected a paired chosen-color land trigger")
                        }
                    }
                    seen_added = true;
                }
                continue;
            }
            if let Some((first, second, ability)) = &delayed_land {
                if line == *second {
                    continue;
                }
                if line == *first {
                    out.push((line, rec.get("Execute").unwrap(), ability.clone()));
                    continue;
                }
            }
            if let Some((first, second, ability)) = &eminence {
                if line == *second {
                    continue;
                }
                if line == *first {
                    out.push((line, rec.get("Execute").unwrap(), ability.clone()));
                    continue;
                }
            }
            if let Some((enter, cleanup, ability)) = &link {
                if line == *cleanup {
                    continue;
                }
                if line == *enter {
                    out.push((line, rec.get("Execute").unwrap(), ability.clone()));
                    continue;
                }
            }
            if imprint && rec.get("Static") == Some("True") {
                match self.imprint_cleanup(rec) {
                    Some(source) => cleanup[usize::from(source)] += 1,
                    None => self.block("imprint:unsupported cleanup"),
                }
                continue;
            }
            self.trigger(line, rec, &mut out);
        }
        if out.iter().any(|(_, _, a)| {
            matches!(a,
            AbilityDef::Triggered{body:Body::Effect(Mode{effect:Effect::Seq(steps),..}),..}
            if matches!(steps.first(),Some(Effect::Note(first)) if matches!(first.as_ref(),
                Effect::CopyPermanent{what:CopyWhat::LinkedPerOpponent,..})))
        }) {
            // CR 607.2a. Keep both the duration and the specific
            // link. A second printed entry exile would be ambiguous.
            let mut count = 0;
            for (_, _, a) in &mut out {
                if let AbilityDef::Triggered {
                    when: Trigger::Enters(ObjFilter::This),
                    body: Body::Effect(m),
                    ..
                } = a
                    && matches!(
                        &m.effect,
                        Effect::ExileUntilSourceLeaves {
                            what: ObjRef::Target(0)
                        }
                    )
                {
                    count += 1;
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                }
            }
            if count != 1 {
                self.block("ChangeZone:attacking copies require a linked entry exile");
            }
        }
        if face.abilities.iter().any(|r| {
            r.get("ValidTgts") == Some("Creature.ExiledWithSource+cmcEQX")
                || r.get("Cost").is_some_and(|text| {
                    cost_tokens(text).contains(&"ExiledMoveToGrave<1/Creature.ExiledWithSource>")
                })
        }) {
            // CR 607.2a. Multiple activations may share a single
            // exile trigger. A different permanent's cards never match.
            let mut links = 0;
            for (_, _, a) in &mut out {
                if let AbilityDef::Triggered {
                    when: Trigger::Dies(ObjFilter::Matching(sel)),
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(m),
                } = a
                    && sel.token == Some(false)
                    && sel.types == [CardType::Creature]
                    && m.targets.is_empty()
                    && m.groups.is_empty()
                    && matches!(
                        m.effect,
                        Effect::Exile {
                            what: ObjRef::TriggeringCard
                        }
                    )
                {
                    m.effect = Effect::Imprint(Box::new(Effect::Exile {
                        what: ObjRef::EventGraveyardCard,
                    }));
                    links += 1;
                }
            }
            if links != 1 {
                self.block("ChangeZone:linked creature requires one nontoken death exile");
            }
        }
        if face.abilities.iter().any(|r| {
            r.head() == Some(("AB", "ChangeZone"))
                && r.get("ValidTgts") == Some("Card.ExiledWithSource+cmcEQX")
        }) {
            // CR 607.2a. Preserve the link as well as the duration.
            let mut count = 0;
            for (_, _, a) in &mut out {
                if let AbilityDef::Triggered {
                    when: Trigger::Enters(ObjFilter::This),
                    body: Body::Effect(m),
                    ..
                } = a
                    && crate::validation::links::temporary_player_exile(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                    count += 1;
                }
            }
            if count != 1 {
                self.block("ChangeZone:linked X target needs one temporary entry exile");
            }
        }
        if face.abilities.iter().any(|r| {
            r.get("Valid") == Some("Defined.ExiledWith")
                && r.head() == Some(("AB", "ManaReflected"))
        }) {
            // CR 607.2a. Only this permanent's printed entry
            // instruction can create the link. Require an
            // unambiguous pair and no other exiling instruction.
            if let [
                (
                    _,
                    _,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(ObjFilter::This),
                        body: Body::Effect(m),
                        intervening_if: None,
                        once_each_turn: false,
                    },
                ),
            ] = out.as_mut_slice()
                && crate::validation::links::exiled_graveyard_group(m, &m.effect)
            {
                m.effect = Effect::Imprint(Box::new(m.effect.clone()));
            } else {
                self.block("ManaReflected:expected one linked entry exile group");
            }
        }
        if face
            .abilities
            .iter()
            .any(|r| Self::return_linked_group(r) && r.get("SubAbility").is_none())
        {
            let mut count = 0;
            for (_, _, a) in &mut out {
                if let AbilityDef::Triggered {
                    when:
                        Trigger::Discards(Who::You)
                        | Trigger::DiscardsMatching {
                            who: Who::You,
                            one_or_more: false,
                            ..
                        },
                    body: Body::Effect(m),
                    intervening_if: None,
                    once_each_turn: false,
                } = a
                    && m.targets.is_empty()
                    && m.groups.is_empty()
                    && matches!(
                        m.effect,
                        Effect::Exile {
                            what: ObjRef::DiscardedCard
                        }
                    )
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                    count += 1;
                }
            }
            if count != 1 {
                self.block("ChangeZoneAll:expected a single discard exile trigger");
            }
        }
        if face.abilities.iter().any(Self::linked_token_choice) {
            for (_, _, a) in &mut out {
                if let AbilityDef::Triggered {
                    when:
                        Trigger::Discards(Who::You)
                        | Trigger::DiscardsMatching {
                            who: Who::You,
                            one_or_more: false,
                            ..
                        },
                    body:
                        Body::Effect(Mode {
                            effect: Effect::May(yes),
                            ..
                        }),
                    ..
                } = a
                    && matches!(
                        yes.as_ref(),
                        Effect::Exile {
                            what: ObjRef::DiscardedCard
                        }
                    )
                {
                    **yes = Effect::Imprint(yes.clone());
                }
            }
        }
        if activated_imprint && (cleanup != [1, 1] || !out.is_empty()) {
            self.block("imprint:expected only the two cleanup records");
        } else if !activated_imprint && imprint && (cleanup != [1, 1] || out.len() != 1) {
            self.block("imprint:expected one entry and two cleanup records");
        }
        out.into_iter().map(|(line, _, a)| (line, a)).collect()
    }
}
