//! Track cards playable from exile, including links to the source,
//! who may play them and when permission expires.

use super::{
    Chain, ExileChoice, PrivateGrant, Rd, Record, Tx, card_type, color, mana_letter,
    monarch_condition, positive_keyword_number, require_fields,
};
use card_model::{
    AbilityDef, ActivationZone, AltCost, AltKind, Amount, Body, CardDest, CardType, CardZone,
    CopyWhat, Cost, CounterKind, Effect, Mode, ObjRef, PlayZone, PlayerRef, PlayerRule, Selector,
    Take, TargetFilter, TargetGroup, Trigger, TriggerStep, Who,
};

/// D-2733. A single granted damage trigger lets its controller pay
/// colored costs for the damaged player's face-down top card.
pub(super) fn granted_private_spending(def: &card_model::CardDef) -> bool {
    matches!(
        def.granted.as_slice(),
        [AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(card_model::ObjFilter::This),
                to: card_model::DamageTo::Player(_),
                combat: Some(true),
                ..
            },
            body: Body::Effect(Mode {
                effect: Effect::PrivateDig {
                    library: PlayerRef::TriggeringPlayer,
                    source_controller: false,
                    count: Amount::Fixed(1),
                    permission: card_model::ExilePlay {
                        spend: card_model::ExileSpend::AnyColor,
                        ..
                    },
                    ..
                },
                ..
            }),
            ..
        }]
    )
}

