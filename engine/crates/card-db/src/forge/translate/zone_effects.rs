//! D-1519. Resolve each zone instruction through the same parameter
//! reader and target chain as its surrounding effect. Separate functions
//! keep their temporary storage off the stack for recursive grants.
use super::{
    Chain, Rd, TEXT_ONLY, Tx, card_type, hidden_dest, outright_and_quoted, require_fields, shape,
};
use card_model::{
    AbilityDef, ActivationZone, Amount, CardDest, CardType, CardZone, Cmp, Condition, Effect,
    ObjRef, PlayerRef, Selector, Take, TargetFilter, Who,
};

impl<'a> Tx<'a> {
    /// D-2181. One declared group supplies both the total and the return.
    pub(super) fn graveyard_target_damage(
        &mut self,
        first: &'a super::Record,
    ) -> Option<card_model::Mode> {
        use card_model::{DamageBy, Mode, TargetGroup, TargetRef, VariableTargets};
        let valid = first.get("ValidTgts")?;
        let max = first.get("TargetMax")?;
        let damage = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseCard"),
                ("TgtZone", "Graveyard"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("ValidTgts", valid),
                ("SubAbility", damage),
            ],
        )?;
        if self.svar(max)?.strip_prefix("Count$ValidGraveyard ") != Some(valid) {
            return None;
        }
        let mut types = Vec::new();
        for kind in valid.split(',') {
            let ty = match kind {
                "Creature" => CardType::Creature,
                "Planeswalker" => CardType::Planeswalker,
                _ => return None,
            };
            if types.contains(&ty) {
                return None;
            }
            types.push(ty);
        }
        let hit = self.sub(damage)?;
        let count = hit.get("NumDmg")?;
        let put = hit.get("SubAbility")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("Defined", "You"),
                ("NumDmg", count),
                ("SubAbility", put),
            ],
        )?;
        if self.svar(count)? != "Targeted$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(put)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("GainControl", "True"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::CardInGraveyard {
                cards: Selector {
                    types,
                    ..Selector::default()
                },
                whose: Who::Any,
            }],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                division: None,
                one_graveyard: false,
                variable: Some(VariableTargets::AnyNumber),
            }],
            effect: Effect::Seq(vec![
                Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::You),
                    by: DamageBy::This,
                    amount: Amount::TargetManaTotal,
                },
                Effect::EachTarget(Box::new(Effect::PutInto {
                    what: ObjRef::Target(0),
                    to: CardDest::Battlefield { tapped: false },
                    controller: Some(PlayerRef::You),
                    below: 0,
                    shuffle: false,
                    transformed: false,
                    entering: Vec::new(),
                    counters: Vec::new(),
                })),
            ]),
        })
    }

    /// D-1548. Two separate effects on the land and the cost
    /// card. The static trigger marks the end of the grant.
    pub(super) fn hand_land_mana(&mut self, first: &'a super::Record) -> Option<AbilityDef> {
        if self.granting != 0 {
            return None;
        }
        let cost = first.get("Cost")?;
        let price = super::mana_cost(cost.strip_suffix(" ExileFromHand<1/CARDNAME>")?).ok()??;
        if price.has_x() || price.symbols.is_empty() {
            return None;
        }
        let pair = first.get("StaticAbilities")?;
        let (grant, allow) = pair.split_once(',')?;
        let when = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", cost),
                ("ActivationZone", "Hand"),
                ("ValidTgts", "Land"),
                ("RememberObjects", "Targeted & Self"),
                ("StaticAbilities", pair),
                ("Triggers", when),
                ("ImprintCards", "Self"),
                ("Duration", "Permanent"),
                ("ForgetOnMoved", "Exile"),
            ],
        )?;
        let grant = self.sub(grant)?;
        let mana = grant.get("AddAbility")?;
        require_fields(
            grant,
            &[
                ("Mode", "Continuous"),
                ("AffectedZone", "Battlefield"),
                ("Affected", "Card.IsRemembered+!IsImprinted"),
                ("AddAbility", mana),
            ],
        )?;
        require_fields(
            self.sub(mana)?,
            &[
                ("AB", "Mana"),
                ("Cost", "T"),
                ("Produced", "C"),
                ("Amount", "2"),
            ],
        )?;
        require_fields(
            self.sub(allow)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsImprinted+IsRemembered"),
                ("AffectedZone", "Exile"),
                ("Secondary", "True"),
            ],
        )?;
        let when = self.sub(when)?;
        let end = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("Mode", "SpellCast"),
                (
                    "ValidCard",
                    "Card.IsImprinted+IsRemembered+wasCastFromExile",
                ),
                ("Execute", end),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        let ids = self.give(vec![
            card_model::land_mana_pair(),
            card_model::exiled_owner_cast(),
        ]);
        Some(card_model::exile_hand_land_mana(price, ids[0], ids[1]))
    }
    /// D-1549. Recognize each occurrence of "target" separately.
    /// Only the spells actually cast will supply the later copies.
    pub(super) fn graveyard_pair(&mut self, first: &'a super::Record) -> Option<card_model::Mode> {
        let next = first.get("SubAbility")?;
        let sorcery = self.sub(next)?;
        let cast = sorcery.get("SubAbility")?;
        for (step, root, cards, link) in [
            (first, "SP", "Instant.YouOwn+cmcLEX", next),
            (sorcery, "DB", "Sorcery.YouOwn+cmcLEX", cast),
        ] {
            require_fields(
                step,
                &[
                    (root, "Pump"),
                    ("ValidTgts", cards),
                    ("TgtZone", "Graveyard"),
                    ("TargetMin", "0"),
                    ("TargetMax", "1"),
                    ("RememberObjects", "Targeted"),
                    ("SubAbility", link),
                ],
            )?;
        }
        let play = self.sub(cast)?;
        let copy = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered"),
                ("ValidZone", "Graveyard"),
                ("ValidSA", "Spell"),
                ("Controller", "You"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("Amount", "All"),
                ("SubAbility", copy),
                ("ReplaceGraveyard", "Exile"),
            ],
        )?;
        let make = self.sub(copy)?;
        let clear = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "CopySpellAbility"),
                ("Amount", "2"),
                ("Defined", "ValidStack Spell.IsRemembered"),
                ("MayChooseTarget", "True"),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", "GE10"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar("X") != Some("Count$xPaid") {
            return None;
        }
        let id = self.give(vec![AbilityDef::Replacement {
            replaces: card_model::Replaces::RememberedSpellToGraveyard,
            with: card_model::ReplaceWith::Exile,
        }])[0];
        Some(card_model::Mode::graveyard_pair(id))
    }

    /// D-1538. One simultaneous exile from several libraries.
    pub(super) fn corrupted_private_exile(
        &mut self,
        first: &'a super::Record,
    ) -> Option<card_model::Mode> {
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("Defined", "Opponent.IsCorrupted"),
                ("DestinationZone", "Exile"),
                ("ExileFaceDown", "True"),
                ("WithMayLook", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let rule = self.private_play_rule(grant, super::PrivateGrant::Dig)?;
        if rule
            != (card_model::ExilePlay {
                spend: card_model::ExileSpend::AnyColor,
                ..Default::default()
            })
        {
            return None;
        }
        Some(card_model::Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::ExileCorruptedTops,
        })
    }

    /// Inspect the referenced effect without marking any unhandled
    /// SVar as consumed by the general ChangeZone reader.
    pub(super) fn has_mana_conversion(&self, first: &super::Record) -> bool {
        let lookup = |name: &str| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        first
            .get("SubAbility")
            .and_then(lookup)
            .and_then(|r| r.get("StaticAbilities"))
            .is_some_and(|names| {
                names
                    .split(',')
                    .any(|n| lookup(n).is_some_and(|r| r.get("Mode") == Some("ManaConvert")))
            })
    }

    /// D-1535. Both static abilities follow the same card and use
    /// the casting permission awarded to the resolving player.
    pub(super) fn exile_with_conversion(
        &mut self,
        first: &'a super::Record,
    ) -> Option<card_model::Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", "Permanent.nonLand"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let names = grant.get("StaticAbilities")?;
        let (play, convert) = names.split_once(',')?;
        let end = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", names),
                ("Duration", "Permanent"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(convert)?,
            &[
                ("Mode", "ManaConvert"),
                ("ValidPlayer", "You"),
                ("ValidCard", "Card.IsRemembered"),
                ("ValidSA", "Spell.MayPlaySource"),
                ("ManaConversion", "C->AnyColor"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let target = self.permanent_selector("Permanent.nonLand")?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: card_model::PlayerRule::PlayThose {
                zone: card_model::PlayZone::Exile,
                or_exile: false,
                cards: vec![Selector {
                    not_types: vec![CardType::Land],
                    ..Default::default()
                }],
                any_type: false,
                any_color: false,
                colorless_as_color: true,
            },
        });
        Some(card_model::Mode {
            targets: vec![TargetFilter::Permanent(vec![target])],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })),
                Effect::Lasting {
                    abilities: vec![index],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    // D-1547. The return tracks just the new objects. Damage
    // prevention lasts independently of this end-step trigger.
    pub(super) fn group_return_and_prevent(
        &mut self,
        first: &'a super::Record,
    ) -> Option<card_model::Mode> {
        use card_model::{
            DamageTo, Mode, ReplaceWith, Replaces, TargetGroup, TriggerStep, VariableTargets,
        };
        let next = first.get("SubAbility")?;
        let max = first.get("TargetMax")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("SubAbility", next),
                ("RememberChanged", "True"),
            ],
        )?;
        if self.svar(max)? != "Count$Valid Creature" {
            return None;
        }
        let delayed = self.sub(next)?;
        let enter = delayed.get("Execute")?;
        let clear = delayed.get("SubAbility")?;
        require_fields(
            delayed,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", enter),
                ("RememberObjects", "RememberedLKI"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(enter)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
                ("Defined", "DelayTriggerRememberedLKI"),
            ],
        )?;
        let clean = self.sub(clear)?;
        let prevent = clean.get("SubAbility")?;
        require_fields(
            clean,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", prevent),
            ],
        )?;
        let prevent = self.sub(prevent)?;
        let rule = prevent.get("ReplacementEffects")?;
        let end = prevent.get("SubAbility")?;
        require_fields(
            prevent,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", rule),
                ("Duration", "UntilYourNextTurn"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Event", "DamageDone"),
                ("Prevent", "True"),
                ("ActiveZones", "Command"),
                ("ValidTarget", "You"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
            ],
        )?;
        let back = Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: true },
            shuffle: false,
            controller: None,
            counters: Vec::new(),
            transformed: false,
            entering: Vec::new(),
            below: 0,
        };
        let later = self.next_step_for(TriggerStep::EndStep, Who::Any, ObjRef::Noted, false, back);
        let abilities = self.give(vec![AbilityDef::Replacement {
            replaces: Replaces::Damage {
                by: None,
                by_zone: None,
                to: DamageTo::Player(Who::You),
                combat: None,
                untapped: false,
                unblocked: false,
                delirium: false,
                your_turn: None,
            },
            with: ReplaceWith::Prevent,
        }]);
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(VariableTargets::AnyNumber),
            }],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })))),
                later,
                Effect::Lasting {
                    abilities,
                    about: None,
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: true,
                    until_your_next_end_step: false,
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            ]),
        })
    }

    /// D-2301. Defined names a whole public group. All filters must
    /// agree on whose graveyard and which move this turn qualifies.
    fn return_arrivals(&mut self, rd: &Rd<'a>, valid: &str, dest: &str) -> Option<Effect> {
        let test = valid.split(',').next()?.split_once('.')?.1;
        let (scope, arrival) = test.split_once('+').unwrap_or(("", test));
        let whose = match scope {
            "YouOwn" | "YouCtrl" => PlayerRef::You,
            "" => PlayerRef::Each,
            _ => return None,
        };
        if !matches!(
            arrival,
            "ThisTurnEntered" | "ThisTurnEnteredFrom_Battlefield"
        ) {
            return None;
        }
        for part in valid.split(',') {
            let (kind, test) = part.split_once('.')?;
            let (owner, entered) = test.split_once('+').unwrap_or(("", test));
            if (owner, entered) != (scope, arrival)
                || !(kind == "Permanent"
                    || (kind == "Card" && dest == "Hand")
                    || card_type(kind)
                        .is_some_and(|t| card_model::KeepByType::PERMANENT_TYPES.contains(&t)))
            {
                return None;
            }
        }
        let (to, controller) = match (dest, rd.get("Tapped"), rd.get("GainControl")) {
            ("Hand", None, None) if whose == PlayerRef::You => (CardDest::Hand, None),
            ("Battlefield", tapped @ (None | Some("True")), gain @ (None | Some("True")))
                if gain.is_some()
                    || whose == PlayerRef::You
                    || self.oracle_says("each player returns")
                    || self.oracle_says("owners' control") =>
            {
                (
                    CardDest::Battlefield {
                        tapped: tapped.is_some(),
                    },
                    gain.map(|_| PlayerRef::You),
                )
            }
            _ => return None,
        };
        rd.get("Defined");
        Some(Effect::MoveAll {
            from: CardZone::Graveyard,
            whose,
            cards: self.card_alts(valid, true)?,
            to,
            controller,
            shuffle: false,
            random_bottom: false,
            stat: None,
        })
    }

    pub(super) fn change_zone(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
        copy_next: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        let dest = rd.get("Destination");
        if triggered
            && root
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("Defined") == Some("Self & ExiledWith")
            && dest == Some("Hand")
            && rec.get("Origin") == Some("Battlefield,Exile")
            && kind == "DB"
        {
            rd.get("Defined");
            rd.get("Origin");
            return Some(Effect::ReturnWithLinkedCards);
        }
        // CR 400.7e, 603.6c. The trigger supplies the exact
        // new object in its first destination. Never broaden an
        // explicit single-zone instruction to both destinations.
        let departure = triggered
            && self.trig.died_or_exiled
            && rd.rec.get("Defined") == Some("TriggeredNewCardLKICopy")
            && matches!(
                rd.rec.get("Origin"),
                None | Some("Graveyard,Exile" | "Exile,Graveyard")
            )
            && rd.rec.get("ValidTgts").is_none()
            && (matches!(dest, Some("Battlefield" | "Library"))
                || (dest == Some("Hand")
                    && rd.rec.get("Origin").is_some()
                    && self.trig.it_is_this));
        let origin = match rd.get("Origin") {
            _ if departure => "Graveyard,Exile",
            // D-2276. A self-death trigger already supplies the exact
            // graveyard object even when the shuffle omits its origin.
            None if triggered
                && root
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0
                && self.permanent()
                && self.trig.died_self
                && dest == Some("Library")
                && rd.rec.get("Defined") == Some("TriggeredNewCardLKICopy")
                && rd.rec.get("Shuffle") == Some("True")
                && rd.rec.get("ValidTgts").is_none()
                && rd.rec.get("LibraryPosition").is_none() =>
            {
                "Graveyard"
            }
            // D-1739. The death supplies the exact origin of
            // the card even if the move didn't repeat it.
            None if triggered
                && root
                && self.trig.died
                && self.trig.host_left
                && require_fields(
                    rd.rec,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "TriggeredNewCardLKICopy"),
                        ("Destination", "Battlefield"),
                        ("GainControl", "True"),
                    ],
                )
                .is_some() =>
            {
                "Graveyard"
            }
            Some(o) => o,
            None => "Battlefield",
        };
        // Another player's hand or library with someone else choosing ("you choose a
        // card from it", "search target opponent's library"): the engine's choices
        // out of a hidden zone are the zone owner's own.
        if matches!(origin, "Hand" | "Library")
            && matches!(
                rd.rec.get("ValidTgts"),
                Some("Opponent" | "Player" | "Player.Opponent")
            )
        {
            self.block(format!(
                "ChangeZone:{origin} of another player, chosen by someone else"
            ));
            return None;
        }
        if origin == "Graveyard"
            && let Some(dest @ ("Hand" | "Battlefield")) = dest
            && rec.get("ValidTgts").is_none()
            && let Some(valid) = rec
                .get("Defined")
                .and_then(|d| d.strip_prefix("ValidGraveyard "))
            && valid.contains("ThisTurnEntered")
        {
            let effect = self.return_arrivals(rd, valid, dest);
            if effect.is_none() {
                self.block("ChangeZone:unsupported graveyard return group");
            }
            return effect;
        }
        // D-1359. "Put it onto the battlefield" refers to this
        // one arrival, and instructs the trigger controller.
        let arrival = triggered
            && root
            && self.trig.graveyard_permanent
            && origin == "Graveyard"
            && dest == Some("Battlefield")
            && rd.rec.get("Defined") == Some("TriggeredCard")
            && rd.rec.get("ValidTgts").is_none();
        // "Return it to its owner's hand", in an ability triggered by a permanent
        // dying: the card it became in the graveyard.
        let that_card = arrival
            || triggered
                && root
                && self.trig.graveyard_card
                && origin == "Graveyard"
                && dest == Some("Hand")
                && rd.rec.get("ValidTgts").is_none()
                && matches!(
                    rd.rec.get("Defined"),
                    Some("TriggeredCard" | "TriggeredCardLKICopy")
                )
            || departure
            || origin == "Graveyard"
                && triggered
                && rd.rec.get("ValidTgts").is_none()
                && match rd.rec.get("Defined") {
                    // CR 400.7e, 603.10a. This sacrifice event
                    // retains the card in its actual destination.
                    Some("TriggeredCard")
                        if self.trig.sacrificed
                            && root
                            && dest == Some("Battlefield")
                            && rd.rec.get("GainControl") == Some("True") =>
                    {
                        true
                    }
                    Some("TriggeredNewCardLKICopy" | "TriggeredCard" | "TriggeredCardLKICopy") => {
                        self.trig.died
                    }
                    // The event identifies the graveyard card directly,
                    // even though this ability watched the battlefield ID.
                    Some("DelayTriggerRemembered")
                        if self.in_delayed && chain.noted_at == Some("Battlefield") =>
                    {
                        self.trig.died
                    }
                    None | Some("Self") => self.trig.died_self,
                    _ => false,
                };
        if that_card {
            rd.get("Defined");
        }
        // CR 400.7f (2026-11-06): the Aura has a separate link
        // to its own graveyard object when its host leaves.
        let aura = triggered
            && self.trig.host_left
            && self.enchant.is_some()
            && origin == "Graveyard"
            && matches!(dest, Some("Hand" | "Battlefield"))
            && rd.rec.get("ValidTgts").is_none()
            && matches!(rd.rec.get("Defined"), Some("Self" | "Self.YouOwn"));
        // `Mandatory$` on an effect with targets: the target is chosen if it can be
        // (what a target is anyway); nothing is chosen from a hidden zone here.
        if rd.rec.get("ValidTgts").is_some() || rd.rec.get("Defined").is_some() {
            rd.get("Mandatory");
        }
        let optional = rd.get("Optional").is_some();
        // "... target creature card from your graveyard" written as the cards of
        // whoever controlled the triggering card: when that card is the ability's own
        // source, it is the ability's controller (CR 603.3a, 109.4): "your" graveyard.
        // `TgtZone$`: where the targets are looked for. Where it names the zone the
        // cards come from (`Origin$`), it says what the compiler already assumes.
        if rd.rec.get("TgtZone") == Some(origin) {
            rd.get("TgtZone");
        }
        let own_graveyard = origin == "Graveyard"
            && triggered
            && self.trig.it_is_this
            && rd.rec.get("TargetsWithDefinedController") == Some("TriggeredCardController");
        if own_graveyard {
            rd.get("TargetsWithDefinedController");
        }
        let first_slot = chain.targets.len();
        // D-2463. A single target in three public zones. Bind
        // only the chosen object, then reuse the owner choice below.
        let three_zones = origin == "Battlefield,Stack,Graveyard";
        if three_zones
            && (!root
                || triggered
                || kind != "SP"
                || !chain.targets.is_empty()
                || require_fields(
                    rec,
                    &[
                        ("SP", "ChangeZone"),
                        ("Origin", origin),
                        ("TgtZone", origin),
                        (
                            "ValidTgts",
                            "Card.inZoneStack,Permanent.nonLand,Card.inZoneGraveyard",
                        ),
                        ("Destination", "Library"),
                        ("AlternativeDecider", "TargetedOwner"),
                        ("DestinationAlternative", "Library"),
                        ("LibraryPositionAlternative", "-1"),
                    ],
                )
                .is_none())
        {
            self.block("ChangeZone:unsupported three-zone library choice");
            return None;
        }
        let stack_move = matches!(origin, "Stack" | "Battlefield,Stack" | "Stack,Battlefield")
            && (matches!(dest, Some("Hand" | "Library"))
                || (origin == "Stack" && dest == Some("Exile")));
        let linked = kind == "AB"
            && !triggered
            && !self.in_effect
            && self.granting == 0
            && self.from_zone == ActivationZone::Battlefield
            && self.permanent()
            && origin == "Exile"
            && dest == Some("Battlefield")
            && rd.rec.get("TgtZone") == Some("Exile")
            && rd.rec.get("ValidTgts") == Some("Creature.ExiledWithSource")
            && chain.targets.is_empty()
            && rd.rec.get("TargetMin").unwrap_or("1") == "1"
            && rd.rec.get("TargetMax").unwrap_or("1") == "1"
            && rd.rec.get("SubAbility").is_none()
            && rd.rec.get("Defined").is_none()
            && self.face.replacements.iter().any(|r| {
                r.get("Origin") == Some("Battlefield") && r.get("Destination") == Some("Graveyard")
            });
        // CR 406.3. Exile is shared. Use the same target filter
        // for spells and triggers, including at resolution.
        let face_up = root
            && chain.targets.is_empty()
            && origin == "Exile"
            && (dest == Some("Graveyard")
                || (dest == Some("Library")
                    && rec.get("Shuffle") == Some("True")
                    && rec.get("LibraryPosition").is_none()))
            && rec.get("ValidTgts") == Some("Card.faceUp")
            && rec.get("TargetMin").unwrap_or("1") == "1"
            && rec.get("TargetMax").unwrap_or("1") == "1"
            && rec.get("Defined").is_none();
        // CR 601.2c. These are alternatives for the same target.
        let grave_or_flashback = root
            && kind == "SP"
            && !triggered
            && !optional
            && chain.targets.is_empty()
            && origin == "Graveyard,Exile"
            && dest == Some("Hand")
            && rec.get("ValidTgts")
                == Some(
                    "Instant.inZoneGraveyard+YouCtrl,Sorcery.inZoneGraveyard+YouCtrl,Card.withFlashback+inZoneExile+YouCtrl",
                )
            && rec.get("TargetMin").unwrap_or("1") == "1"
            && rec.get("TargetMax").unwrap_or("1") == "1"
            && rec.get("Defined").is_none();
        let picked = if three_zones {
            rd.get("ValidTgts");
            chain
                .targets
                .push(TargetFilter::SpellNonlandPermanentOrGraveyardCard);
            Some(0)
        } else if face_up || grave_or_flashback {
            rd.get("ValidTgts");
            rd.get("TargetMin");
            rd.get("TargetMax");
            chain.targets.push(if grave_or_flashback {
                TargetFilter::GraveyardSpellOrExiledFlashback
            } else {
                TargetFilter::FaceUpExiledCard
            });
            Some(0)
        } else if linked {
            rd.get("ValidTgts");
            rd.get("TargetMin");
            rd.get("TargetMax");
            chain.targets.push(TargetFilter::LinkedExiledCreature);
            Some(0)
        } else if stack_move && rd.rec.get("ValidTgts").is_some() {
            Some(self.stack_move_target(rd, chain, origin != "Stack")?)
        } else if root
            && kind == "AB"
            && !triggered
            && self.has_x_cost
            && chain.targets.is_empty()
            && origin == "Graveyard"
            && matches!(dest, Some("Battlefield" | "Exile"))
            && rd.rec.get("ValidTgts").is_some_and(|t| {
                t.strip_suffix(".YouOwn+cmcEQX")
                    .or_else(|| t.strip_suffix(".YouOwn+nonLegendary+cmcEQX"))
                    .is_some_and(|kind| {
                        kind == "Saga"
                            || card_type(kind).is_some_and(|t| {
                                !matches!(
                                    t,
                                    CardType::Instant | CardType::Sorcery | CardType::Kindred
                                )
                            })
                    })
                    || (dest == Some("Exile") && t == "Creature.cmcEQX")
            })
            && rd.rec.get("TargetMin").unwrap_or("1") == "1"
            && rd.rec.get("TargetMax").unwrap_or("1") == "1"
            && self.svar("X") == Some("Count$xPaid")
        {
            // D-641, D-1241. Announce only targetable, affordable X.
            // The card changing zones is remembered by the chain.
            Some(self.resolving_filter(|tx| tx.target(rd, chain, true))?)
        } else {
            self.target(rd, chain, origin == "Graveyard")
        };
        // D-988. Use the owner in the graveyard before the
        // moving card can enter under new control.
        if origin == "Graveyard"
            && triggered
            && picked.is_some()
            && !self.in_delayed
            && !self.in_effect
            && matches!(dest, Some("Battlefield" | "Exile"))
            && let Some(name @ ("TriggeredTarget" | "TriggeredDefendingPlayer")) =
                rd.rec.get("TargetsWithDefinedController")
            && self.trig.is_player(name)
        {
            for t in &mut chain.targets[first_slot..] {
                let TargetFilter::CardInGraveyard {
                    cards,
                    whose: Who::Any,
                } = t
                else {
                    self.block("target:conflicting graveyard owner");
                    return None;
                };
                if cards.mana_value_test.is_some() {
                    self.block("target:unsupported event graveyard mana limit");
                    return None;
                }
                *t = TargetFilter::EventPlayersGraveyard {
                    cards: std::mem::take(cards),
                    defender: name == "TriggeredDefendingPlayer",
                };
            }
            rd.get("TargetsWithDefinedController");
        }
        // D-1651, D-2284. You perform the exile. The target filter
        // binds the graveyard independently of the acting player.
        if copy_next
            && origin == "Graveyard"
            && rec.get("DefinedPlayer") == Some("You")
            && rec.get("ChangeNum") == Some("1")
            && matches!(
                &chain.targets[first_slot..],
                [TargetFilter::CardInGraveyard {
                    whose: Who::You,
                    ..
                }] | [TargetFilter::EventPlayersGraveyard { defender: true, .. }]
            )
        {
            rd.get("DefinedPlayer");
            rd.get("ChangeNum");
        }
        // CR 109.4, 115.3. In a graveyard the script's common
        // controller filter groups the cards by their owners.
        if origin == "Graveyard"
            && dest == Some("Exile")
            && rd.rec.get("TargetsWithSameController").is_some()
        {
            if rd.get("TargetsWithSameController") != Some("True")
                || !matches!(
                    chain.targets.get(first_slot),
                    Some(TargetFilter::CardInGraveyard { .. })
                )
                || !chain.groups.last().is_some_and(|g| {
                    usize::from(g.first) == first_slot
                        && g.count >= 2
                        && g.variable.is_none()
                        && g.pair.is_none()
                })
            {
                self.block("ChangeZone:expected a single graveyard target group");
                return None;
            }
            chain.groups.last_mut()?.one_graveyard = true;
        }
        if own_graveyard && picked.is_some() {
            for t in &mut chain.targets[first_slot..] {
                match t {
                    TargetFilter::CardInGraveyard { whose, .. }
                        if matches!(whose, Who::Any | Who::You) =>
                    {
                        *whose = Who::You
                    }
                    _ => {
                        self.block("param:ChangeZone.TargetsWithDefinedController");
                        return None;
                    }
                }
            }
        }
        let what = match picked {
            _ if that_card => ObjRef::TriggeringCard,
            // CR 603.6. This individual arrival identifies the
            // graveyard object directly, not the former library card.
            None if triggered
                && root
                && self.trig.library_arrival
                && origin == "Graveyard"
                && dest == Some("Exile")
                && rd.rec.get("ValidTgts").is_none()
                && matches!(
                    rd.rec.get("Defined"),
                    Some("TriggeredCard" | "TriggeredCardLKICopy")
                ) =>
            {
                rd.get("Defined");
                ObjRef::EventGraveyardCard
            }
            // D-1094. The activation must discard just itself,
            // checked on the complete ability after lowering.
            None if !triggered
                && !self.in_spell
                && !self.in_effect
                && self.from_zone == ActivationZone::Hand
                && origin == "Graveyard"
                && dest == Some("Library")
                && rd.rec.get("Shuffle") == Some("True")
                && rd.rec.get("ValidTgts").is_none()
                && rd.rec.get("Defined") == Some("DiscardedCards") =>
            {
                rd.get("Defined");
                ObjRef::DiscardedCard
            }
            None if triggered
                && self.trig.discarded
                && (self.trig.player_is_you || rd.rec.get("WithCountersType").is_some())
                && origin == "Graveyard"
                && dest == Some("Exile")
                && rd.rec.get("Defined") == Some("TriggeredCard")
                && rd.rec.get("ValidTgts").is_none()
                && chain.effects.is_empty() =>
            {
                rd.get("Defined");
                ObjRef::DiscardedCard
            }
            None if origin == "Stack"
                && dest == Some("Hand")
                && rd.rec.get("Defined") == Some("TriggeredSpellAbility")
                && self.in_trigger
                && self.trig.spell =>
            {
                rd.get("Defined");
                ObjRef::Triggering
            }
            None if origin == "Stack"
                && dest == Some("Hand")
                && rd.rec.get("Defined") == Some("Targeted")
                && matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Spell | TargetFilter::SpellMatching(_)]
                )
                && matches!(
                    chain.effects.last(),
                    Some(Effect::CopySpell {
                        what: ObjRef::Target(0),
                        ..
                    })
                ) =>
            {
                rd.get("Defined");
                chain.refers_to_targets.set(true);
                ObjRef::Target(0)
            }
            None if aura => ObjRef::DepartedAura {
                owned: rd.get("Defined") == Some("Self.YouOwn"),
            },
            Some(slot) => ObjRef::Target(slot),
            // A permanent named some other way: "return this to its owner's hand"
            // (the card itself is Forge's default).
            None if origin == "Battlefield" => self.object(rd, chain, triggered)?,
            // D-461. The hand or graveyard source must still be the
            // same object when the instruction resolves (CR 400.7).
            None if origin == "Hand"
                && dest == Some("Battlefield")
                && self.from_zone == ActivationZone::Hand
                && !triggered
                && chain.effects.is_empty()
                && rd.get("Defined") == Some("Self")
                && rd.rec.get("ValidTgts").is_none()
                && !self
                    .face
                    .types
                    .iter()
                    .any(|t| matches!(t.as_str(), "Instant" | "Sorcery" | "Aura")) =>
            {
                ObjRef::ThisCard
            }
            None if origin == "Graveyard"
                && self.from_zone == ActivationZone::Graveyard
                && chain.effects.is_empty()
                && matches!(rd.get("Defined"), None | Some("Self")) =>
            {
                ObjRef::ThisCard
            }
            // CR 608.2h. Two alternative destinations for one
            // graveyard target. Validate the whole pair after both
            // conditions have been compiled (D-141).
            None if origin == "Graveyard"
                && dest == Some("Battlefield")
                && matches!(&chain.targets[..], [TargetFilter::CardInGraveyard { .. }])
                && chain.target_moved == Some((0, "Hidden"))
                && chain.effects.len() == 1
                && rd.rec.get("SubAbility").is_none()
                && rd.rec.get("ConditionCheckSVar").is_some()
                && rd.rec.get("Defined") == Some("Targeted") =>
            {
                rd.get("Defined");
                chain.return_choice = true;
                ObjRef::Target(0)
            }
            // "Return those cards …" (D-069).
            None if self.memory
                && !self.in_effect
                && rd.rec.get("Defined").is_some_and(|d| self.is_remembered(d)) =>
            {
                self.object(rd, chain, triggered)?
            }
            None => {
                // Named by what it moves, from where to where: the forms differ
                // ("this card" from a graveyard by a trigger, a card defined by an
                // event, the commander from the command zone…).
                self.block(format!(
                    "ChangeZone:no-target {origin}->{} {}",
                    dest.unwrap_or("?"),
                    match (rd.rec.get("Defined"), rd.rec.get("ChangeType")) {
                        (Some(d), _) => format!("Defined {}", shape(d)),
                        (None, Some(t)) => format!("ChangeType {}", shape(t)),
                        (None, None) => "this card".to_string(),
                    }
                ));
                return None;
            }
        };
        // "… under your control" (Forge's `GainControl$ True`).
        let controller = match rd.get("GainControl") {
            None if arrival => Some(PlayerRef::You),
            None => None,
            Some("True") if dest == Some("Battlefield") => Some(PlayerRef::You),
            Some("TriggeredCardController") if aura && dest == Some("Battlefield") => {
                Some(PlayerRef::TriggeringController)
            }
            Some(_) => {
                self.block("param:ChangeZone.GainControl");
                return None;
            }
        };
        // "... with a +1/+1 counter on it": it enters with them (CR 122.6, 614.1c) —
        // Forge's `WithCountersType$` (a literal number of each kind).
        // D-1038, D-965, D-1244. Identify the graveyard
        // object by its trigger event or by targeting it
        // directly. Carry its marker on the move to exile.
        let grave_to_exile = origin == "Graveyard"
            && dest == Some("Exile")
            && ((what == ObjRef::TriggeringCard
                && self.trig.died
                && rd.rec.get("Defined") == Some("TriggeredNewCardLKICopy"))
                // CR 603.6. A single library-to-graveyard arrival
                // already identifies the exact new graveyard object.
                || (what == ObjRef::EventGraveyardCard && self.trig.library_arrival && root)
                || (what == ObjRef::DiscardedCard && root)
                || matches!(what, ObjRef::Target(i)
                if picked == Some(i) && matches!(
                    chain.targets[i as usize], TargetFilter::CardInGraveyard { .. }
                )));
        let counters =
            self.move_with_counters(rd, dest == Some("Battlefield") || grave_to_exile)?;
        // "... transformed": a double-faced card enters with its back face up
        // (CR 712.11a); one that isn't stays where it is (the engine's move).
        let transformed = match rd.get("Transformed") {
            None => false,
            Some("True") if dest == Some("Battlefield") => true,
            Some(_) => {
                self.block("param:ChangeZone.Transformed");
                return None;
            }
        };
        // `ChangeNum$ 1` says nothing about one target.
        if rd.rec.get("ChangeNum").is_some()
            && (rd.get("ChangeNum") != Some("1")
                || !matches!(what, ObjRef::Target(_) | ObjRef::TriggeringCard))
        {
            self.block("param:ChangeZone.ChangeNum");
            return None;
        }
        let noted = match what {
            ObjRef::Noted => {
                Some(self.move_noted(rd, chain, dest, controller, counters.clone(), transformed)?)
            }
            _ => None,
        };
        if matches!(what, ObjRef::Target(_)) {
            let to = match dest {
                Some("Battlefield") => "Battlefield",
                Some("Graveyard") => "Graveyard",
                Some("Exile") => "Exile",
                _ => "Hidden",
            };
            chain.target_moved = Some((chain.effects.len(), to));
        }
        // CR 610.3. A permanent target, or the actual creature in
        // the combat event. In particular, a player, a spell and
        // the source itself named by Defined$ aren't supported.
        let temporary = match what {
            ObjRef::Target(i) if picked == Some(i) => matches!(
                chain.targets[i as usize],
                TargetFilter::Permanent(_)
                    | TargetFilter::Creature
                    | TargetFilter::DefendersCreatureWithLesserPower
            ),
            ObjRef::Triggering => {
                matches!(self.trig.it, ["TriggeredAttacker"] | ["TriggeredBlocker"])
            }
            _ => false,
        };
        let moved = if let Some(noted) = noted {
            noted
        } else {
            match (origin, dest) {
                // Hidden zones, linked return abilities and compound
                // durations still block via unconsumed parameters.
                ("Battlefield", Some("Exile"))
                    if rd.rec.get("Duration") == Some("UntilHostLeavesPlay")
                        && !self.in_spell
                        && !self.in_effect
                        && self.permanent()
                        && self.from_zone == ActivationZone::Battlefield
                        && (triggered || kind == "AB")
                        && !(self.trig.left && self.trig.it_is_this)
                        && temporary =>
                {
                    rd.get("Duration");
                    Effect::ExileUntilSourceLeaves { what }
                }
                ("Stack",Some("Exile")) if picked.is_some() => Effect::Exile {what},
                ("Graveyard", Some("Exile")) if grave_to_exile && !counters.is_empty() => {
                    Effect::PutInto { what, to: CardDest::Exile, shuffle:false, controller:None, counters,
                        transformed:false, below:0, entering:Vec::new() }
                }
                ("Battlefield" | "Graveyard", Some("Exile")) => Effect::Exile { what },
                // D-661. The land is the triggering object, never
                // a second target. Check its type on resolution.
                ("Graveyard", Some("Hand")) if triggered && root
                    && self.trig.entered && !self.trig.it_is_this
                    && what==ObjRef::Target(0)
                    && rd.rec.get("DestinationAlternative")==Some("Battlefield")
                    && rd.rec.get("DestAltSVar")==Some("TriggeredCard$Valid Plains")
                    && rd.rec.get("ValidTgts")==Some("Permanent.YouOwn+nonLand") => {
                    rd.get("DestinationAlternative");
                    rd.get("DestAltSVar");
                    let hand=Effect::ReturnToHand{what};
                    Effect::IfElse{
                        test:Condition::Compare{
                            amount:Amount::TriggeringMatches{
                                matches:vec![self.selector("Plains")?],
                                departed:false
                            },cmp:Cmp::AtLeast,n:1,
                        },
                        then:Box::new(Effect::ChooseOne{
                            who:PlayerRef::You,
                            options:vec![hand.clone(),Effect::ReturnToBattlefield{what}],
                        }),
                        otherwise:Box::new(hand),
                    }
                }
                ("Graveyard,Exile", Some("Hand")) if departure || grave_or_flashback => Effect::ReturnToHand { what },
                ("Battlefield" | "Graveyard" | "Stack" | "Battlefield,Stack" | "Stack,Battlefield", Some("Hand")) => {
                    Effect::ReturnToHand { what }
                }
                ("Graveyard", Some("Battlefield"))
                    // D-128: a graveyard activation moving its own card
                    // is untargeted. Use the general PutInto instruction.
                    if what != ObjRef::ThisCard && rd.rec.get("Tapped").is_none()
                        && rd.rec.get("StaticEffect").is_none()
                        && controller.is_none()
                        && counters.is_empty()
                        && !transformed =>
                {
                    if rd.rec.get("FaceDown")==Some("True") && rd.rec.get("FaceDownSetType")==Some("Land & Forest") && triggered && self.trig.died && what==ObjRef::TriggeringCard {
                        rd.get("FaceDown");
                        rd.get("FaceDownSetType");
                        Effect::ReturnFaceDownForest{what}
                    } else {
                        Effect::ReturnToBattlefield { what }
                    }
                }
                // D-2730. The target filter and fixed defender both refer
                // to the player damaged by this creature. Validation binds
                // the complete mode to that combat damage event.
                ("Graveyard", Some("Battlefield")) if triggered && root && kind == "DB"
                    && what == ObjRef::Target(0)
                    && rd.rec.get("TargetsWithDefinedController")==Some("TriggeredTarget")
                    && rd.rec.get("Attacking")==Some("TriggeredTarget")
                    && rd.rec.get("Tapped")==Some("True")
                    && rd.rec.get("SubAbility").is_none()
                    && controller==Some(PlayerRef::You) && counters.is_empty() && !transformed => {
                    rd.get("Attacking");
                    rd.get("Tapped");
                    Effect::PutInto { what, to: CardDest::BattlefieldAttacking { fixed_defender: true },
                        shuffle:false, controller, counters, transformed, below:0, entering:Vec::new() }
                }
                // D-2309. An attack trigger targets the card before
                // the controller chooses whether to pay on resolution.
                ("Graveyard", Some("Battlefield")) if triggered && root && self.trig.it_is_this
                    && self.trig.is_player("TriggeredDefendingPlayer")
                    && matches!(kind, "AB" | "DB") && what == ObjRef::Target(0)
                    && matches!(chain.targets.as_slice(), [TargetFilter::CardInGraveyard {whose:Who::You,cards}]
                        if cards.types == [CardType::Creature])
                    && chain.groups.is_empty() && rd.rec.get("SubAbility").is_none()
                    && rd.rec.get("Attacking")==Some("True") && rd.rec.get("Tapped")==Some("True")
                    && self.oracle_says("from your graveyard to the battlefield tapped and attacking")
                    && !self.oracle_says("attacking that")
                    && !self.oracle_says("when you do")
                    && controller.is_none() && counters.is_empty() && !transformed => {
                    rd.get("Attacking");
                    rd.get("Tapped");
                    Effect::PutInto {what, to:CardDest::BattlefieldAttacking{fixed_defender:false},
                        shuffle:false,controller:None,counters,transformed:false,below:0,entering:Vec::new() }
                }
                // D-1784. Paid graveyard return. The ability's
                // declaration trigger is checked by the validator.
                ("Graveyard", Some("Battlefield")) if what == ObjRef::ThisCard
                    && triggered && root && kind == "AB"
                    && rd.rec.get("Attacking")==Some("True")
                    && rd.rec.get("Tapped")==Some("True")
                    && self.oracle_says("from your graveyard to the battlefield tapped and attacking")
                    && controller.is_none() && !transformed => {
                    rd.get("Attacking");
                    rd.get("Tapped");
                    Effect::PutInto {what, to:CardDest::BattlefieldAttacking{fixed_defender:false},
                        shuffle:false,controller:None,counters,transformed:false,below:0,entering:Vec::new() }
                }
                ("Graveyard" | "Graveyard,Exile" | "Hand" | "Exile", Some("Battlefield"))
                    if (linked || origin == "Graveyard"
                        || (origin == "Hand" && what == ObjRef::ThisCard)
                        || departure)
                        && matches!(rd.rec.get("Tapped"), None | Some("True")) =>
                {
                    Effect::PutInto {
                        what,
                        to: CardDest::Battlefield {
                            tapped: rd.get("Tapped").is_some(),
                        },
                        shuffle: false,
                        controller,
                        counters,
                        transformed,
                        below: 0,
                        entering: match rd.get("StaticEffect") {
                            None => Vec::new(),
                            Some(name)
                                if !transformed
                                    && matches!(
                                        what,
                                        ObjRef::Target(_) | ObjRef::TriggeringCard
                                    ) =>
                            {
                                self.entry_effect(name)?
                            }
                            Some(_) => {
                                self.block("ChangeZone:StaticEffect move");
                                return None;
                            }
                        },
                    }
                }
                ("Exile", Some("Graveyard")) if face_up => Effect::PutInto {
                    what,
                    to: CardDest::Graveyard,
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below: 0,
                },
                // "Put target creature on top of its owner's library", "shuffle it
                // into its owner's library".
                ("Battlefield" | "Graveyard" | "Graveyard,Exile" | "Stack" | "Battlefield,Stack" | "Stack,Battlefield" | "Battlefield,Stack,Graveyard" | "Exile", Some("Library")) if match origin {
                    "Graveyard,Exile" => departure,
                    "Exile" => face_up,
                    _ => true,
                } => {
                    let (to, below) = self.library_depth(rd)?;
                    let shuffle = match rd.get("Shuffle") {
                        None => false,
                        Some("True") => true,
                        Some(_) => {
                            self.block("param:ChangeZone.Shuffle");
                            return None;
                        }
                    };
                    let put = |to, below| Effect::PutInto {
                        what,
                        to,
                        shuffle,
                        controller: None,
                        counters: Vec::new(),
                        transformed: false,
                        entering: Vec::new(),
                        below,
                    };
                    if rd.rec.get("AlternativeDecider").is_some() {
                        // D-256. The two instructions share one target.
                        // Choose during resolution, after checking legality.
                        let Some(i) = picked else {
                            self.block("ChangeZone:alternative without a target");
                            return None;
                        };
                        if !(stack_move || three_zones || (origin == "Battlefield" && temporary))
                            || shuffle
                            || to != CardDest::LibraryTop
                            || (chain.fresh_group.is_some() && !stack_move)
                            || rd.get("DestinationAlternative") != Some("Library")
                            || rd.get("LibraryPositionAlternative") != Some("-1")
                        {
                            self.block("ChangeZone:library alternative");
                            return None;
                        }
                        match rd.get("AlternativeDecider") {
                            Some("TargetedOwner") if chain.targets.len() == 1 => {
                                chain.refers_to_targets.set(true);
                            }
                            Some("ThisTargetedOwner") => {}
                            _ => {
                                self.block("ChangeZone:alternative decider");
                                return None;
                            }
                        }
                        Effect::ChooseOne {
                            who: PlayerRef::OwnerOf(i),
                            options: vec![put(to, below), put(CardDest::LibraryBottom, 0)],
                        }
                    } else {
                        put(to, below)
                    }
                }
                (o, d) => {
                    self.block(format!("ChangeZone:{o}->{}", d.unwrap_or("?")));
                    return None;
                }
            }
        };
        // "Exile this creature and target creature": the card itself moves with its
        // target, in one event (Forge's `ThisDefinedAndTgts$ Self`).
        let moved = if rd.rec.get("ThisDefinedAndTgts") == Some("Self") {
            rd.get("ThisDefinedAndTgts");
            let alone = match &moved {
                Effect::Exile {
                    what: ObjRef::Target(_),
                } => Some(Effect::Exile { what: ObjRef::This }),
                Effect::ReturnToHand {
                    what: ObjRef::Target(_),
                } => Some(Effect::ReturnToHand { what: ObjRef::This }),
                _ => None,
            };
            match alone {
                Some(this) if origin == "Battlefield" => Effect::Together(vec![this, moved]),
                _ => {
                    self.block("param:ChangeZone.ThisDefinedAndTgts");
                    return None;
                }
            }
        } else {
            moved
        };
        // `Optional$`: "you may" — the chooser confirms per card (docs/forge/effects.md
        // §1); one card here (a single target, or the card itself).
        let result = if optional {
            let one = match what {
                ObjRef::Target(i) => chain
                    .groups
                    .iter()
                    .find(|g| g.first <= i && i < g.first + g.count)
                    .is_none_or(|g| {
                        // D-1019. Announcing zero or one target is
                        // distinct from accepting the return later.
                        g.min == 0
                            && g.count == 1
                            && g.variable.is_none()
                            && origin == "Graveyard"
                            && matches!(moved, Effect::ReturnToHand { .. })
                            && matches!(rd.rec.get("Optional"), Some("You" | "True"))
                    }),
                ObjRef::This
                | ObjRef::ThisCard
                | ObjRef::DepartedAura { .. }
                | ObjRef::TriggeringCard
                | ObjRef::DiscardedCard => true,
                _ => false,
            };
            if !one {
                self.block("param:ChangeZone.Optional");
                return None;
            }
            Effect::May(Box::new(moved))
        } else {
            moved
        };
        // CR 607.2a. The paired reader is validated on the definition.
        if root
            && kind == "AB"
            && !triggered
            && !self.in_effect
            && self.granting == 0
            && self.from_zone == ActivationZone::Battlefield
            && self.permanent()
            && origin == "Graveyard"
            && dest == Some("Exile")
            && (rec.get("ValidTgts") == Some("Creature") || Self::imprinted_activated(self.face))
            && rec.get("SubAbility").is_none()
            && matches!(
                result,
                Effect::Exile {
                    what: ObjRef::Target(0)
                }
            )
            && rec.get("Imprint") == Some("True")
        {
            rd.get("Imprint");
            // D-567. The linked activated grant uses eval_exile to
            // distinguish the printed ability from one gained later.
            if !Self::imprinted_activated(self.face) {
                return Some(Effect::Imprint(Box::new(result)));
            }
        }
        Some(result)
    }

    pub(super) fn change_zone_all(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        let shape = (
            rd.get("Origin"),
            rd.get("Destination"),
            rd.get("ChangeType"),
        );
        let slot = self.target(rd, chain, false);
        let result = match (shape, slot) {
            // CR 701.17c. One mandatory move of the public mill
            // results, even if they arrived in different zones.
            ((Some("Graveyard,Exile"), Some("Hand"), Some(filter)), None)
                if !root
                    && matches!(chain.effects.as_slice(),
                    [Effect::Note(mill)] if matches!(**mill, Effect::Mill {
                        who: PlayerRef::You | PlayerRef::Target(0), amount: Amount::Fixed(1..)
                    })) =>
            {
                let end = rec.get("SubAbility")?;
                require_fields(
                    rec,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("Origin", "Graveyard,Exile"),
                        ("Destination", "Hand"),
                        ("ChangeType", filter),
                        ("SubAbility", end),
                    ],
                )?;
                require_fields(
                    self.sub(end)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                Effect::RecoverAllMilled(self.milled_filters(filter)?)
            }
            // D-2243. The delayed trigger is validated against
            // the complete activation after lowering.
            ((Some("Hand"), Some("Exile"), Some("Card")), None)
                if kind == "AB"
                    && root
                    && !triggered
                    && self.from_zone == ActivationZone::Battlefield
                    && rd.rec.get("ExileFaceDown") == Some("True") =>
            {
                require_fields(
                    rec,
                    &[
                        ("AB", "ChangeZoneAll"),
                        ("Cost", rec.get("Cost")?),
                        ("Origin", "Hand"),
                        ("Destination", "Exile"),
                        ("ChangeType", "Card"),
                        ("ExileFaceDown", "True"),
                        ("RememberChanged", "True"),
                        ("SubAbility", rec.get("SubAbility")?),
                    ],
                )?;
                rd.get("ExileFaceDown");
                Effect::ExileHandsFaceDown
            }
            // D-1849. Membership in both zones is read before any
            // commander changes zones. The follow-up uses the new state.
            (
                (
                    Some("Command,Graveyard" | "Graveyard,Command"),
                    Some("Hand"),
                    Some("Card.IsCommander+YouOwn"),
                ),
                None,
            ) if root
                && kind == "AB"
                && !triggered
                && self.permanent()
                && rec.get("Defined").is_none()
                && rec.get("ValidTgts").is_none() =>
            {
                Effect::Together(
                    [CardZone::Command, CardZone::Graveyard]
                        .into_iter()
                        .map(|from| Effect::MoveAll {
                            from,
                            whose: PlayerRef::You,
                            cards: vec![Selector {
                                commander: Some(true),
                                ..Default::default()
                            }],
                            to: CardDest::Hand,
                            shuffle: false,
                            random_bottom: false,
                            controller: None,
                            stat: None,
                        })
                        .collect(),
                )
            }
            (
                (
                    Some("Graveyard"),
                    Some("Battlefield"),
                    Some(filter @ ("Creature" | "Creature.YouOwn")),
                ),
                None,
            ) if root
                && matches!(kind, "SP" | "AB")
                && rd.rec.get("StaticEffect").is_some()
                && rd.rec.get("Defined").is_none()
                && rd.rec.get("ValidTgts").is_none()
                && !self.in_effect
                && !self.in_delayed =>
            {
                // CR 611.2e. These characteristics apply to the
                // specific cards moved by this instruction.
                let all_graveyards = filter == "Creature";
                if !matches!(
                    (all_graveyards, rd.get("GainControl")),
                    (_, Some("True")) | (false, None)
                ) {
                    self.block("ChangeZoneAll:need explicit control of opponents' cards");
                    return None;
                }
                let counters = match self.move_with_counters(rd, true)?.as_slice() {
                    [] => None,
                    [one] => Some(*one),
                    _ => {
                        self.block("ChangeZoneAll:expected one entry counter kind");
                        return None;
                    }
                };
                Effect::ReturnAllWithChanges {
                    all_graveyards,
                    counters,
                    entering: self.entry_effect(rd.get("StaticEffect")?)?,
                }
            }
            ((Some("Battlefield"), Some("Exile"), Some(filter)), None)
                if root
                    && kind == "SP"
                    && self.in_spell
                    && !triggered
                    && !self.in_effect
                    && self.face.keywords.iter().any(|k| k == "Convoke")
                    && filter.split(',').next()
                        == Some("Creature.!sharesCreatureTypeWith Convoked") =>
            {
                // D-1675. The exception belongs only to
                // the creature clause of this union.
                require_fields(
                    rec,
                    &[
                        ("SP", "ChangeZoneAll"),
                        ("Origin", "Battlefield"),
                        ("Destination", "Exile"),
                        ("ChangeType", filter),
                    ],
                )?;
                let mut also = Vec::new();
                for word in filter.split(',').skip(1) {
                    let kind = card_type(word.trim())?;
                    if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind)
                        || kind == CardType::Creature
                        || also.contains(&kind)
                    {
                        self.block("ChangeZoneAll:expected independent permanent types");
                        return None;
                    }
                    also.push(kind);
                }
                Effect::ExileExceptConvokerTypes { also }
            }
            ((Some("Exile"), Some("Battlefield"), Some("Creature.ExiledWithSource")), None)
                if root
                    && (triggered || kind == "AB")
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && (rd.get("GainControl") == Some("True")
                        || (kind == "AB" && rec.get("GainControl").is_none())) =>
            {
                Effect::PutInto {
                    what: ObjRef::LinkedCreatures,
                    to: CardDest::Battlefield { tapped: false },
                    controller: rec.get("GainControl").map(|_| PlayerRef::You),
                    counters: self.move_with_counters(rd, true)?,
                    entering: match rd.get("StaticEffect") {
                        Some(name) => self.entry_effect(name)?,
                        None => Vec::new(),
                    },
                    transformed: false,
                    shuffle: false,
                    below: 0,
                }
            }
            // D-2148. Only cards from this spell's own group
            // still in exile after the casting choices.
            ((Some("Exile"), Some("Graveyard"), Some("Card.IsRemembered+YouOwn")), None)
                if !root
                    && kind == "DB"
                    && self.in_spell
                    && !triggered
                    && self.memory
                    && !self.in_effect
                    && !self.in_delayed
                    && chain.noted_at == Some("Exile")
                    && chain.targets.is_empty()
                    && chain.groups.is_empty()
                    && matches!(chain.effects.as_slice(),[Effect::Note(first),Effect::PlayNow{
                        from:card_model::PlaySource::Objects(ObjRef::Noted),
                        cast_only:true, optional:true, free:true,count:None,..}]
                        if matches!(**first,Effect::ExileTop{who:PlayerRef::You,..})) =>
            {
                self.move_noted(rd, chain, Some("Graveyard"), None, Vec::new(), false)?
            }
            // D-1505. Only the group exiled by this spell,
            // before the intervening simultaneous sacrifice.
            ((Some("Exile"), Some("Battlefield"), Some("Card.IsRemembered")), None)
                if !root
                    && kind == "DB"
                    && self.in_spell
                    && !triggered
                    && self.memory
                    && !self.in_effect
                    && !self.in_delayed
                    && chain.noted_at == Some("Exile")
                    && chain.targets.is_empty()
                    && chain.groups.is_empty()
                    && matches!(chain.effects.as_slice(),[Effect::Note(first),Effect::SacrificeAll(v)]
                    if matches!(v.as_slice(),[s] if *s==Selector{types:vec![CardType::Creature],..Default::default()})
                    && matches!(first.as_ref(),Effect::MoveAll{
                        from:CardZone::Graveyard,whose:PlayerRef::Each,to:CardDest::Exile,
                        cards,controller:None,shuffle:false,random_bottom:false,stat:None
                    } if cards==v)) =>
            {
                self.move_noted(rd, chain, Some("Battlefield"), None, Vec::new(), false)?
            }
            ((Some("Exile"), Some("Battlefield"), Some(filter)), None)
                if !root
                    && self.memory
                    && !self.in_effect
                    && chain.noted_at == Some("Exile")
                    && matches!(chain.effects.as_slice(),[Effect::Note(first)] if matches!(first.as_ref(),Effect::ExileTop {who:PlayerRef::You,count:Amount::Fixed(1..)}))
                    && let Some(kind) =
                        filter.strip_suffix(".IsRemembered").and_then(card_type)
                    && matches!(
                        kind,
                        CardType::Artifact
                            | CardType::Creature
                            | CardType::Enchantment
                            | CardType::Land
                            | CardType::Planeswalker
                    ) =>
            {
                // D-943. The whole group comes from this action,
                // with no choice and no other exile link.
                Effect::PutExiledPermanents(kind)
            }
            ((Some("Exile"), Some("Graveyard"), Some("Card.ExiledWithSource")), None)
                if root
                    && triggered
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && rd.rec.get("Defined").is_none()
                    && rd.rec.get("RememberChanged") == Some("True") =>
            {
                Effect::LinkedToGraveyards
            }
            // D-1208. No search, ordering choice, or filter
            // within a library. Move the whole zone face up.
            ((Some("Library"), Some("Exile"), filter), slot) => {
                let whose = match (filter, slot, rd.get("Defined")) {
                    (Some("Card.YouOwn"), None, None | Some("You"))
                    | (None | Some("Card"), None, Some("You")) => PlayerRef::You,
                    (None | Some("Card"), Some(i), None)
                        if chain.groups.is_empty()
                            && matches!(
                                chain.targets[i as usize],
                                TargetFilter::Player | TargetFilter::Opponent
                            ) =>
                    {
                        PlayerRef::Target(i)
                    }
                    _ => {
                        self.block("ChangeZoneAll:unsupported library exile");
                        return None;
                    }
                };
                Effect::MoveAll {
                    from: CardZone::Library,
                    whose,
                    cards: Vec::new(),
                    to: CardDest::Exile,
                    shuffle: false,
                    random_bottom: false,
                    controller: None,
                    stat: None,
                }
            }
            // D-452. The origin list is a single instruction.
            // For the owner-only form, the card specifies which
            // library gets shuffled even if both zones are empty.
            ((Some("Graveyard,Hand" | "Hand,Graveyard"), Some("Library"), Some(filter)), None)
                if rd.rec.get("Defined").is_none() && rd.get("Shuffle") == Some("True") =>
            {
                let (who, subject, owner) = match (filter, rd.get("UseAllOriginZones")) {
                    ("Card.YouOwn", None) => (PlayerRef::You, "shuffle", "your"),
                    ("Card", Some("True")) => (PlayerRef::Each, "each player shuffles", "their"),
                    _ => {
                        self.block("ChangeZoneAll:hand and graveyard ownership");
                        return None;
                    }
                };
                if !["hand and graveyard", "graveyard and hand"]
                    .iter()
                    .any(|zones| {
                        self.oracle_says(&format!("{subject} {owner} {zones} into {owner} library"))
                    })
                {
                    self.block("ChangeZoneAll:hand and graveyard shuffle differs from the card");
                    return None;
                }
                // A direct spell must begin with this instruction.
                // In particular, exiling the spell before the
                // shuffle cannot be deferred to its normal exit.
                if matches!(rd.rec.head(), Some(("SP", _)))
                    && !self.face.oracle.as_deref().is_some_and(|o| {
                        // D-410. A leading aftermath keyword and
                        // its reminder are not spell instructions.
                        let oracle = o.replace("\\n", "\n");
                        let body = if self.face.keywords.iter().any(|k| k == "Aftermath")
                            && let Some((header, body)) = oracle.split_once('\n')
                            && outright_and_quoted(header).0.trim() == "aftermath"
                            && !header.contains('"')
                        {
                            body
                        } else {
                            &oracle
                        };
                        body.trim_start().to_lowercase().starts_with(subject)
                    })
                {
                    self.block("ChangeZoneAll:an earlier spell instruction precedes the shuffle");
                    return None;
                }
                Effect::ShuffleHandAndGraveyard { who }
            }
            ((Some("Graveyard"), Some("Library"), Some("Card")), Some(i))
                if matches!(
                    chain.targets[i as usize],
                    TargetFilter::Player | TargetFilter::Opponent
                ) && rd.rec.get("LibraryPosition") == Some("-1")
                    && rd.rec.get("RandomOrder") == Some("True") =>
            {
                rd.get("LibraryPosition");
                rd.get("RandomOrder");
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Graveyard,
                    whose: PlayerRef::Target(i),
                    cards: Vec::new(),
                    to: CardDest::LibraryBottom,
                    shuffle: false,
                    random_bottom: true,
                    controller: None,
                }
            }
            // CR 400.3. A player's cards can be in only their
            // own graveyard. The card identifies the sole library
            // shuffled, including when that graveyard is empty.
            ((Some("Graveyard"), Some("Library"), Some("Card.YouOwn")), None)
                if rd.rec.get("Shuffle") == Some("True")
                    && matches!(rd.rec.get("UseAllOriginZones"), None | Some("True"))
                    && rd.rec.get("Defined").is_none()
                    && self.oracle_says("shuffle your graveyard into your library") =>
            {
                rd.get("Shuffle");
                rd.get("UseAllOriginZones");
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Graveyard,
                    whose: PlayerRef::You,
                    cards: Vec::new(),
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    random_bottom: false,
                    controller: None,
                }
            }
            ((Some("Graveyard"), Some("Exile"), Some("Card")), None)
                if rd.rec.get("Defined") == Some("Opponent") =>
            {
                rd.get("Defined");
                Effect::ExileGraveyard {
                    who: PlayerRef::EachOpponent,
                }
            }
            ((Some("Graveyard"), Some("Exile"), Some("Card")), Some(i))
                if chain.targets[i as usize] == TargetFilter::Player =>
            {
                Effect::ExileGraveyard {
                    who: PlayerRef::Target(i),
                }
            }
            // "Return all creatures to their owners' hands", "exile all
            // artifacts", "destroy"-less mass moves of permanents: everyone's —
            // or those a targeted player controls ("return all nonland permanents
            // target player controls to their owner's hand").
            ((Some("Battlefield"), Some(dest), Some(filter)), slot)
                if rd.rec.get("Defined").is_none()
                    && (rd.rec.get("UseAllOriginZones").is_none()
                        || (slot.is_none() && rd.rec.get("UseAllOriginZones") == Some("True")))
                    && !filter.contains("Targeted")
                    && slot.is_none_or(|i| {
                        matches!(
                            chain.targets[i as usize],
                            TargetFilter::Player | TargetFilter::Opponent
                        )
                    }) =>
            {
                let to = match dest {
                    "Hand" => CardDest::Hand,
                    "Exile" => CardDest::Exile,
                    "Graveyard" => CardDest::Graveyard,
                    // D-1736. Owner-ordered groups only.
                    "Library"
                        if rd.rec.get("Shuffle").is_none()
                            && rd.rec.get("RandomOrder").is_none() =>
                    {
                        self.library_position(rd)?
                    }
                    _ => {
                        self.block("ChangeZoneAll:shape");
                        return None;
                    }
                };
                // D-726. No targeted or Defined player. Asking
                // for every origin zone here is redundant.
                rd.get("UseAllOriginZones");
                // D-635. Bind Self to the source permanent. Include
                // the rest in the same simultaneous battlefield move.
                let (cards, stat) = if root
                    && !triggered
                    && slot.is_none()
                    && self.granting == 0
                    && !self.in_delayed
                    && rec.head() == Some(("AB", "ChangeZoneAll"))
                    && dest == "Exile"
                    && filter.starts_with("Card.Self,")
                {
                    (vec![self.affected_permanents(filter)?], None)
                } else {
                    self.battlefield_move_filter(filter)?
                };
                Effect::MoveAll {
                    stat,
                    from: CardZone::Battlefield,
                    random_bottom: false,
                    whose: slot.map_or(PlayerRef::Each, PlayerRef::Target),
                    cards,
                    to,
                    shuffle: false,
                    controller: None,
                }
            }
            // Everything of a kind in graveyards (every player's, or `Defined$` /
            // the target player's) or hands: "exile all graveyards", "return all land
            // cards from your graveyard to the battlefield tapped", "put all creature
            // cards in all graveyards onto the battlefield under your control".
            // Forge's ChangeZoneAllEffect: no `Defined$` and no target is everyone's
            // zone (and everyone shuffles, with `Shuffle$`).
            // (No `ChangeType$`: every card there, as in Forge's `filterListByType`.)
            ((Some(origin @ ("Graveyard" | "Hand")), Some(dest), filter), slot) => {
                let filter = filter.unwrap_or("Card");
                let from = if origin == "Graveyard" {
                    CardZone::Graveyard
                } else {
                    CardZone::Hand
                };
                let whose = match (slot, rd.get("Defined")) {
                    (Some(i), None)
                        if matches!(
                            chain.targets[i as usize],
                            TargetFilter::Player | TargetFilter::Opponent
                        ) =>
                    {
                        PlayerRef::Target(i)
                    }
                    (None, None) => PlayerRef::Each,
                    (None, Some("You")) => PlayerRef::You,
                    (None, Some("Player")) => PlayerRef::Each,
                    // Reuse the single player target. The shuffle
                    // still runs when that hand has no cards.
                    (None, Some("Targeted"))
                        if dest == "Library"
                            && filter == "Card"
                            && rd.rec.get("Shuffle") == Some("True")
                            && chain.groups.is_empty()
                            && matches!(
                                chain.targets.as_slice(),
                                [TargetFilter::Player | TargetFilter::Opponent]
                            ) =>
                    {
                        self.player(rd, chain, triggered)?
                    }
                    // CR 508.5. Use the defending player
                    // captured by this attack event.
                    (None, Some("TriggeredDefendingPlayer"))
                        if triggered
                            && self.trig.is_player("TriggeredDefendingPlayer")
                            && from == CardZone::Hand
                            && dest == "Exile"
                            && filter == "Card" =>
                    {
                        self.named_player("TriggeredDefendingPlayer", chain, triggered)?
                    }
                    (None, Some(name)) if self.each_player(name).is_some() => {
                        self.each_player(name)?
                    }
                    _ => {
                        self.block("ChangeZoneAll:whose");
                        return None;
                    }
                };
                // D-2476. The initial hand shuffle starts with no
                // remembered cards. Keep nested player memory separate.
                if root
                    && triggered
                    && self.memory
                    && self.trig.it_is_this
                    && (self.trig.entered || self.trig.died)
                    && self.each.is_none()
                    && !self.in_delayed
                    && !self.in_effect
                    && chain.effects.is_empty()
                    && chain.noted_at.is_none()
                    && from == CardZone::Hand
                    && dest == "Library"
                    && filter == "Card"
                    && whose == PlayerRef::You
                    && rec.get("Shuffle") == Some("True")
                    && rec.get("RememberChanged") == Some("True")
                    && rec.get("ForgetOtherRemembered") == Some("True")
                {
                    rd.get("ForgetOtherRemembered");
                }
                let tapped = rd.get("Tapped").is_some();
                let shuffle = rd.get("Shuffle").is_some();
                let to = match dest {
                    "Hand" => CardDest::Hand,
                    "Exile" => CardDest::Exile,
                    "Graveyard" if from != CardZone::Graveyard => CardDest::Graveyard,
                    "Battlefield" => CardDest::Battlefield { tapped },
                    // Only shuffled in: the order of cards put into a library together
                    // is otherwise their owners' (CR 401.4), which isn't asked here.
                    "Library" if shuffle => {
                        // (Where in the library says nothing once it is shuffled.)
                        rd.get("LibraryPosition");
                        CardDest::LibraryTop
                    }
                    _ => {
                        self.block(format!("ChangeZoneAll:{origin}->{dest}"));
                        return None;
                    }
                };
                if tapped && !matches!(to, CardDest::Battlefield { .. }) {
                    self.block("param:ChangeZoneAll.Tapped");
                    return None;
                }
                if shuffle && to != CardDest::LibraryTop {
                    self.block("param:ChangeZoneAll.Shuffle");
                    return None;
                }
                let controller = match rd.get("GainControl") {
                    None => None,
                    Some("True") if matches!(to, CardDest::Battlefield { .. }) => {
                        Some(PlayerRef::You)
                    }
                    Some(_) => {
                        self.block("param:ChangeZoneAll.GainControl");
                        return None;
                    }
                };
                let cards = if filter == "Card" {
                    Vec::new()
                } else {
                    self.resolving_filter(|tx| tx.card_alts(filter, true))?
                };
                // "Your graveyard" (`Card.YouOwn`/`YouCtrl` off the battlefield is the
                // owner): only that player's zone — and only that player shuffles.
                // Forge shuffles every player's library here (no `Defined$`), which
                // the card doesn't say.
                let only = |w: Who| !cards.is_empty() && cards.iter().all(|s| s.controller == w);
                let whose = match whose {
                    PlayerRef::Each if only(Who::You) => PlayerRef::You,
                    PlayerRef::Each if only(Who::Opponent) => PlayerRef::EachOpponent,
                    w => w,
                };
                // CR 110.2a: put onto the battlefield, a card enters under the control
                // of the player told to put it there — the engine's default is its
                // owner. Others' cards need the card to say whose control (or "each
                // player returns …").
                if matches!(to, CardDest::Battlefield { .. })
                    && controller.is_none()
                    && whose != PlayerRef::You
                {
                    let o = self.face.oracle.as_deref().unwrap_or("").to_lowercase();
                    if !(o.contains("owners' control") || o.contains("each player")) {
                        self.block("ChangeZoneAll:onto the battlefield under whose control");
                        return None;
                    }
                }
                Effect::MoveAll {
                    stat: None,
                    from,
                    whose,
                    random_bottom: false,
                    cards,
                    to,
                    shuffle,
                    controller,
                }
            }
            ((origin, dest, filter), slot) => {
                // (Named by what it moves from and to, so the ranking tells the
                // shapes apart.)
                self.block(format!(
                    "ChangeZoneAll:{}->{}{}{}{}",
                    origin.unwrap_or("?"),
                    dest.unwrap_or("?"),
                    if slot.is_some() { " target" } else { "" },
                    rd.rec
                        .get("Defined")
                        .map_or(String::new(), |d| format!(" Defined {}", self::shape(d))),
                    if filter.is_none() {
                        " no ChangeType"
                    } else {
                        ""
                    },
                ));
                return None;
            }
        };
        Some(result)
    }

    fn private_permanent_choice(oracle: &str, valid: Option<&str>) -> bool {
        let kinds = match valid {
            Some("Land,Permanent.Legendary+cmcLEX") => "land and/or legendary permanent",
            Some("Permanent.Legendary+cmcLEX") => "legendary permanent",
            Some("Permanent.cmcLEX") => "permanent",
            _ => return false,
        };
        let Some(selection) = oracle.strip_suffix(". put the rest into your graveyard.") else {
            return false;
        };
        let Some(selection) = selection.strip_suffix(" from among them onto the battlefield")
        else {
            return false;
        };
        selection.rsplit("\\n").next().is_some_and(|line| {
            line == format!(
                "look at the top x cards of your library. you may put any number of {kinds} cards with mana value x or less"
            )
        })
    }

    /// D-2515. A missing reveal flag is safe to supply only for a
    /// complete, unambiguous public instruction. No inferred card filters.
    fn public_dig_instruction(
        oracle: &str,
        count: &Amount,
        valid: &str,
        take: &Take,
        destinations: (CardDest, CardDest),
        random: bool,
        triggered: bool,
    ) -> bool {
        let (to, rest) = destinations;
        let Amount::Fixed(n @ 2..) = count else {
            return false;
        };
        if oracle.matches("reveal").count() != 1 {
            return false;
        }
        let number = card_model::describe::num(*n);
        let kinds = valid
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .collect::<Vec<_>>();
        if kinds.len() > 3
            || kinds
                .iter()
                .any(|s| s.is_empty() || !s.bytes().all(|c| c.is_ascii_lowercase()))
        {
            return false;
        }
        let put = match (take, to, rest, random) {
            (Take::Any, CardDest::Hand, CardDest::LibraryBottom, true) if kinds.len() <= 2 =>
                format!("any number of {} cards from among them into your hand and the rest on the bottom of your library in a random order", kinds.join(" and/or ")),
            (Take::Exactly(1), CardDest::Hand, CardDest::LibraryBottom, true) => {
                let kind = match kinds.as_slice() {
                    [a] => a.clone(),
                    [a,b] => format!("{a} or {b}"),
                    [a,b,c] => format!("{a}, {b}, or {c}"),
                    _ => return false,
                };
                let card = card_model::describe::with_article(&format!("{kind} card"));
                format!("{card} from among them into your hand and the rest on the bottom of your library in a random order")
            }
            (Take::Exactly(1),CardDest::Battlefield{tapped:true},CardDest::Graveyard,false)
                if valid == "Land" => "a land card from among them onto the battlefield tapped and the rest into your graveyard".into(),
            _ => return false,
        };
        let instruction = format!("reveal the top {number} cards of your library. put {put}.");
        oracle.split("\\n").any(|line| {
            if !triggered {
                return line == instruction;
            }
            line.strip_suffix(&instruction).is_some_and(|condition| {
                condition.ends_with(", ")
                    && ["when ", "whenever ", "at "]
                        .iter()
                        .any(|start| condition.starts_with(start))
            })
        })
    }

    pub(super) fn dig(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
    ) -> Option<Effect> {
        let slot = self.target(rd, chain, false);
        let who = match slot {
            Some(i) => Some(PlayerRef::Target(i)),
            None => self.player(rd, chain, triggered),
        };
        let count = rd.get("DigNum").and_then(|n| self.amount(n, chain));
        let optional = match rd.get("Optional") {
            None => Some(false),
            Some("True") => Some(true),
            Some(_) => None,
        };
        // How many go to the first place: that many (as many as there are), "you
        // may", every one that qualifies, or any number.
        let mut take = match (rd.get("ChangeNum").unwrap_or("1"), optional) {
            ("All", Some(false)) => Some(Take::All),
            ("Any", Some(_)) | ("All", Some(true)) => Some(Take::Any),
            (n, Some(optional))
                if self.in_spell
                    && !self.in_trigger
                    && !self.in_effect
                    && who == Some(PlayerRef::You)
                    && self.svar(n).is_some()
                    && n.parse::<u32>().is_err() =>
            {
                if let Some(pair) = self.svar(n)?.strip_prefix("Count$wasCastFromYourHand.") {
                    // D-2302. An uncast copy takes the ordinary amount.
                    // Forge's negative hand test alone does not imply this.
                    let bound = pair
                        .split_once('.')
                        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
                    let Some((ordinary, _)) =
                        bound.filter(|&(a, b)| a != 0 && a < b && count == Some(Amount::Fixed(b)))
                    else {
                        self.block("Dig:cast origin selection limits");
                        return None;
                    };
                    if !root
                        || optional
                        || !self.oracle_says(
                            "if this spell was cast from anywhere other than your hand",
                        )
                        || !self.oracle_says("each of those cards into your hand instead")
                    {
                        self.block("Dig:uncertain cast origin selection");
                        return None;
                    }
                    Some(Take::AllIfCastOutsideHand { ordinary })
                } else {
                    Some(Take::Variable {
                        number: Box::new(self.expr(n)?),
                        optional,
                    })
                }
            }
            (n, Some(optional)) => n.parse::<u32>().ok().map(|n| match optional {
                true => Take::UpTo(n),
                false => Take::Exactly(n),
            }),
            (_, None) => None,
        };
        if take.is_none() {
            self.block("Dig:ChangeNum");
        }
        let valid = rd.get("ChangeValid");
        if valid.is_some() {
            // DigEffect uses this as a label only. We render
            // the choices from the actual filter.
            rd.get("ChangeValidDesc");
        }
        let mut cards = match valid {
            None => Some(Vec::new()),
            Some(filter @ "Card.Creature+!sharesCreatureTypeWith Valid Creature.YouCtrl") => {
                // CR 608.2h. Compare against the current battlefield
                // when the private look resolves, not the trigger event.
                if !root
                    || !triggered
                    || who != Some(PlayerRef::You)
                    || count != Some(Amount::EnteringManaValue)
                    || take != Some(Take::UpTo(1))
                    || !self.oracle_says("look at the top")
                    || !self.oracle_says("you may reveal a creature card")
                    || !self
                        .oracle_says("doesn't share a creature type with a creature you control")
                    || require_fields(
                        rd.rec,
                        &[
                            ("DB", "Dig"),
                            ("DigNum", rd.rec.get("DigNum")?),
                            ("ChangeNum", "1"),
                            ("Optional", "True"),
                            ("ChangeValid", filter),
                            ("DestinationZone", "Hand"),
                            ("DestinationZone2", "Library"),
                            ("RestRandomOrder", "True"),
                        ],
                    )
                    .is_none()
                {
                    self.block("Dig:unsupported comparison with current creatures");
                    return None;
                }
                take = Some(Take::OneWithoutSharedCreatureType);
                Some(vec![Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                }])
            }
            Some(f) => self.resolving_filter(|tx| tx.card_alts(f, true)),
        };
        // A library position is a literal here, and the bottom is the default.
        let place = |tx: &mut Self,
                     zone: Option<&str>,
                     zone_default: &str,
                     pos: Option<&str>,
                     tapped: bool| {
            match (zone.unwrap_or(zone_default), pos) {
                ("Hand", None | Some("-1")) => Some(CardDest::Hand),
                // D-2384. DigEffect ignores the first position when
                // moving to hand. The rest have their own position.
                ("Hand", Some("0")) if zone == Some("Hand") && zone_default == "Hand" => {
                    Some(CardDest::Hand)
                }
                ("Graveyard", None) => Some(CardDest::Graveyard),
                ("Exile", None | Some("-1")) => Some(CardDest::Exile),
                // D-753, D-932, D-963. DigEffect defaults the position to -1
                // and consults it only when moving into a library.
                ("Battlefield", None | Some("-1")) => Some(CardDest::Battlefield { tapped }),
                ("Library", None | Some("-1")) => Some(CardDest::LibraryBottom),
                ("Library", Some("0")) => Some(CardDest::LibraryTop),
                (z, _) => {
                    tx.block(format!("Dig:to {z}"));
                    None
                }
            }
        };
        // Presence flags in DigEffect. Reject noncanonical values
        // instead of interpreting a literal False as an instruction.
        for key in ["Tapped", "NoReveal", "RestRandomOrder"] {
            if rd.rec.get(key).is_some_and(|value| value != "True") {
                self.block(format!("Dig:{key}"));
                return None;
            }
        }
        let tapped = rd.get("Tapped").is_some();
        let to = place(
            self,
            rd.get("DestinationZone"),
            "Hand",
            rd.get("LibraryPosition"),
            tapped,
        );
        if tapped && !matches!(to, Some(CardDest::Battlefield { .. })) {
            self.block("Dig:Tapped");
            return None;
        }
        let rest = place(
            self,
            rd.get("DestinationZone2"),
            "Library",
            rd.get("LibraryPosition2"),
            false,
        );
        // DigEffect compares this flag's value, not its presence.
        let mut reveal = match rd.get("Reveal") {
            Some("True") => true,
            Some("False") | None => false,
            _ => {
                self.block("Dig:Reveal");
                return None;
            }
        };
        let no_reveal = rd.get("NoReveal").is_some();
        // Some scripts reveal every card where the card says "look at … you may
        // reveal a [card] from among them": that shows opponents more than the
        // card does.
        // The same goes for looking where the card reveals, and for the order the
        // rest is put back in. The card's own text decides.
        // D-933. No ordering step before shuffling the rest
        // into the same library. Keep the actual Shuffle,
        // including when the selection leaves no cards.
        let shuffle_rest = self.oracle_says("shuffle the rest into your library");
        if shuffle_rest
            && !(who == Some(PlayerRef::You)
                && take == Some(Take::UpTo(1))
                && rd.rec.get("Reveal") == Some("True")
                && !no_reveal
                && cards.as_ref().is_some_and(|c| !c.is_empty())
                && matches!(to, Some(CardDest::Battlefield { .. }))
                && rest == Some(CardDest::LibraryTop)
                && rd.rec.get("RestRandomOrder") == Some("True")
                && rd
                    .rec
                    .get("SubAbility")
                    .and_then(|n| self.sub(n))
                    .is_some_and(|r| {
                        r.head() == Some(("DB", "Shuffle"))
                            && r.get("Defined") == Some("You")
                            && r.params.iter().all(|(k, _)| {
                                matches!(k.as_str(), "DB" | "Defined")
                                    || TEXT_ONLY.contains(&k.as_str())
                            })
                    }))
        {
            self.block("Dig:unsupported shuffle of remaining cards");
            return None;
        }
        let rest_random = rd.get("RestRandomOrder").is_some() && !shuffle_rest;
        if let Some(o) = &self.face.oracle {
            let o = o.to_lowercase();
            let looks = o.contains("look at the top");
            let reveals = o.contains("reveal the top") || o.contains("reveals the top");
            // CR 701.20a,e. A public destination does not authorize a
            // public reveal while deciding what to move (D-1641, D-2515).
            let simple = !no_reveal
                && root
                && who == Some(PlayerRef::You)
                && rd.rec.get("SubAbility").is_none()
                && !self.memory
                && cards.as_ref().is_some_and(|list| !list.is_empty());
            if reveal && looks && !reveals {
                let private_hand = to == Some(CardDest::Hand)
                    && rest == Some(CardDest::LibraryBottom)
                    && rd.rec.get("RestRandomOrder") == Some("True")
                    && Self::oracle_private_dig(&o, count.as_ref(), valid, take.as_ref());
                let private_field = self.in_spell
                    && !triggered
                    && !rest_random
                    && to == Some(CardDest::Battlefield { tapped: false })
                    && rest == Some(CardDest::Graveyard)
                    && count == Some(Amount::X)
                    && take == Some(Take::Any)
                    && self.svar("X") == Some("Count$xPaid")
                    && o.matches("look at the top").count() == 1
                    && !o.contains("reveal")
                    && Self::private_permanent_choice(&o, valid);
                if !simple || !(private_hand || private_field) {
                    self.block("Dig:look or reveal differs from the card");
                    return None;
                }
                if private_field {
                    take = Some(Take::AnyThenRest);
                    // Bind both alternatives to the spell's X, even for
                    // a land with a nonzero mana value.
                    for filter in cards.as_mut()? {
                        filter.mana_value_at_most = Some(Box::new(Amount::X));
                    }
                }
                reveal = false;
            } else if !reveal && reveals && !looks {
                if !simple
                    || rd.rec.get("Reveal").is_some()
                    || !Self::public_dig_instruction(
                        &o,
                        count.as_ref()?,
                        valid?,
                        take.as_ref()?,
                        (to?, rest?),
                        rest_random,
                        triggered,
                    )
                {
                    self.block("Dig:look or reveal differs from the card");
                    return None;
                }
                reveal = true;
            }
            let to_library = matches!(
                rd.rec.get("DestinationZone2").unwrap_or("Library"),
                "Library"
            );
            if to_library && rest_random != o.contains("random order") {
                self.block("Dig:order of the rest differs from the card");
                return None;
            }
        }
        // Forge has the activator look, pick and order for every library. That is
        // right for "target player's library"; for "each player …" it is only
        // right when nobody has anything to decide.
        let (who, take, mut to, mut rest) = (who?, take?, to?, rest?);
        // D-2007. A chosen permanent receives its counter as it
        // enters. The other revealed or inspected cards do not.
        if let Some(name) = rd.get("WithCounters") {
            let CardDest::Battlefield { tapped } = to else {
                self.block("Dig:counter without battlefield destination");
                return None;
            };
            if who != PlayerRef::You
                || take != Take::UpTo(1)
                || rd.get("PrimaryPrompt").is_some_and(str::is_empty)
            {
                self.block("Dig:unsupported counter selection");
                return None;
            }
            let kind = self.counter_kind(Some(if name == "Shield" { "SHIELD" } else { name }))?;
            to = CardDest::BattlefieldWithCounters {
                tapped,
                kind,
                number: 1,
            };
        }
        if let Some(attacking) = rd.get("Attacking") {
            if !root
                || !self.in_trigger
                || self.in_effect
                || !matches!(attacking, "True" | "DefendingPlayer")
                || rd.rec.get("Tapped") != Some("True")
                || to != (CardDest::Battlefield { tapped: true })
                || who != PlayerRef::You
                || take != Take::UpTo(1)
                || !matches!(count, Some(Amount::Fixed(1..)))
                || reveal
                || no_reveal
                || !rest_random
                || rd.rec.get("RestRandomOrder") != Some("True")
                || rest != CardDest::LibraryBottom
                || !self.oracle_says("look at the top")
                || !self.oracle_says(if attacking == "DefendingPlayer" {
                    "onto the battlefield tapped and attacking that player."
                } else {
                    "onto the battlefield tapped and attacking."
                })
            {
                self.block("Dig:attacking creature needs a private look and matching defender");
                return None;
            }
            to = CardDest::BattlefieldAttacking {
                fixed_defender: attacking == "DefendingPlayer",
            };
        }
        if shuffle_rest {
            rest = CardDest::Stay;
        }
        // D-1057. The controller sees the card before deciding
        // whether to put it onto the battlefield. On a miss or
        // decline, it never moves from the top of the library.
        let take = if let Some(force) = rd.get("ForceRevealToController") {
            let tapped_land = take == Take::Any
                && rd.rec.get("ChangeNum") == Some("All")
                && valid == Some("Land")
                && rd.rec.get("Tapped") == Some("True")
                && to == (CardDest::Battlefield { tapped: true });
            // CR 608.2h, 701.20e. The second branch alone uses the
            // current loyalty or the departed source's last value.
            let loyalty_look = root
                && !triggered
                && !self.in_effect
                && !self.in_delayed
                && !self.in_spell
                && self.granting == 0
                && rd.rec.head() == Some(("AB", "Dig"))
                && rd.rec.get("Planeswalker") == Some("True")
                && rd.rec.get("SubAbility").is_none()
                && take == Take::UpTo(1)
                && rd.rec.get("ChangeNum") == Some("1")
                && to == (CardDest::Battlefield { tapped: false })
                && valid
                    .and_then(|s| s.strip_prefix("Land,Creature.cmcLE"))
                    .is_some_and(|n| self.svar(n) == Some("Count$CardCounters.LOYALTY"));
            if force != "True"
                || rd.get("PromptToSkipOptionalAbility") != Some("True")
                || !rd
                    .get("OptionalAbilityPrompt")
                    .is_some_and(|s| !s.is_empty())
                || who != PlayerRef::You
                || count != Some(Amount::Fixed(1))
                || !(tapped_land || loyalty_look)
                || rest != CardDest::LibraryTop
                || reveal
                || no_reveal
                || rest_random
            {
                self.block("Dig:unsupported private optional prompt");
                return None;
            }
            rest = CardDest::Stay;
            Take::UpTo(1)
        } else {
            take
        };
        // D-932. Some private looks omit Optional. A filtered
        // selection into hand must still permit declining and
        // reveal only what was selected.
        let take = if rd.rec.get("LibraryPosition") == Some("-1")
            && to == CardDest::Hand
            && valid.is_some()
            && !reveal
        {
            if who != PlayerRef::You
                || no_reveal
                || !self.oracle_says("you may reveal")
                || !(take == Take::UpTo(1)
                    || take == Take::Exactly(1)
                        && rd
                            .rec
                            .get("SpellDescription")
                            .is_some_and(|text| text.to_lowercase().contains("you may reveal")))
            {
                self.block("Dig:uncertain private reveal into hand");
                return None;
            }
            Take::UpTo(1)
        } else {
            take
        };
        // CR 608.2c–d. Only the second destination is
        // optional. A match never offers this choice.
        let take = if let Some(optional) = rd.get("DestZone2Optional") {
            if optional != "True"
                || who != PlayerRef::You
                || count != Some(Amount::Fixed(1))
                || take != Take::All
                || !reveal
                || no_reveal
                || rest_random
                || to != CardDest::Hand
                || rest != CardDest::Graveyard
                || cards.as_ref().is_none_or(Vec::is_empty)
                || !self.oracle_says("otherwise, you may put it into your graveyard")
            {
                self.block("Dig:unsupported optional second destination");
                return None;
            }
            Take::MatchOrOptionalRest
        } else {
            take
        };
        let take = if let Some(bound) = rd.get("WithTotalCMC") {
            let Some(limit) = bound.parse::<u32>().ok().filter(|_| {
                take == Take::Any
                    && who == PlayerRef::You
                    && !reveal
                    && matches!(to, CardDest::Battlefield { .. })
                    && rest == CardDest::LibraryBottom
                    && rest_random
                    && cards.as_ref().is_some_and(|list| !list.is_empty())
            }) else {
                self.block("Dig:unsupported total mana value choice");
                return None;
            };
            Take::TotalManaValue(limit)
        } else {
            take
        };
        // CR 701.24. Leave every unchosen card untouched
        // when an unconditional shuffle follows the look.
        if rd.get("SkipReorder").is_some() {
            let shuffle = rd.rec.get("SubAbility").and_then(|n| self.sub(n));
            if rd.get("SkipReorder") != Some("True")
                || who != PlayerRef::You
                || take != Take::Any
                || !matches!(to, CardDest::Battlefield { .. })
                || rd.rec.get("DestinationZone2").is_some()
                || rd.rec.get("LibraryPosition2").is_some()
                || reveal
                || rest_random
                || !shuffle.is_some_and(|r| {
                    r.head() == Some(("DB", "Shuffle"))
                        && r.get("Defined") == Some("You")
                        && r.params.iter().all(|(k, _)| {
                            matches!(k.as_str(), "DB" | "Defined" | "SubAbility")
                                || TEXT_ONLY.contains(&k.as_str())
                        })
                })
            {
                self.block("Dig:SkipReorder without a following shuffle");
                return None;
            }
            rest = CardDest::Stay;
        }
        // Every card to exile, unrevealed, with nothing chosen: nobody looks at
        // them (the card reads "exile the top N cards"); they are seen as they
        // arrive, face up (CR 406.3). Not a look: the same move as milling.
        let looks = self
            .face
            .oracle
            .as_deref()
            .is_some_and(|o| o.to_lowercase().contains("look at the top"));
        // D-876. A mandatory one of one leaves no choice
        // and no remaining cards to order, even for a group.
        let result = if (take == Take::All
            || take == Take::Exactly(1) && count == Some(Amount::Fixed(1)))
            && valid.is_none()
            && to == CardDest::Exile
            && !reveal
            && !looks
        {
            Effect::ExileTop { who, count: count? }
        } else {
            let in_library =
                |d: CardDest| matches!(d, CardDest::LibraryTop | CardDest::LibraryBottom);
            if matches!(who, PlayerRef::Each | PlayerRef::EachOpponent)
                && (take != Take::All || in_library(to) || (in_library(rest) && !rest_random))
            {
                self.block("Dig:each player chooses");
                return None;
            }
            // Another player's cards put onto the battlefield: Forge gives them to their
            // owner; by CR 110.2a it is whoever the card tells to put them there. Only
            // where nothing is chosen (the library's player reveals and puts them, as
            // the engine's text says) is that the owner for sure.
            let battlefield = |d: CardDest| matches!(d, CardDest::Battlefield { .. });
            let theirs = take == Take::All
                && (rest_random || count == Some(Amount::Fixed(1)) || !in_library(rest))
                && !(valid.is_some() && !no_reveal && !reveal);
            if who != PlayerRef::You && (battlefield(to) || battlefield(rest)) && !theirs {
                self.block("Dig:another player's cards onto the battlefield, chosen by you");
                return None;
            }
            Effect::Dig {
                attach_equipment: false,
                note_revealed: root
                    && self.memory
                    && rd.rec.get("RememberRevealed") == Some("True"),
                entry_counters: None,
                who,
                count: count?,
                reveal,
                take,
                // Cards picked for what they are are shown, unless the script says
                // not ("put a card into your hand" needs no proof) — on the way to a
                // hidden zone, where the card says so (CR 701.20; onto the battlefield,
                // into a graveyard or exile they become public by arriving).
                reveal_taken: valid.is_some()
                    && !no_reveal
                    && hidden_dest(to)
                    && self.oracle_reveals(),
                cards: cards?,
                to,
                rest,
                rest_random,
            }
        };
        Some(result)
    }

    pub(super) fn dig_until(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let targeted = rd.rec.get("ValidTgts").is_some();
        let who = if targeted {
            // D-1804. This must be one public reveal, not a
            // series of exiles or a mill instruction.
            if !matches!(rec.get("ValidTgts"), Some("Opponent" | "Player"))
                || rec.get("Valid") != Some("Land")
                || rec.get("RevealedDestination") != Some("Graveyard")
                || rec.get("SubAbility").is_some()
                || !self.oracle_says("reveals cards from the top of their library until")
                || !matches!(
                    (
                        rec.get("FoundDestination"),
                        rec.get("GainControl"),
                        rec.get("Tapped")
                    ),
                    (None, None, None) | (Some("Battlefield"), Some("True"), Some("True"))
                )
            {
                self.block("DigUntil:target");
                return None;
            }
            let i = self.target(rd, chain, false)?;
            Some(PlayerRef::Target(i))
        } else if rec.get("Defined") == Some("Player.EnchantedBy") {
            // D-2563. "That player" refers to the upkeep event. It
            // need not be the Aura's host when the ability resolves.
            if !triggered
                || !self.in_trigger
                || !self.trig.enchanted_player_upkeep
                || !self.oracle_says("upkeep, that player reveals")
                || !self.oracle_says("under your control. that player puts the rest")
                || require_fields(
                    rec,
                    &[
                        ("DB", "DigUntil"),
                        ("Defined", "Player.EnchantedBy"),
                        ("Valid", "Creature"),
                        ("FoundDestination", "Battlefield"),
                        ("RevealedDestination", "Graveyard"),
                        ("GainControl", "True"),
                    ],
                )
                .is_none()
            {
                self.block("DigUntil:expected the upkeep player's creature reveal");
                return None;
            }
            rd.get("Defined");
            Some(PlayerRef::TriggeringPlayer)
        } else {
            self.player(rd, chain, triggered)
        };
        rd.get("ValidDescription");
        // CR 601.2b. XMax is a casting restriction.
        // A later change in player count cannot change X.
        if let Some(bound) = rd.get("XMax") {
            if rec.head() != Some(("SP", "DigUntil"))
                || !self.has_x_cost
                || rec.get("Amount") != Some("X")
                || self.svar(bound) != Some("PlayerCountPlayers$Amount")
            {
                self.block("DigUntil:unsupported X bound");
                return None;
            }
            self.additional.push(AbilityDef::XMaxPlayers);
        }
        let valid = rd.get("Valid").unwrap_or("Card");
        let share_target_type = valid == "Permanent.sharesCardTypeWith Targeted";
        let share_dying_creature_type =
            valid == "Creature.sharesCreatureTypeWith TriggeredCardLKICopy";
        let until = if share_dying_creature_type {
            if !self.in_trigger
                || !self.trig.died
                || self.in_effect
                || self.in_delayed
                || require_fields(
                    rec,
                    &[
                        ("DB", "DigUntil"),
                        ("Valid", valid),
                        ("FoundDestination", "Hand"),
                        ("RevealedDestination", "Library"),
                        ("RevealedLibraryPosition", "-1"),
                        ("RevealRandomOrder", "True"),
                    ],
                )
                .is_none()
            {
                self.block("DigUntil:expected one death and shared creature type");
                return None;
            }
            self.card_alts("Creature", true)
        } else if share_target_type {
            if !matches!(
                chain.effects.as_slice(),
                [Effect::Destroy {
                    what: ObjRef::Target(0)
                }]
            ) || !matches!(chain.targets.as_slice(), [TargetFilter::Permanent(_)])
                || !chain.groups.is_empty()
                || who != Some(PlayerRef::ControllerOf(0))
                || rec.get("FoundDestination") != Some("Battlefield")
                || rec.get("RevealedDestination") != Some("Library")
                || rec.get("RevealedLibraryPosition") != Some("-1")
                || rec.get("RevealRandomOrder") != Some("True")
                || ["Amount", "Shuffle", "Tapped", "SubAbility"]
                    .iter()
                    .any(|k| rec.get(k).is_some())
            {
                self.block("DigUntil:unsupported shared type reveal");
                return None;
            }
            self.card_alts("Permanent", true)
        } else {
            self.resolving_filter(|tx| tx.card_alts(valid, true))
        };
        let count = self.amount(rd.get("Amount").unwrap_or("1"), chain);
        let tapped = rd.get("Tapped").is_some();
        let place = |tx: &mut Self, zone: Option<&str>, pos: Option<&str>| match (zone, pos) {
            (Some("Hand"), None) => Some(CardDest::Hand),
            (Some("Graveyard"), None) => Some(CardDest::Graveyard),
            (Some("Exile"), None) => Some(CardDest::Exile),
            (Some("Battlefield"), None) => Some(CardDest::Battlefield { tapped }),
            (Some("Library"), Some("-1")) => Some(CardDest::LibraryBottom),
            (Some("Library"), None | Some("0")) => Some(CardDest::LibraryTop),
            (z, _) => {
                tx.block(format!("DigUntil:to {}", z.unwrap_or("?")));
                None
            }
        };
        let rest_to = place(
            self,
            rd.get("RevealedDestination"),
            rd.get("RevealedLibraryPosition"),
        );
        let found_to = match rd.get("FoundDestination") {
            None => rest_to,
            Some(z) => place(self, Some(z), rd.get("FoundLibraryPosition")),
        };
        if tapped && !matches!(found_to, Some(CardDest::Battlefield { .. })) {
            self.block("DigUntil:Tapped");
            return None;
        }
        let gain_control = rd.get("GainControl").is_some();
        if gain_control
            && !targeted
            && who != Some(PlayerRef::You)
            && rec.get("Defined") != Some("Player.EnchantedBy")
        {
            self.block("DigUntil:GainControl of another player's cards");
            return None;
        }
        let shuffle = rd.get("Shuffle").is_some();
        let rest_random = rd.get("RevealRandomOrder").is_some();
        let on_decline = match (rd.get("OptionalFoundMove"), rd.get("OptionalNoDestination")) {
            (None, None) => None,
            (Some("True"), dest @ (None | Some("Hand")))
                if who == Some(PlayerRef::You)
                    && matches!(found_to, Some(CardDest::Battlefield { .. }))
                    && rest_to == Some(CardDest::LibraryBottom)
                    && !share_target_type
                    && matches!(
                        (rd.get("Shuffle"), rd.get("RevealRandomOrder")),
                        (Some("True"), None) | (None, Some("True"))
                    )
                    && (dest.is_none() || count == Some(Amount::Fixed(1))) =>
            {
                if dest.is_some() {
                    Some(CardDest::Hand)
                } else {
                    rest_to
                }
            }
            _ => {
                self.block("DigUntil:unsupported optional placement");
                return None;
            }
        };
        let mut found_to = found_to?;
        if let Some(attacking) = rd.get("Attacking") {
            if attacking != "True"
                || !triggered
                || !self.in_trigger
                || count != Some(Amount::Fixed(1))
                || who != Some(PlayerRef::You)
                || valid != "Creature"
                || rec.get("Tapped") != Some("True")
                || found_to != (CardDest::Battlefield { tapped: true })
                || rest_to != Some(CardDest::LibraryBottom)
                || rec.get("RevealRandomOrder") != Some("True")
                || shuffle
                || on_decline.is_some()
                || rec.get("SubAbility").is_some()
                || !self.oracle_says("onto the battlefield tapped and attacking and the rest")
            {
                self.block("DigUntil:unsupported attacking entry");
                return None;
            }
            found_to = CardDest::BattlefieldAttacking {
                fixed_defender: false,
            };
        }
        let result = Effect::DigUntil {
            who: who?,
            on_decline,
            until: until?,
            share_target_type,
            share_dying_creature_type,
            // Gaining control is implicit for your own library.
            gain_control: gain_control && who != Some(PlayerRef::You),
            count: count?,
            found_to,
            rest_to: rest_to?,
            rest_random,
            shuffle,
        };
        Some(result)
    }
}