impl<'a> Tx<'a> {
    /// CR 603.2c. The Aura controls neither library nor permission.
    pub(super) fn dealer_exile_play(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || self.optional_trigger
            || self.granting != 0
            || self.in_effect
            || self.in_delayed
            || !self.trig.is_player("TriggeredTarget")
            || !self.trig.it.contains(&"TriggeredSource")
            || !self.trig.combat_source
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("Defined", "TriggeredTarget"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let rule = grant.get("StaticAbilities")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("EffectOwner", "TriggeredSourceController"),
                ("Duration", "EndOfTurn"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", rule),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreColor", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let abilities = self.give(vec![card_model::play_exiled_cards_with_mana(true)]);
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::TriggeringPlayer,
                    count: Amount::Fixed(1),
                })),
                Effect::PlayerLasting {
                    abilities,
                    who: PlayerRef::TriggeringController,
                },
            ]),
        })
    }

    /// CR 611.2a, 702.41. Grant a single cast with a linked
    /// affinity, separate from any other permission to use its card.
    pub(super) fn exile_with_affinity(&mut self, first: &'a Record) -> Option<Mode> {
        let count = first.get("DigNum")?;
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", count),
                ("DestinationZone", "Exile"),
                ("ChangeNum", "All"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let n = positive_keyword_number(count)?;
        let effect = self.sub(grant)?;
        let statics = effect.get("StaticAbilities")?;
        let (permission, affinity) = statics.split_once(',')?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", statics),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(permission.trim())?,
            &[
                ("Mode", "Continuous"),
                ("AffectedZone", "Exile,Stack"),
                ("Affected", "Card.IsRemembered+Artifact+nonLand"),
                ("MayPlay", "True"),
                ("MayPlayLimit", "1"),
            ],
        )?;
        require_fields(
            self.sub(affinity.trim())?,
            &[
                ("Mode", "Continuous"),
                ("AffectedZone", "Stack"),
                ("AddKeyword", "Affinity:Artifact"),
                ("Affected", "Card.CastSa Spell.MayPlaySource"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let affinity = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::artifact_affinity());
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::ExiledArtifactWithAffinity {
                affinity,
            }),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(n),
                })),
                Effect::Lasting {
                    abilities: vec![rule],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// CR 608.2f. One top card and one hit per target, followed by
    /// a separate permission for the whole set. Forge's Any is wider
    /// than the specified list of legal targets, so require both.
    pub(super) fn exile_top_for_target_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let max = first.get("TargetMax")?;
        let dig = first.get("RepeatSubAbility")?;
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("ValidTgts", "Any"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("RepeatSubAbility", dig),
                ("RepeatTargeted", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let (players, objects) = self
            .svar(max)?
            .strip_prefix("SVar$")?
            .split_once("/Plus.")?;
        if self.svar(players)? != "PlayerCountPlayers$Amount"
            || self.svar(objects)? != "Count$Valid Creature,Planeswalker"
            || !self.oracle_says("target creatures, planeswalkers, and/or players")
        {
            return None;
        }
        let dig = self.sub(dig)?;
        let hit = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("ImprintRevealed", "True"),
                ("Reveal", "True"),
                ("SubAbility", hit),
            ],
        )?;
        let hit = self.sub(hit)?;
        let clear = hit.get("SubAbility")?;
        let amount = hit.get("NumDmg")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Remembered"),
                ("NumDmg", amount),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(amount)? != "Imprinted$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        let grant = self.sub(grant)?;
        let rule = grant.get("StaticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("Duration", "UntilTheEndOfYourNextTurn"),
                ("RememberObjects", "ValidExile Card.ExiledWithSource"),
                ("ForgetOnMoved", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ],
        )?;
        let permission = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::play_exiled_cards());
        Some(Mode::exile_top_for_target_damage(permission))
    }

    /// CR 400.7j. Only the permanent actually exiled as the price
    /// can be played. Ordinary costs, timing and land limits apply.
    pub(super) fn play_face_down_exile(&mut self, first: &'a Record) -> Option<AbilityDef> {
        let play = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", "Exile<1/Permanent.faceDown>"),
                ("RememberObjects", "ExiledCards"),
                ("StaticAbilities", play),
                ("ExileOnMoved", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let permission = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::play_exiled_cards());
        Some(card_model::play_face_down_exile(permission))
    }

    /// D-872. The same announcement must set the additional hand
    /// payment and its multiplier. Neither static line stands alone.
    pub(super) fn exile_discount(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let [raise, reduce] = self.face.statics.as_slice() else {
            return None;
        };
        if self.face.abilities.len() != 1
            || rd.get("Cost").is_some()
            || rd.get("Announce") != Some("Exiled")
            || self.face.svars.get("Exiled")?.as_str() != "Number$0"
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        self.used_svars.insert("Exiled".into());
        rd.get("AnnounceTitle");
        let cost = raise.get("Cost")?;
        require_fields(
            raise,
            &[
                ("Mode", "RaiseCost"),
                ("ValidCard", "Card.Self"),
                ("Type", "Spell"),
                ("Cost", cost),
                ("EffectZone", "All"),
            ],
        )?;
        let args = cost.strip_prefix("ExileFromHand<")?.strip_suffix('>')?;
        if args.contains(['<', '>']) {
            return None;
        }
        let (amount, filter) = args.split_once('/')?;
        let hue = color(filter.split('/').next()?.strip_prefix("Card.")?)?;
        if amount == "X" || self.svar(amount)? != "SVar$Exiled" {
            return None;
        }
        let cut = reduce.get("Amount")?;
        require_fields(
            reduce,
            &[
                ("Mode", "ReduceCost"),
                ("ValidCard", "Card.Self"),
                ("Type", "Spell"),
                ("Amount", cut),
                ("EffectZone", "All"),
                ("Relative", "True"),
                ("Secondary", "True"),
            ],
        )?;
        let each = self
            .svar(cut)?
            .strip_prefix("SVar$")?
            .strip_prefix(amount)?
            .strip_prefix("/Times.")?
            .parse::<u32>()
            .ok()?;
        (each > 0).then_some(AbilityDef::ExileDiscount { color: hue, each })
    }

    /// D-2468. Require both ends of the private exile link. The
    /// other mode is translated by the normal modal instruction path.
    pub(super) fn private_linked_play(
        &mut self,
        first: &'a Record,
        triggered: bool,
    ) -> Option<Mode> {
        let ([entry], [activation]) = (
            self.face.triggers.as_slice(),
            self.face.abilities.as_slice(),
        ) else {
            return None;
        };
        let hide = entry.get("Execute")?;
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", hide),
            ],
        )?;
        let choices = activation.get("Choices")?;
        require_fields(
            activation,
            &[
                ("AB", "Charm"),
                ("Cost", activation.get("Cost")?),
                ("Choices", choices),
            ],
        )?;
        let (grant, other) = choices.split_once(',')?;
        if other.contains(',') || other == grant || other.is_empty() {
            return None;
        }
        let dig = self.sub(hide)?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("Defined", "Opponent"),
                ("DestinationZone", "Exile"),
                ("ExileFaceDown", "True"),
                ("WithMayLook", "True"),
            ],
        )?;
        let effect = self.sub(grant)?;
        let rule = effect.get("StaticAbilities")?;
        require_fields(effect, &[("DB", "Effect"), ("StaticAbilities", rule)])?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
                ("Affected", "Card.ExiledWithEffectSource"),
                ("AffectedZone", "Exile"),
                ("MayPlayLimit", "1"),
            ],
        )?;
        let effect = if triggered && core::ptr::eq(dig, first) {
            Effect::ExileOpponentsTopPrivately
        } else if !triggered && core::ptr::eq(effect, first) {
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::ExileChoice(card_model::ExileChoice::LinkedCard),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            }));
            Effect::Lasting {
                abilities: vec![index],
                about: None,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            }
        } else {
            return None;
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    // D-1543. Validate both ends. The controller may inspect the card
    // immediately but the Class must grant the play rule separately.
    pub(super) fn class_exile_pair(&self) -> Option<(&'a Record, &'a Record)> {
        let [hit] = self.face.triggers.as_slice() else {
            return None;
        };
        let name = hit.get("Execute")?;
        require_fields(
            hit,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Creature.YouCtrl"),
                ("ValidTarget", "Player"),
                ("CombatDamage", "True"),
                ("Execute", name),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let find = |name: &str| {
            self.records
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, r)| r)
        };
        let dig = find(name)?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Defined", "TriggeredTarget"),
                ("DestinationZone", "Exile"),
                ("ExileFaceDown", "True"),
                ("WithMayLook", "True"),
                ("ChangeNum", "All"),
            ],
        )?;
        let name = self
            .face
            .keywords
            .iter()
            .find_map(|s| s.strip_prefix("Class:3:"))?
            .split_once(':')?
            .1
            .strip_prefix("AddStaticAbility$")?
            .trim();
        let rule = find(name)?;
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("EffectZone", "Battlefield"),
                ("Affected", "Card.ExiledWithSource"),
                ("AffectedZone", "Exile"),
                ("Secondary", "True"),
            ],
        )?;
        // As in D-1830, the Oracle wording limits this broader Forge flag.
        self.oracle_says("mana of any color to cast those spells")
            .then_some((dig, rule))
    }

    /// D-873. Exactly one mandatory search, followed by both private
    /// permissions on that result and no other enduring instruction.
    pub(super) fn search_exile_play(&mut self, first: &'a Record) -> Option<Mode> {
        let grant = first.get("SubAbility")?;
        let mut search = vec![
            ("Origin", "Library"),
            ("Destination", "Exile"),
            ("ChangeType", "Card"),
            ("ChangeNum", "1"),
            ("ExileFaceDown", "True"),
            ("RememberChanged", "True"),
            ("SubAbility", grant),
        ];
        let (library, targets) = if first.head() == Some(("SP", "ChangeZone")) {
            search.extend([("SP", "ChangeZone"), ("ValidTgts", "Opponent")]);
            (PlayerRef::Target(0), vec![TargetFilter::Opponent])
        } else {
            search.extend([("DB", "ChangeZone"), ("Mandatory", "True")]);
            (PlayerRef::You, Vec::new())
        };
        require_fields(first, &search)?;
        if self.private_play_rule(grant, PrivateGrant::Search)? != card_model::ExilePlay::default()
        {
            return None;
        }
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::SearchExilePlay { library },
        })
    }

    /// D-873–874. A dig with WithMayLook already grants the look.
    pub(super) fn private_play_rule(
        &mut self,
        grant: &str,
        origin: PrivateGrant,
    ) -> Option<card_model::ExilePlay> {
        use card_model::ExileSpend;
        let source_controller = matches!(
            origin,
            PrivateGrant::Combat {
                source_controller: true
            }
        );
        let effect = self.sub(grant)?;
        let rule = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        let mut link = vec![
            ("DB", "Effect"),
            (
                "RememberObjects",
                if matches!(
                    origin,
                    PrivateGrant::Combat { .. }
                        | PrivateGrant::Active
                        | PrivateGrant::ControlledDig
                ) {
                    "RememberedCard"
                } else {
                    "Remembered"
                },
            ),
            ("StaticAbilities", rule),
            ("Duration", "Permanent"),
            ("ForgetOnMoved", "Exile"),
            ("SubAbility", clear),
        ];
        if source_controller {
            link.push(("EffectOwner", "TriggeredSourceController"));
        }
        require_fields(effect, &link)?;
        let bottom = origin == PrivateGrant::OpponentBottom;
        let rule = if bottom {
            // D-1830. Looking applies to every card. The restriction
            // on spell types is applied separately, when casting.
            let (look, cast) = rule.split_once(',')?;
            require_fields(
                self.sub(look)?,
                &[
                    ("Mode", "Continuous"),
                    ("MayLookAt", "You"),
                    ("Affected", "Card.IsRemembered"),
                    ("AffectedZone", "Exile"),
                ],
            )?;
            self.sub(cast)?
        } else {
            self.sub(rule)?
        };
        let affected = rule.get("Affected")?;
        let cast_only = match affected {
            "Card.IsRemembered" => false,
            "Card.IsRemembered+nonLand" => true,
            "Creature.IsRemembered" if origin == PrivateGrant::OwnDig => true,
            "Card.IsRemembered+Permanent+nonLand" if bottom => true,
            _ => return None,
        };
        let mut fields = vec![
            ("Mode", "Continuous"),
            ("MayPlay", "True"),
            ("Affected", affected),
            ("AffectedZone", "Exile"),
        ];
        let requires_control = if origin == PrivateGrant::ControlledDig {
            let check = rule.get("CheckSVar")?;
            let kind = self
                .svar(check)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".YouCtrl")?;
            fields.push(("CheckSVar", check));
            Some(card_model::CreatureType::named(kind)?)
        } else {
            None
        };
        if source_controller || origin == PrivateGrant::Search {
            fields.push(("MayLookAt", "You"));
        }
        if let Some(label) = rule.get("Secondary") {
            // Secondary on a static ability only affects display.
            // An own-library Dig may supply a prose label.
            fields.push((
                "Secondary",
                if origin == PrivateGrant::OwnDig && !label.is_empty() {
                    label
                } else {
                    "True"
                },
            ));
        }
        let spend = if rule.get("MayPlayIgnoreType").is_some() {
            fields.push(("MayPlayIgnoreType", "True"));
            // D-1830, D-2733. These scripts have a broader flag than
            // the printed permission. Color excludes colorless.
            if (bottom && self.oracle_says("mana of any color to cast those spells"))
                || (origin == PrivateGrant::SelfHit
                    && self.oracle_says("mana of any color to cast that spell"))
            {
                ExileSpend::AnyColor
            } else {
                ExileSpend::AnyType
            }
        } else if rule.get("MayPlayIgnoreColor").is_some() {
            fields.push(("MayPlayIgnoreColor", "True"));
            ExileSpend::AnyColor
        } else {
            ExileSpend::Normal
        };
        require_fields(rule, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(card_model::ExilePlay {
            cast_only,
            spend,
            creature_only: affected == "Creature.IsRemembered",
            requires_control,
            permanent_only: affected == "Card.IsRemembered+Permanent+nonLand",
        })
    }

    /// D-966. The named target becomes a new card in exile.
    /// "Cast" restricts the grant to spell faces.
    pub(super) fn exile_for_owner_cast(
        &mut self,
        first: &'a Record,
        effect: &'a Record,
    ) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || !self.oracle_says("its owner may cast it")
        {
            return None;
        }
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Battlefield"),
            ("Destination", "Exile"),
            ("ValidTgts", first.get("ValidTgts")?),
            ("SubAbility", first.get("SubAbility")?),
        ];
        if let Some(min @ ("0" | "1")) = first.get("TargetMin") {
            fields.push(("TargetMin", min));
        }
        if first.get("TargetMax").is_some() {
            fields.push(("TargetMax", "1"));
        }
        require_fields(first, &fields)?;
        let play = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Targeted"),
                ("StaticAbilities", play),
                ("ForgetOnMoved", "Exile"),
                ("EffectOwner", "TargetedOwner"),
                ("Duration", "Permanent"),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let mut chain = Chain::default();
        let target = self.target(&Rd::new(first, "ChangeZone"), &mut chain, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature] | [TargetFilter::Permanent(_)]
        ) {
            return None;
        }
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::exiled_owner_cast());
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
                })),
                Effect::OwnerCastNoted { rule },
            ]),
        })
    }

    /// D-1803. The opponent exiles cards. The effect controller may
    /// cast the nonland later this turn, at its normal timing.
    pub(super) fn nonland_this_turn(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says(
                "exiles cards from the top of their library until they exile a nonland card",
            )
        {
            return None;
        }
        let (head, "DigUntil") = first.head()? else {
            return None;
        };
        let effect = first.get("SubAbility")?;
        let mut fields = vec![
            (head, "DigUntil"),
            ("ValidTgts", "Opponent"),
            ("Valid", "Card.nonLand"),
            ("FoundDestination", "Exile"),
            ("RevealedDestination", "Exile"),
            ("RememberFound", "True"),
            ("SubAbility", effect),
        ];
        match head {
            "AB" if self.permanent() && self.from_zone == ActivationZone::Battlefield => {
                fields.push(("Cost", first.get("Cost")?));
                if first.get("Planeswalker").is_some() {
                    fields.push(("Planeswalker", "True"));
                }
            }
            "SP" if self.in_spell => {}
            _ => return None,
        }
        require_fields(first, &fields)?;
        let effect = self.sub(effect)?;
        let rule = effect.get("StaticAbilities")?;
        let clean = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::WithoutManaCost(card_model::FreeCast::Exile { lands: false }),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ExileForCast(card_model::ExileForCast::OpponentNonland),
                Effect::Lasting {
                    abilities: vec![index],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// D-2240. The strict comparison is on the spell, after the
    /// first nonland card has reached exile. A successful cast
    /// leaves no exiled match for the fallback or cleanup.
    pub(super) fn land_bound_nonland_cast(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{BasicLandType, ExileForCast, ExiledSpellLimit};
        if self.in_effect || self.in_delayed || self.granting != 0 || self.permanent() {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DigUntil"),
                ("Valid", "Card.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("SubAbility", next),
                ("NoPutDesc", "True"),
            ],
        )?;
        let cast = self.sub(next)?;
        let valid = cast.get("ValidSA")?;
        let hand = cast.get("SubAbility")?;
        require_fields(
            cast,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("ValidSA", valid),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("SubAbility", hand),
            ],
        )?;
        let var = valid.strip_prefix("Spell.cmcLT")?;
        let kind = BasicLandType::named(
            self.svar(var)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".YouCtrl")?,
        )?;
        let rest = self.sub(hand)?;
        let clear = rest.get("SubAbility")?;
        require_fields(
            rest,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
                ("Defined", "Remembered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileForCast(ExileForCast::FirstNonland(
                ExiledSpellLimit::BelowControlledLands(kind),
            )),
        })
    }

    /// D-1228. ValidSA restricts the spell, independently of the
    /// first nonland card that ends the search.
    fn nonland_cast(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{ExileForCast, ExiledSpellLimit};
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "DigUntil"),
            ("Valid", "Card.nonLand"),
            ("FoundDestination", "Exile"),
            ("RevealedDestination", "Exile"),
            ("RememberFound", "True"),
            ("SubAbility", next),
        ];
        let damaged = first.get("Defined") == Some("TriggeredTarget");
        if damaged {
            fields.push(("Defined", "TriggeredTarget"));
        }
        require_fields(first, &fields)?;
        let cast = self.sub(next)?;
        if damaged {
            // CR 608.2g. Only casting is optional. The damaged player
            // always completes the exile sequence first.
            if self.optional_trigger || !self.trig.is_player("TriggeredTarget") {
                return None;
            }
            let end = cast.get("SubAbility")?;
            require_fields(
                cast,
                &[
                    ("DB", "Play"),
                    ("Defined", "Remembered"),
                    ("ValidZone", "Exile"),
                    ("Valid", "Card.nonLand+IsRemembered"),
                    ("ValidSA", "Spell"),
                    ("PlayCost", "PayLife<ConvertedManaCost>"),
                    ("Optional", "True"),
                    ("SubAbility", end),
                ],
            )?;
            require_fields(
                self.sub(end)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ExileForCast(ExileForCast::DamagedPlayerNonlandForLife {
                    price: self.resolving_life_price()?,
                }),
            });
        }
        if cast.head() == Some(("DB", "PutCounter")) {
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ExileForCast(ExileForCast::SuspendNonland(
                    self.suspend_time(cast)?,
                )),
            });
        }
        let valid = cast.get("ValidSA")?;
        let hand = cast.get("SubAbility")?;
        if cast.get("PlayCost").is_some() {
            require_fields(
                cast,
                &[
                    ("DB", "Play"),
                    ("Defined", "Remembered"),
                    ("ValidSA", "Spell"),
                    ("PlayCost", "Discard<1/Card>"),
                    ("Optional", "True"),
                    ("SubAbility", hand),
                ],
            )?;
            require_fields(
                self.sub(hand)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ExileForCast(ExileForCast::DiscardForNonland),
            });
        }
        require_fields(
            cast,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("ValidSA", valid),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("ForgetPlayed", "True"),
                ("SubAbility", hand),
            ],
        )?;
        let test = valid.strip_prefix("Spell.cmcLE")?;
        let limit = if let Ok(max) = test.parse::<u32>() {
            ExiledSpellLimit::Fixed(max)
        } else if self.svar(test)? == "Count$LifeYouGainedThisTurn" {
            ExiledSpellLimit::LifeGainedThisTurn
        } else {
            return None;
        };
        let rest = self.sub(hand)?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Exile"),
            ("Destination", "Hand"),
            ("Defined", "Remembered"),
            ("ForgetChanged", "True"),
        ];
        if let Some(words) = rest.get("ConditionDescription") {
            fields.push(("ConditionDescription", words));
        }
        require_fields(rest, &fields)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileForCast(ExileForCast::FirstNonland(limit)),
        })
    }

    /// D-1205, D-2258. Exile through a matching card. An immediate
    /// permission may include other legal faces (CR 601.3e, 712.8b).
    /// Suspend instead tracks the matching card in exile.
    pub(super) fn exile_for_cast(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::ExileForCast::*;
        if !self.permanent() || self.in_delayed || self.in_effect || self.granting != 0 {
            return None;
        }
        if self.in_trigger && first.get("Valid") == Some("Card.nonLand") {
            return self.nonland_cast(first);
        }
        if first.head() == Some(("AB", "DigUntil"))
            && first.get("Valid") == Some("Card.nonLand")
            && self.from_zone == ActivationZone::Battlefield
        {
            // D-1883. CheckSVar is also verified by the ordinary
            // activation guard, independently of this effect.
            let play = first.get("SubAbility")?;
            let mut fields = vec![
                ("AB", "DigUntil"),
                ("Cost", first.get("Cost")?),
                ("Valid", "Card.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("SubAbility", play),
            ];
            if first.get("NoPutDesc").is_some() {
                fields.push(("NoPutDesc", "True"));
            }
            if let Some(guard) = first.get("CheckSVar") {
                fields.push(("CheckSVar", guard));
            }
            require_fields(first, &fields)?;
            let cast = self.sub(play)?;
            let end = cast.get("SubAbility")?;
            require_fields(
                cast,
                &[
                    ("DB", "Play"),
                    ("Defined", "Remembered"),
                    ("ValidSA", "Spell"),
                    ("WithoutManaCost", "True"),
                    ("Optional", "True"),
                    ("SubAbility", end),
                ],
            )?;
            require_fields(
                self.sub(end)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ExileForCast(FreeFirstNonland),
            });
        }
        if !self.oracle_says("you may cast that card without paying its mana cost") {
            return None;
        }
        let play = first.get("SubAbility")?;
        let valid = first.get("Valid")?;
        let (head, "DigUntil") = first.head()? else {
            return None;
        };
        let mut fields = vec![
            (head, "DigUntil"),
            ("Valid", valid),
            ("FoundDestination", "Exile"),
            ("RevealedDestination", "Exile"),
            ("SubAbility", play),
        ];
        // D-2010. The damaged player can use one shared list or
        // separate lists for the hit and the rest. Verify the same
        // convention all the way through the return and cleanup.
        let shared = head == "DB"
            && valid == "Instant,Sorcery"
            && first.get("RememberRevealed") == Some("True");
        let rule = match (head, valid, first.get("Defined")) {
            ("AB", "Instant,Sorcery", None) if self.from_zone == ActivationZone::Battlefield => {
                fields.extend([
                    ("Cost", first.get("Cost")?),
                    ("ValidTgts", "Opponent"),
                    ("RememberFound", "True"),
                    ("RememberRevealed", "True"),
                ]);
                TargetOpponent
            }
            ("DB", "Instant,Sorcery", Some("TriggeredTarget"))
                if self.trig.is_player("TriggeredTarget") =>
            {
                fields.extend([
                    ("Defined", "TriggeredTarget"),
                    ("RememberFound", "True"),
                    (
                        if shared {
                            "RememberRevealed"
                        } else {
                            "ImprintRevealed"
                        },
                        "True",
                    ),
                ]);
                DamagedPlayer
            }
            ("DB", word, Some("You"))
                if let Some(test) = word.strip_prefix("Card.nonLand+Legendary+cmcLT")
                    && self.svar(test)? == "TriggeredCard$CardManaCost" =>
            {
                fields.extend([
                    ("Defined", "You"),
                    ("ImprintFound", "True"),
                    ("RememberRevealed", "True"),
                ]);
                LowerLegendary
            }
            _ => return None,
        };
        require_fields(first, &fields)?;
        let play = self.sub(play)?;
        let next = play.get("SubAbility")?;
        let mut cast = vec![
            ("DB", "Play"),
            ("WithoutManaCost", "True"),
            ("Optional", "True"),
            ("SubAbility", next),
        ];
        match rule {
            TargetOpponent => cast.extend([
                ("Defined", "Remembered"),
                ("ValidSA", "Spell.Instant,Spell.Sorcery"),
                ("ForgetPlayed", "True"),
            ]),
            DamagedPlayer => {
                cast.extend([
                    ("ValidZone", "Exile"),
                    ("Valid", "Instant.IsRemembered,Sorcery.IsRemembered"),
                    ("ValidSA", "Spell"),
                ]);
                if shared {
                    cast.extend([
                        ("Defined", "Remembered"),
                        ("RememberObjects", "Remembered"),
                        ("ForgetPlayed", "True"),
                    ]);
                }
            }
            LowerLegendary => cast.extend([("Defined", "Imprinted"), ("ValidSA", "Spell")]),
            EachOpponent(_)
            | FirstNonland(_)
            | ShuffleEachThenNonland
            | OpponentNonland
            | DiscardForNonland
            | SuspendNonland(_)
            | DamagedPlayerNonlandForLife { .. }
            | FreeFirstNonland => {
                return None;
            }
        }
        require_fields(play, &cast)?;
        let rest = self.sub(next)?;
        let clear = rest.get("SubAbility")?;
        require_fields(
            rest,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                (
                    "ChangeType",
                    if rule == DamagedPlayer && !shared {
                        "Card.IsImprinted,Card.IsRemembered"
                    } else {
                        "Card.IsRemembered"
                    },
                ),
                ("LibraryPosition", "-1"),
                ("RandomOrder", "True"),
                ("SubAbility", clear),
            ],
        )?;
        let mut end = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
        if rule != TargetOpponent && !shared {
            end.push(("ClearImprinted", "True"));
        }
        require_fields(self.sub(clear)?, &end)?;
        Some(Mode {
            targets: if rule == TargetOpponent {
                vec![TargetFilter::Opponent]
            } else {
                vec![]
            },
            groups: vec![],
            effect: Effect::ExileForCast(rule),
        })
    }

    /// D-1204. One shared group of damage recipients, not one
    /// trigger per source. The spend rule covers colors only.
    pub(super) fn damaged_opponent_exiles(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || self.trig.amount != Some("TriggeredPlayersTargets$Amount")
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || !self.oracle_says("as though it were mana of any color")
            || !self.oracle_says("play those cards this turn")
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("Defined", "TriggeredTargets"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let rule = grant.get("StaticAbilities")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("EffectOwner", "You"),
                ("StaticAbilities", rule),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted
            .push(card_model::play_exiled_cards_with_mana(true));
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileDamagedTop)),
                Effect::Lasting {
                    abilities: vec![index],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// D-1203. One group of copies with a specific defender for
    /// each, and one delayed trigger about the resulting tokens.
    pub(super) fn linked_attackers(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("ChangeZoneTable", "True"),
                ("RepeatSubAbility", name),
            ],
        )?;
        let copies = self.sub(name)?;
        require_fields(
            copies,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "ValidExile Card.ExiledWithSource"),
                ("TokenTapped", "True"),
                ("TokenAttacking", "RememberedPlayer"),
                ("AtEOT", "YourSacrifice"),
            ],
        )?;
        let create = Effect::CopyPermanent {
            what: CopyWhat::LinkedPerOpponent,
            count: Amount::Fixed(1),
            except: vec![],
            gains: vec![],
            tapped: true,
            attacking: true,
        };
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: self.at_end_of_turn(create, "Sacrifice", TriggerStep::EndStep, Who::You),
        })
    }

    /// D-1201. The permanent play permission covers just the new
    /// card. The monarch's price concerns the source's entire group.
    pub(super) fn free_linked_spell(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || !self.oracle_says("mana of any type can be spent")
            || !self.oracle_says("cast a spell from among cards exiled with")
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Defined", "Targeted"),
                ("ValidTgts", "Opponent"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let ordinary = self.sub(next)?;
        let play = ordinary.get("StaticAbilities")?;
        let clear = ordinary.get("SubAbility")?;
        require_fields(
            ordinary,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "RememberedCard"),
                ("StaticAbilities", play),
                ("SubAbility", clear),
                ("ForgetOnMoved", "Exile"),
                ("Duration", "Permanent"),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let clear = self.sub(clear)?;
        let next = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let free = grant.get("StaticAbilities")?;
        let value = grant.get("ConditionCheckSVar")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("Duration", "UntilEndOfTurn"),
                ("StaticAbilities", free),
                (
                    "RememberObjects",
                    "ValidExile Card.ExiledWithSource+nonLand",
                ),
                ("ConditionCheckSVar", value),
                ("ConditionSVarCompare", "GE1"),
            ],
        )?;
        if self.svar(value)? != "Count$Monarch.1.0" {
            return None;
        }
        require_fields(
            self.sub(free)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
                ("MayPlayLimit", "1"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        let price = rule.checked_add(1)?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::PlayThose {
                zone: PlayZone::Exile,
                or_exile: false,
                cards: vec![],
                any_type: true,
                any_color: false,
                colorless_as_color: false,
            },
            only_if: None,
        });
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::ExileChoice(card_model::ExileChoice::LinkedSpell),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        let lasting = |index, about, until_end_of_turn| Effect::Lasting {
            abilities: vec![index],
            about,
            until_end_of_turn,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        };
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Imprint(Box::new(Effect::ExileTop {
                    who: PlayerRef::Target(0),
                    count: Amount::Fixed(1),
                })),
                lasting(rule, Some(ObjRef::Noted), false),
                Effect::If {
                    test: monarch_condition(Who::You),
                    then: Box::new(lasting(price, None, true)),
                },
            ]),
        })
    }

    /// D-1229. The first loop selects from each graveyard. The
    /// last loop reads owners of spells actually cast, after all choices.
    pub(super) fn cast_for_owner_loss(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || !self.oracle_says("cast any number of spells")
            || !self.oracle_says("owns a spell you cast this way")
        {
            return None;
        }
        let pick = first.get("RepeatSubAbility")?;
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("RepeatSubAbility", pick),
                ("SubAbility", exile),
            ],
        )?;
        require_fields(
            self.sub(pick)?,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "You"),
                ("Choices", "Card.ControlledBy Remembered"),
                ("ChoiceZone", "Graveyard"),
                ("Mandatory", "True"),
                ("AtRandom", "True"),
                ("RememberChosen", "True"),
            ],
        )?;
        let exile = self.sub(exile)?;
        let play = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ChangeType", "Card.IsRemembered"),
                ("RememberChanged", "True"),
                ("SubAbility", play),
            ],
        )?;
        let play = self.sub(play)?;
        let after = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered+nonLand"),
                ("ValidZone", "Exile"),
                ("ValidSA", "Spell"),
                ("Controller", "You"),
                ("WithoutManaCost", "True"),
                ("Amount", "All"),
                ("ImprintPlayed", "True"),
                ("Optional", "True"),
                ("SubAbility", after),
            ],
        )?;
        let after = self.sub(after)?;
        let loss = after.get("RepeatSubAbility")?;
        let clear = after.get("SubAbility")?;
        require_fields(
            after,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "ImprintedOwner"),
                ("RepeatSubAbility", loss),
                ("SubAbility", clear),
            ],
        )?;
        let loss = self.sub(loss)?;
        let amount = loss.get("LifeAmount")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "Remembered"),
                ("LifeAmount", amount),
            ],
        )?;
        if self.svar(amount)? != "Count$ValidAll Card.IsImprinted+OwnedBy Remembered$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let pick = Effect::ChooseCards {
            who: PlayerRef::EachOpponent,
            from: CardZone::Graveyard,
            cards: Vec::new(),
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Random,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(pick)),
                Effect::PlayNow {
                    from: card_model::PlaySource::ExiledOwnerLoss,
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: None,
                },
            ]),
        })
    }

    /// D-972. The exiled group supports both a casting permission
    /// and an independent delayed trigger. Forge's command-zone
    /// tracker can persist after the turn, the permission cannot.
    pub(super) fn cast_exiled_graveyards(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || self.permanent()
            || !self.oracle_says("cast spells from among those cards this turn")
            || !self.oracle_says("as though it were mana of any type")
        {
            return None;
        }
        let give = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZoneAll"),
                ("Defined", "Player.Opponent"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ChangeType", "Card"),
                ("RememberChanged", "True"),
                ("SubAbility", give),
            ],
        )?;
        let effect = self.sub(give)?;
        let play = effect.get("StaticAbilities")?;
        let delay = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("Duration", "Permanent"),
                ("StaticAbilities", play),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", delay),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("Affected", "Card.nonLand+IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let later = self.sub(delay)?;
        let back = later.get("Execute")?;
        let end = later.get("SubAbility")?;
        require_fields(
            later,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", back),
                ("RememberObjects", "RememberedLKI"),
                ("IsPresent", "Card.IsTriggerRemembered"),
                ("PresentZone", "Exile"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(back)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Graveyard"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
            ],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        let ability = rule.checked_add(1)?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::PlayThose {
                zone: PlayZone::Exile,
                or_exile: false,
                cards: vec![Selector {
                    not_types: vec![CardType::Land],
                    ..Selector::default()
                }],
                any_type: true,
                any_color: false,
                colorless_as_color: false,
            },
            only_if: None,
        });
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::EndStepIfStillExiled,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Graveyard,
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below: 0,
                },
            }),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileGraveyard {
                    who: PlayerRef::EachOpponent,
                })),
                Effect::Lasting {
                    abilities: vec![rule],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
                Effect::DelayedTrigger {
                    ability,
                    window: card_model::DelayWindow::Next,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: false,
                    every_time: false,
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            ]),
        })
    }

    /// D-2231. The imprinted object is local to this resolution.
    /// Only a completed cast of its copy satisfies the next condition.
    pub(super) fn exile_for_paid_copy(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect || self.in_delayed {
            return None;
        }
        let play = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ValidTgts", first.get("ValidTgts")?),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("Imprint", "True"),
                ("SubAbility", play),
            ],
        )?;
        let offer = self.sub(play)?;
        let next = offer.get("SubAbility")?;
        require_fields(
            offer,
            &[
                ("DB", "Play"),
                ("ValidZone", "Exile"),
                ("Valid", "Card.IsImprinted"),
                ("CopyCard", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("RememberPlayed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let loss = self.sub(next)?;
        let n = loss.get("LifeAmount")?;
        let amount = positive_keyword_number(n)?;
        let clear = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", clear),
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
        let mut chain = Chain::default();
        let target = self.target_slots(&Rd::new(first, "ChangeZone"), &mut chain, true)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::CardInGraveyard { .. }]
        ) {
            return None;
        }
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
                })),
                Effect::PlayNow {
                    from: card_model::PlaySource::ExiledCopyThenLoss(amount),
                    cast_only: true,
                    spells: Vec::new(),
                    free: false,
                    optional: true,
                    count: Some(1),
                },
            ]),
        })
    }

    /// D-891. CR 400.7, 611.2a. This local imprint is consumed
    /// once and cleared. Only the resolved permission keeps the
    /// object that actually arrived in exile.
    pub(super) fn exile_graveyard_to_play(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect || self.in_delayed || !self.oracle_says("you may play") {
            return None;
        }
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ValidTgts", first.get("ValidTgts")?),
                ("Imprint", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let effect = self.sub(grant)?;
        let permit = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", permit),
                ("ForgetOnMoved", "Exile"),
                ("RememberObjects", "Imprinted"),
                ("Duration", "Permanent"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        require_fields(
            self.sub(permit)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ],
        )?;
        let mut chain = Chain::default();
        let target = self.target(&Rd::new(first, "ChangeZone"), &mut chain, true)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::CardInGraveyard { .. }]
        ) {
            return None;
        }
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::PlayThose {
                zone: PlayZone::Exile,
                or_exile: false,
                cards: vec![],
                any_type: false,
                any_color: false,
                colorless_as_color: false,
            },
            only_if: None,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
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

    /// D-957. The land may enter during resolution. For the other
    /// cards each type has a separate use through the end of this turn.
    pub(super) fn exiled_spell_types(&mut self, first: &'a Record) -> Option<Mode> {
        let dig = first.get("DigNum")?;
        let count = dig.parse::<u32>().ok().filter(|&n| n > 0)?;
        let land = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Dig"),
                ("Defined", "You"),
                ("DigNum", dig),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", land),
            ],
        )?;
        let land = self.sub(land)?;
        let effect = land.get("SubAbility")?;
        require_fields(
            land,
            &[
                ("DB", "ChangeZone"),
                ("Hidden", "True"),
                ("ChangeType", "Land.IsRemembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("ForgetChanged", "True"),
                ("SubAbility", effect),
            ],
        )?;
        let effect = self.sub(effect)?;
        let rules = effect.get("StaticAbilities")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "RememberedCard"),
                ("StaticAbilities", rules),
                ("SubAbility", cleanup),
                ("ForgetOnMoved", "Exile"),
            ],
        )?;
        let mut types = Vec::new();
        for name in rules.split(',') {
            let rule = self.sub(name.trim())?;
            let ty = rule.get("MayPlayText")?;
            let kind = card_type(ty)?;
            require_fields(
                rule,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", &format!("{ty}.YouCtrl+IsRemembered")),
                    ("MayPlay", "True"),
                    ("MayPlayWithoutManaCost", "True"),
                    ("MayPlayLimit", "1"),
                    ("MayPlayText", ty),
                    ("AffectedZone", "Exile"),
                ],
            )?;
            types.push(kind);
        }
        types.sort_unstable();
        if types != CardType::SPELL_TYPES {
            return None;
        }
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut abilities = Vec::new();
        for kind in types {
            abilities.push(u16::try_from(self.granted.len()).ok()?);
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::ExileChoice(card_model::ExileChoice::SpellType(kind)),
                cost: Cost::default(),
                own_mana: false,
                only_if: None,
            }));
        }
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(count),
                })),
                Effect::PutOneExiledLand,
                Effect::Lasting {
                    abilities,
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    pub(super) fn previous_play_effect(rec: &Record) -> bool {
        rec.head() == Some(("AB", "ChangeZone"))
            && rec.get("Origin") == Some("Command")
            && rec.get("Defined") == Some("Imprinted")
            && rec.get("Destination") == Some("Exile")
    }

    /// D-1202. The host clears a private pointer on departure.
    /// The permission itself continues (CR 113.7a, 400.7).
    pub(super) fn play_cleanup(&mut self) -> Option<usize> {
        let face = self.face;
        let mut choices = face.triggers.iter().enumerate().filter(|(_, r)| {
            r.get("Origin") == Some("Battlefield")
                && r.get("ValidCard") == Some("Card.Self")
                && r.get("Execute").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, v)| n == name && v.head() == Some(("DB", "Cleanup")))
                })
        });
        let (index, t) = choices.next()?;
        if choices.next().is_some()
            || face
                .abilities
                .iter()
                .filter(|r| Self::previous_play_effect(r))
                .count()
                != 1
        {
            return None;
        }
        let action = t.get("Execute")?;
        require_fields(
            t,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", action),
            ],
        )?;
        require_fields(
            self.sub(action)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        Some(index)
    }

    pub(super) fn play_latest_exile(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.oracle_says("until you exile another card with") {
            return None;
        }
        self.play_cleanup()?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChangeZone"),
                ("Cost", first.get("Cost")?),
                ("Defined", "Imprinted"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("SubAbility", next),
            ],
        )?;
        let clear = self.sub(next)?;
        let next = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
                ("SubAbility", next),
            ],
        )?;
        let dig = self.sub(next)?;
        let next = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let play = grant.get("StaticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", play),
                ("Duration", "Permanent"),
                ("ForgetOnMoved", "Exile"),
                ("ImprintOnHost", "True"),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::PlayLatestExile,
            only_if: None,
        });
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(1),
                })),
                Effect::Lasting {
                    abilities: vec![rule],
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

    /// D-956. Both command-zone watchers spend the same permission.
    /// They do not use the stack and cannot choose the card in advance.
    pub(super) fn exile_choice(&mut self, first: &'a Record) -> Option<Mode> {
        let (head, "Dig") = first.head()? else {
            return None;
        };
        let dig = first.get("DigNum")?;
        let count = dig.parse::<u32>().ok().filter(|&n| n > 0)?;
        let defined = first.get("Defined")?;
        let who = match defined {
            "You" => PlayerRef::You,
            "Player" => PlayerRef::Each,
            "Opponent" => PlayerRef::EachOpponent,
            _ => return None,
        };
        let effect = first.get("SubAbility")?;
        let mut fields = vec![
            (head, "Dig"),
            ("DigNum", dig),
            ("ChangeNum", "All"),
            ("Defined", defined),
            ("DestinationZone", "Exile"),
            ("RememberChanged", "True"),
            ("SubAbility", effect),
        ];
        if head == "AB" {
            fields.push(("Cost", first.get("Cost")?));
        }
        require_fields(first, &fields)?;
        let effect = self.sub(effect)?;
        let rule = effect.get("StaticAbilities")?;
        let triggers = effect.get("Triggers")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", rule),
                ("Triggers", triggers),
                ("SubAbility", cleanup),
            ],
        )?;
        let rule = self.sub(rule)?;
        let (payment, price) = match (
            rule.get("MayPlayAltManaCost"),
            rule.get("MayPlayWithoutManaCost"),
        ) {
            (Some("PayLife<ConvertedManaCost>"), None) => (
                ("MayPlayAltManaCost", "PayLife<ConvertedManaCost>"),
                card_model::ExileChoice::Life,
            ),
            (None, Some("True")) => (
                ("MayPlayWithoutManaCost", "True"),
                card_model::ExileChoice::Free,
            ),
            _ => return None,
        };
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
                payment,
            ],
        )?;
        let (spells, lands) = triggers.split_once(',')?;
        let spells = self.sub(spells.trim())?;
        let consume = spells.get("Execute")?;
        require_fields(
            spells,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Card.IsRemembered"),
                ("ValidActivatingPlayer", "You"),
                ("TriggerZones", "Command"),
                ("Execute", consume),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(lands.trim())?,
            &[
                ("Mode", "LandPlayed"),
                ("ValidCard", "Land.IsRemembered"),
                ("TriggerZones", "Command"),
                ("Execute", consume),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(consume)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::ExileChoice(price),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who,
                    count: Amount::Fixed(count),
                })),
                Effect::Lasting {
                    abilities: vec![index],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// D-1834. A public optional choice from this ability's exile
    /// batch. ChangeNum repeats the entire filter as a count.
    pub(super) fn put_any_exiled(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || !self.permanent()
            || !self.oracle_says("you may put any number")
        {
            return None;
        }
        let n = first.get("DigNum")?;
        let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        let pick = first.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "Dig"),
            ("Cost", first.get("Cost")?),
            ("DigNum", n),
            ("ChangeNum", "All"),
            ("DestinationZone", "Exile"),
            ("RememberChanged", "True"),
            ("SubAbility", pick),
        ];
        if first.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        if first.get("Ultimate").is_some() {
            fields.push(("Ultimate", "True"));
        }
        require_fields(first, &fields)?;
        let pick = self.sub(pick)?;
        let filter = pick.get("ChangeType")?;
        let limit = pick.get("ChangeNum")?;
        let clear = pick.get("SubAbility")?;
        require_fields(
            pick,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("ChangeType", filter),
                ("Hidden", "True"),
                ("ChangeNum", limit),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(limit)? != format!("Count$ValidExile {filter}") {
            return None;
        }
        let mut cards = Vec::new();
        for alternative in filter.split(',') {
            let kind = card_type(alternative.strip_suffix(".IsRemembered")?)?;
            if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind) {
                return None;
            }
            cards.push(Selector {
                types: vec![kind],
                noted: Some(true),
                ..Selector::default()
            });
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(count),
                })),
                Effect::ChooseCards {
                    who: PlayerRef::You,
                    from: CardZone::Exile,
                    cards,
                    count: Amount::Noted(Vec::new()),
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
                },
            ]),
        })
    }

    /// D-2478. Count qualifying departures after destruction, then
    /// use the single actual entrant for both subsequent instructions.
    pub(super) fn temporary_exiled_entry(&mut self, first: &'a Record) -> Option<Mode> {
        let filter = first.get("ValidCards")?;
        let dig = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DestroyAll"),
                ("ValidCards", filter),
                ("SubAbility", dig),
            ],
        )?;
        let dig = self.sub(dig)?;
        let number = dig.get("DigNum")?;
        let choose = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", number),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", choose),
            ],
        )?;
        let expr = self.svar(number)?;
        let history = expr.strip_prefix("Count$ThisTurnEntered_")?;
        let choose = self.sub(choose)?;
        let grant = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Imprint", "True"),
                ("ChangeType", "Creature.IsRemembered"),
                ("Hidden", "True"),
                ("Optional", "True"),
                ("ChangeNum", "1"),
                ("SubAbility", grant),
            ],
        )?;
        let grant = self.sub(grant)?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Animate"),
                ("Keywords", "Haste"),
                ("Duration", "Permanent"),
                ("Defined", "Imprinted"),
                ("AtEOT", "Hand"),
                ("SubAbility", clear),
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
        let count = self.entered_this_turn(history, expr)?;
        let destroy = self.selector(filter)?;
        let pick = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Exile,
            cards: vec![Selector {
                types: vec![CardType::Creature],
                noted: Some(true),
                ..Selector::default()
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
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::DestroyAll(destroy),
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count,
                })),
                Effect::Note(Box::new(pick)),
                Effect::Apply {
                    what: ObjRef::Noted,
                    effects: vec![card_model::ContinuousEffect::AddKeywords(vec![
                        card_model::Keyword::Haste,
                    ])],
                    until_end_of_turn: false,
                },
                self.delayed_ending("Hand", TriggerStep::EndStep, Who::Any, ObjRef::Noted, true),
            ]),
        })
    }

    /// D-1210. Bind the individual player damaged and keep the
    /// new face-up objects, including when their owner differs
    /// from the player putting a card onto the battlefield.
    pub(super) fn entry_from_exiled_top(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("DigNum")?;
        let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        let choose = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("Defined", "TriggeredTarget"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", choose),
            ],
        )?;
        let pick = self.sub(choose)?;
        let choices = pick.get("Choices")?;
        let kind = card_type(choices.strip_suffix(".IsRemembered")?)?;
        if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind) {
            return None;
        }
        let move_card = pick.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", "You"),
            ("Amount", "1"),
            ("Mandatory", "True"),
            ("Choices", choices),
            ("ChoiceZone", "Exile"),
            ("SubAbility", move_card),
        ];
        if let Some(title) = pick.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(pick, &fields)?;
        let enter = self.sub(move_card)?;
        let clear = enter.get("SubAbility")?;
        require_fields(
            enter,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
                ("Defined", "ChosenCard"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let who = PlayerRef::TriggeringPlayer;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who,
                    count: Amount::Fixed(count),
                })),
                Effect::ChooseCards {
                    who,
                    from: CardZone::Exile,
                    cards: vec![Selector {
                        types: vec![kind],
                        noted: Some(true),
                        ..Selector::default()
                    }],
                    count: Amount::Fixed(1),
                    must: true,
                    to: CardDest::Battlefield { tapped: false },
                    reveal: false,
                    shuffle: false,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: card_model::Picker::Player(PlayerRef::You),
                    shown: card_model::HandShown::No,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: true,
                },
            ]),
        })
    }

    /// D-674. Only the chosen exile may be played. Consume the whole
    /// chain so an alternate permission or choice can't silently fall away.
    pub(super) fn one_exiled_permission(
        &mut self,
        first: &'a Record,
        grant_kind: ExileChoice,
    ) -> Option<Vec<Effect>> {
        let dig = first.get("DigNum")?;
        let count: u32 = dig.parse().ok().filter(|&n| n > 0)?;
        let choose = first.get("SubAbility")?;
        // D-968. A direct instruction chooses from a public batch,
        // with a permission through the end of the next turn.
        let opponent = grant_kind == ExileChoice::Opponent;
        let after_mana = grant_kind == ExileChoice::AfterMana;
        let next_turn = matches!(grant_kind, ExileChoice::Opponent | ExileChoice::Own);
        let mut fields = vec![
            ("DigNum", dig),
            ("ChangeNum", "All"),
            ("DestinationZone", "Exile"),
            ("RememberChanged", "True"),
            ("SubAbility", choose),
        ];
        if opponent {
            fields.extend([("DB", "Dig"), ("ValidTgts", "Opponent")]);
        } else if next_turn || after_mana {
            fields.extend([("DB", "Dig"), ("Defined", "You")]);
        } else {
            fields.extend([("AB", "Dig"), ("Cost", "Discard<1/Card>")]);
        }
        require_fields(first, &fields)?;
        let pick = self.sub(choose)?;
        let grant = pick.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Mandatory", "True"),
            ("Choices", "Card.IsRemembered"),
            ("ChoiceZone", "Exile"),
            ("SubAbility", grant),
        ];
        if next_turn && !opponent {
            fields.push(("Defined", "You"));
        }
        if after_mana {
            fields.push(("ForgetOtherRemembered", "True"));
        }
        if grant_kind == ExileChoice::Discard || pick.get("Amount").is_some() {
            fields.push(("Amount", "1"));
        }
        if let Some(title) = pick.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(pick, &fields)?;
        let effect = self.sub(grant)?;
        let rule = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Effect"),
            ("StaticAbilities", rule),
            ("SubAbility", clear),
        ];
        let affected = if next_turn {
            fields.extend([
                ("RememberObjects", "ChosenCard"),
                ("ForgetOnMoved", "Exile"),
                ("Duration", "UntilTheEndOfYourNextTurn"),
            ]);
            "Card.IsRemembered"
        } else if after_mana {
            fields.extend([
                ("RememberObjects", "ChosenCard"),
                ("ForgetOnMoved", "Exile"),
            ]);
            "Card.ChosenCard"
        } else {
            fields.push(("ExileOnMoved", "Exile"));
            "Card.ChosenCard"
        };
        require_fields(effect, &fields)?;
        let mut fields = vec![
            ("Mode", "Continuous"),
            ("MayPlay", "True"),
            ("Affected", affected),
            ("AffectedZone", "Exile"),
        ];
        if opponent {
            fields.push(("MayPlayIgnoreColor", "True"));
        }
        require_fields(self.sub(rule)?, &fields)?;
        let mut cleanup = vec![("DB", "Cleanup"), ("ClearChosenCard", "True")];
        if !after_mana {
            cleanup.push(("ClearRemembered", "True"));
        }
        require_fields(self.sub(clear)?, &cleanup)?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::PlayThose {
                zone: PlayZone::Exile,
                or_exile: false,
                cards: vec![],
                any_type: false,
                any_color: opponent,
                colorless_as_color: false,
            },
        });
        Some(vec![
            Effect::Note(Box::new(Effect::ExileTop {
                who: if opponent {
                    PlayerRef::Target(0)
                } else {
                    PlayerRef::You
                },
                count: Amount::Fixed(count),
            })),
            Effect::ChooseExiledForPlay,
            Effect::Lasting {
                abilities: vec![index],
                about: Some(ObjRef::Noted),
                until_end_of_turn: !next_turn,
                while_source: false,
                until_your_next_turn: next_turn,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        ])
    }

    /// D-1326. Declining the first exile and declining a later repeat
    /// must both lead to precisely the same free-cast instruction.
    pub(super) fn repeat_exile_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let start = first.get("SubAbility")?;
        require_fields(first, &[("SP", "Shuffle"), ("SubAbility", start)])?;
        let choose = self.sub(start)?;
        let choices = choose.get("Choices")?;
        require_fields(
            choose,
            &[
                ("DB", "GenericChoice"),
                ("Choices", choices),
                ("Defined", "You"),
            ],
        )?;
        let (repeat, play) = choices.split_once(',')?;
        let again = self.sub(repeat)?;
        let dig = again.get("RepeatSubAbility")?;
        require_fields(
            again,
            &[
                ("DB", "Repeat"),
                ("RepeatSubAbility", dig),
                ("RepeatOptional", "True"),
                ("SubAbility", play),
            ],
        )?;
        require_fields(
            self.sub(dig)?,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
            ],
        )?;
        let cast = self.sub(play)?;
        let sum = cast.get("ConditionCheckSVar")?;
        let cmp = cast.get("ConditionSVarCompare")?;
        let cleanup = cast.get("SubAbility")?;
        require_fields(
            cast,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("ValidSA", "Spell"),
                ("Amount", "All"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("ConditionCheckSVar", sum),
                ("ConditionSVarCompare", cmp),
                ("SubAbility", cleanup),
            ],
        )?;
        if self.svar(sum)? != "Remembered$CardManaCost" {
            return None;
        }
        let limit = cmp.strip_prefix("LE")?.parse::<u16>().ok()?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RepeatExileCast { limit },
        })
    }

    /// D-1749. The mark can be read independently. It need not have
    /// come from this source, or even from this player.
    pub(super) fn marked_exile_activation(&mut self, first: &'a Record) -> Option<Mode> {
        let mut fields = vec![("Cost", first.get("Cost")?)];
        if first.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        let effect = if first.head() == Some(("AB", "Dig")) {
            let mark = first.get("ExileWithCounters")?;
            fields.extend([
                ("AB", "Dig"),
                ("DigNum", "2"),
                ("Reveal", "True"),
                ("ChangeNum", "1"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("DestinationZone2", "Exile"),
                ("ExileWithCounters", mark),
                ("Choser", "Player.Opponent"),
            ]);
            require_fields(first, &fields)?;
            Effect::Dig {
                who: PlayerRef::You,
                count: Amount::Fixed(2),
                reveal: true,
                take: Take::OpponentPicksOne(self.counter_kind(Some(mark))?),
                cards: Vec::new(),
                to: CardDest::Hand,
                rest: CardDest::Exile,
                rest_random: false,
                reveal_taken: false,
                note_revealed: false,
                attach_equipment: false,
                entry_counters: None,
            }
        } else {
            let filter = first.get("ChangeType")?;
            let mark = filter.strip_prefix("Card.YouOwn+counters_GE1_")?;
            fields.extend([
                ("AB", "ChangeZone"),
                ("Hidden", "True"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
                ("ChangeType", filter),
            ]);
            require_fields(first, &fields)?;
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Exile,
                cards: vec![Selector {
                    counters: vec![card_model::CounterTest {
                        kind: self.counter_kind(Some(mark))?,
                        min: 1,
                        max: None,
                    }],
                    ..Selector::default()
                }],
                count: Amount::Fixed(1),
                must: true,
                to: CardDest::Hand,
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                search_also: vec![],
                from_all: false,
                gain_control: false,
            }
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-2000. A graveyard-sized target bound is unrestricted
    /// only for a matching graveyard and population. The mana
    /// and play permission share one set of resulting objects.
    pub(super) fn exile_targets_for_mana(&mut self, first: &'a Record) -> Option<Mode> {
        let limit = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "ChangeZone"),
            ("Cost", first.get("Cost")?),
            ("Origin", "Graveyard"),
            ("Destination", "Exile"),
            ("TargetMin", "0"),
            ("TargetMax", limit),
            ("ValidTgts", "Card.YouOwn"),
            ("RememberChanged", "True"),
            ("SubAbility", next),
        ];
        for key in ["Planeswalker", "Ultimate"] {
            if first.get(key).is_some() {
                fields.push((key, "True"));
            }
        }
        require_fields(first, &fields)?;
        if self.svar(limit)? != "Count$ValidGraveyard Card.YouOwn" {
            return None;
        }
        let add = self.sub(next)?;
        let produced = add.get("Produced")?;
        let amount = add.get("Amount")?;
        let grant = add.get("SubAbility")?;
        require_fields(
            add,
            &[
                ("DB", "Mana"),
                ("Produced", produced),
                ("Amount", amount),
                ("SubAbility", grant),
            ],
        )?;
        let mana = mana_letter(produced)?;
        if self.svar(amount)? != "Remembered$Amount" {
            return None;
        }
        let permission = self.play_exiled_this_turn(grant, false)?;
        Some(Mode {
            targets: vec![TargetFilter::CardInGraveyard {
                cards: Selector::default(),
                whose: Who::You,
            }],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(card_model::VariableTargets::AnyNumber),
            }],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })))),
                Effect::AddMana {
                    who: PlayerRef::You,
                    mana,
                    amount: Amount::Noted(vec![]),
                },
                permission,
            ]),
        })
    }

    /// D-2000, D-1867. Only these exiled cards, only this turn.
    pub(super) fn play_exiled_this_turn(&mut self, grant: &str, imprinted: bool) -> Option<Effect> {
        let grant = self.sub(grant)?;
        let rule = grant.get("StaticAbilities")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                (
                    "RememberObjects",
                    if imprinted { "Imprinted" } else { "Remembered" },
                ),
                ("StaticAbilities", rule),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let mut cleanup = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
        if imprinted {
            cleanup.push(("ClearImprinted", "True"));
        }
        require_fields(self.sub(clear)?, &cleanup)?;
        let permission = self.give(vec![card_model::play_exiled_cards()]);
        Some(Effect::Lasting {
            abilities: permission,
            about: Some(ObjRef::Noted),
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// D-373. ChosenCard belongs only to this resolution. Bind the free
    /// play permission to the selected object, with the same lifetime and
    /// payment rules as the D-328 remembered-exile grants.
    pub(super) fn choose_marked_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let pick = Rd::new(first, "ChooseCard");
        pick.get("Cost")?;
        pick.get("ChoiceTitle");
        if pick.get("Defined") != Some("You")
            || pick.get("Amount") != Some("1")
            || pick.get("Mandatory") != Some("True")
            || pick.get("ChoiceZone") != Some("Exile")
            || pick.get("Choices") != Some("Card.OppOwn+counters_GE1_VOID")
        {
            return None;
        }
        let effect = self.sub(pick.get("SubAbility")?)?;
        pick.finish(&mut self.blockers);
        let grant = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", grant),
                ("RememberObjects", "ChosenCard"),
                ("ForgetOnMoved", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(grant)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayWithoutManaCost", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::WithoutManaCost(card_model::FreeCast::Exile { lands: true }),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ChooseMarkedExile(CounterKind::VOID),
                Effect::Lasting {
                    abilities: vec![index],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// D-740. The spell permission concerns only nonlands actually
    /// exiled by this instruction. It never applies to the skipped lands.
    pub(super) fn cast_exiled_nonlands(
        &mut self,
        first: &'a Record,
        opponents: bool,
    ) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (if opponents { "SP" } else { "DB" }, "DigUntil"),
                ("Defined", if opponents { "Opponent" } else { "Player" }),
                ("Valid", "Card.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("SubAbility", next),
            ],
        )?;
        let play = self.sub(next)?;
        if !opponents && play.head() == Some(("DB", "ChoosePlayer")) {
            return self.cast_other_exiled(play);
        }
        self.free_exiled_nonlands(play, opponents)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: if opponents {
                Effect::CastOpponentsExiledNonlands
            } else {
                Effect::CastExiledNonlands
            },
        })
    }

    fn free_exiled_nonlands(&mut self, play: &'a Record, implicit_controller: bool) -> Option<()> {
        let clear = play.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Play"),
            ("Defined", "Remembered"),
            ("WithoutManaCost", "True"),
            ("ValidSA", "Spell"),
            ("Optional", "True"),
            ("Amount", "All"),
            ("SubAbility", clear),
        ];
        if !implicit_controller || play.get("Controller").is_some() {
            fields.push(("Controller", "You"));
        }
        require_fields(play, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(())
    }

    /// D-1308. Each branch must consume and clear its own remembered cards.
    pub(super) fn villainous_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let choices = first.get("Choices")?;
        require_fields(
            first,
            &[
                ("SP", "VillainousChoice"),
                ("Defined", "Opponent"),
                ("Choices", choices),
            ],
        )?;
        let (one, two) = choices.split_once(',')?;
        let dig = self.sub(one)?;
        let cast = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "DigUntil"),
                ("Defined", "Remembered"),
                ("Valid", "Card.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("SubAbility", cast),
            ],
        )?;
        let play = self.sub(cast)?;
        self.free_exiled_nonlands(play, false)?;
        let group = self.sub(two)?;
        let damage = group.get("SubAbility")?;
        let n = group.get("DigNum")?;
        let count = n.parse::<u32>().ok().filter(|&x| x > 0)?;
        require_fields(
            group,
            &[
                ("DB", "Dig"),
                ("RememberChanged", "True"),
                ("DestinationZone", "Exile"),
                ("Defined", "Remembered"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("SubAbility", damage),
            ],
        )?;
        let hit = self.sub(damage)?;
        let clear = hit.get("SubAbility")?;
        let total = hit.get("NumDmg")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Remembered"),
                ("NumDmg", total),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(total)? != "Remembered$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::VillainousExile { count },
        })
    }

    /// D-964. The opponent excludes one nonland. The rules text
    /// names every other card exiled, including skipped lands.
    fn cast_other_exiled(&mut self, choose: &'a Record) -> Option<Mode> {
        if !self.oracle_says("other cards exiled this way") {
            return None;
        }
        let one = choose.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChoosePlayer"),
            ("Defined", "You"),
            ("Choices", "Opponent"),
            ("SubAbility", one),
        ];
        if let Some(title) = choose.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(choose, &fields)?;
        let one = self.sub(one)?;
        let play = one.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", "ChosenPlayer"),
            ("Amount", "1"),
            ("Mandatory", "True"),
            ("Choices", "Card.IsRemembered+nonLand"),
            ("ChoiceZone", "Exile"),
            ("SubAbility", play),
        ];
        if let Some(title) = one.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(one, &fields)?;
        let play = self.sub(play)?;
        let end = play.get("SubAbility")?;
        let amount = play.get("Amount")?;
        let count = amount.parse::<u32>().ok().filter(|n| *n > 0)?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered.!ChosenCard"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("Amount", amount),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CastOtherExiled(count),
        })
    }
}
