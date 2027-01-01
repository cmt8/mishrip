//! Translate persistent rules and their expiration conditions.

use super::super::{
    Chain, Given, Named, Rd, Tx, color, lasting_discount, lasting_trigger_gap,
    positive_keyword_number, require_fields, shape,
};
use card_model::{
    AbilityDef, Affected, AltCost, AltKind, Amount, CardType, CombatRule, Condition,
    ContinuousEffect, Cost, DamagePer, DamageTo, DelayWindow, Effect, ObjFilter, ObjRef, PlayZone,
    PlayerRef, PlayerRule, ReplaceWith, Replaces, Selector, TargetFilter, Taxed, Trigger, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn while_counter_remains(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        kind: &str,
    ) -> Option<Effect> {
        let counter = self.counter_kind(rd.get("ForgetCounter"))?;
        if kind != "DB"
            || rd.get("Duration") != Some("Permanent")
            || rd.get("RememberObjects") != Some("Targeted")
            || rd.get("ForgetOnMoved") != Some("Battlefield")
            || chain.target_moved.is_some()
            || !chain.groups.is_empty()
        {
            self.block("Effect:expected counter duration on one permanent");
            return None;
        }
        let rule = self.sub(rd.get("StaticAbilities")?)?;
        let changes = match chain.targets.as_slice() {
            [TargetFilter::Creature] => {
                let name = rule.get("AddType")?;
                if !card_model::is_creature_type(name)
                    || require_fields(
                        rule,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", "Card.IsRemembered"),
                            ("AddType", name),
                        ],
                    )
                    .is_none()
                {
                    self.block("Effect:expected added creature type while counter remains");
                    return None;
                }
                vec![ContinuousEffect::AddTypes {
                    card_types: Vec::new(),
                    subtypes: vec![name.to_string()],
                    land_types: Vec::new(),
                }]
            }
            [TargetFilter::Permanent(v)]
                if v.as_slice()
                    == [Selector {
                        types: vec![CardType::Land],
                        ..Selector::default()
                    }]
                    && matches!(chain.effects.as_slice(),[Effect::PutCounters{ what:ObjRef::Target(0),kind,.. }] if *kind==counter) =>
            {
                let changes = self.counter_land_changes(rule);
                if changes.is_none() {
                    self.block("Effect:unsupported land change while counter remains");
                }
                changes?
            }
            _ => {
                self.block("Effect:expected a single creature or countered land");
                return None;
            }
        };
        chain.refers_to_targets.set(true);
        Some(Effect::ApplyUntil {
            what: ObjRef::Target(0),
            effects: changes,
            until: card_model::EffectBoundary::WhileCounter(counter),
        })
    }

    pub(super) fn next_creature_without_mana(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rule = self.sub(rd.get("StaticAbilities")?)?;
        let matches = || {
            let affected = rule.get("Affected")?;
            let (a, b) = affected.split_once(',')?;
            let parse = |s: &str| color(s.strip_prefix("Creature.")?.strip_suffix("+nonLand")?);
            let colors = [parse(a)?, parse(b)?];
            let expire = affected.replace("+nonLand", "+YouCtrl");
            if colors[0] == colors[1]
                || rd.get("ForgetOnCast") != Some(expire.as_str())
                || !matches!(rd.get("Duration"), None | Some("EndOfTurn"))
            {
                return None;
            }
            require_fields(
                rule,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("ValidSA", "Spell"),
                    ("MayPlay", "True"),
                    ("MayPlayWithoutManaCost", "True"),
                    ("MayPlayDontGrantZonePermissions", "True"),
                    ("AffectedZone", "Hand,Graveyard,Library,Exile,Command"),
                ],
            )?;
            Some(colors)
        };
        let Some(colors) = matches() else {
            self.block("Effect:next creature spell price or expiration");
            return None;
        };
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::WithoutManaCost(card_model::FreeCast::NextCreature(colors)),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        Some(Effect::Lasting {
            abilities: vec![index],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    pub(super) fn next_spell_keyword(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        root: bool,
    ) -> Option<Effect> {
        if rd.get("ForgetOnCast") != Some("Card.YouCtrl")
            || !matches!(rd.get("Duration"), None | Some("EndOfTurn"))
        {
            self.block("Effect:next spell controller or duration");
            return None;
        }
        let Some(rule) = rd.get("StaticAbilities").and_then(|s| self.sub(s)) else {
            self.block("Effect:next spell needs one stack grant");
            return None;
        };
        let grant = Rd::new(rule, "next spell grant");
        let effect = match grant.get("AddKeyword") {
            Some("Convoke") => Effect::NextTapPayment { convoke: true },
            Some("Improvise") => Effect::NextTapPayment { convoke: false },
            // CR 605.1a. Targeted mana production uses the
            // stack and can give its recipient a follow-up.
            Some("Cascade")
                if kind == "DB"
                    && !root
                    && !triggered
                    && !self.in_spell
                    && !self.in_delayed
                    && !self.in_effect
                    && chain.groups.is_empty()
                    && chain.targets == [TargetFilter::Player]
                    && matches!(
                        chain.effects.as_slice(),
                        [Effect::AddManaOf {
                            who: PlayerRef::Target(0),
                            ..
                        }]
                    )
                    && rd.get("EffectOwner") == Some("Targeted") =>
            {
                let trigger = u16::try_from(self.granted.len()).ok()?;
                self.granted.push(card_model::cascade());
                Effect::NextCascade { trigger }
            }
            _ => {
                self.block("Effect:next spell keyword");
                return None;
            }
        };
        if grant.get("Mode") != Some("Continuous")
            || grant.get("Affected") != Some("Card.YouCtrl")
            || grant.get("AffectedZone") != Some("Stack")
        {
            self.block("Effect:next spell payment filter");
            return None;
        }
        grant.finish(&mut self.blockers);
        Some(effect)
    }

    pub(super) fn remembered_cast_prohibition(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-869. CR 608.2h, 611.2a. A prohibition applying to
        // one player identified as the effect resolves.
        rd.get("Name");
        if !matches!(
            rd.get("Duration"),
            None | Some("EndOfTurn" | "UntilEndOfTurn")
        ) {
            self.block("Effect:unsupported duration for personal restriction");
            return None;
        }
        let own = self.target(rd, chain, false);
        let who = match (rd.get("RememberObjects"), own, chain.targets.as_slice()) {
            (Some("Targeted"), Some(0), [TargetFilter::Player | TargetFilter::Opponent])
                if chain.groups.is_empty() =>
            {
                PlayerRef::Target(0)
            }
            (
                Some("TargetedController"),
                None,
                [TargetFilter::Spell | TargetFilter::SpellMatching(_)],
            ) if chain.groups.is_empty() => {
                self.named_player("TargetedController", chain, triggered)?
            }
            (Some("TriggeredDefendingPlayer"), None, [])
                if triggered && self.trig.is_player("TriggeredDefendingPlayer") =>
            {
                self.named_player("TriggeredDefendingPlayer", chain, triggered)?
            }
            _ => {
                self.block("Effect:expected one player for prohibition");
                return None;
            }
        };
        let mut names = rd.get("StaticAbilities")?.split(',');
        let cast = self.sub(names.next()?)?;
        let valid = cast.get("ValidCard")?;
        require_fields(
            cast,
            &[
                ("Mode", "CantBeCast"),
                ("ValidCard", valid),
                ("Caster", "Player.IsRemembered"),
            ],
        )?;
        let spells = self.rule_spells(valid, "CantBeCast")?;
        let mut abilities = vec![u16::try_from(self.granted.len()).ok()?];
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::Any,
            only_if: None,
            rule: PlayerRule::CantCast {
                spells,
                from: Vec::new(),
                more_than: None,
                unless_sorcery_timing: false,
            },
        });
        let second = names.next();
        if let (Some(look), Some(play)) = (second, names.next()) {
            // CR 401.5, 609.4. The permission belongs to the ability
            // controller. The remembered opponent owns the library.
            if names.next().is_some()
                || !triggered
                || who != PlayerRef::Target(0)
                || chain.targets != [TargetFilter::Opponent]
                || valid != "Card"
                || !self.oracle_says("you may look at the top card of their library any time")
                || !self.oracle_says("you may play the top card of their library")
                || !self.oracle_says("you may spend mana as though it were mana of any color to cast spells this way")
            {
                self.block("Effect:unsupported library access paired with a casting prohibition");
                return None;
            }
            require_fields(
                self.sub(look)?,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.TopLibrary+RememberedPlayerCtrl"),
                    ("AffectedZone", "Library"),
                    ("MayLookAt", "You"),
                ],
            )?;
            require_fields(
                self.sub(play)?,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.TopLibrary+RememberedPlayerOwn"),
                    ("AffectedZone", "Library"),
                    ("MayPlay", "True"),
                    ("MayPlayIgnoreType", "True"),
                ],
            )?;
            abilities.push(u16::try_from(self.granted.len()).ok()?);
            self.granted.push(AbilityDef::PlayerRule {
                who: Who::You,
                only_if: None,
                rule: PlayerRule::PlayAffectedLibraryTop,
            });
            return Some(Effect::PlayerLasting { abilities, who });
        }
        if let Some(activate) = second {
            require_fields(
                self.sub(activate)?,
                &[
                    ("Mode", "CantBeActivated"),
                    ("ValidCard", "Card"),
                    ("ValidSA", "Activated.!ManaAbility"),
                    ("Activator", "Player.IsRemembered"),
                ],
            )?;
            abilities.push(u16::try_from(self.granted.len()).ok()?);
            self.granted.push(AbilityDef::PlayerRule {
                who: Who::Any,
                only_if: None,
                rule: PlayerRule::CantActivate {
                    sources: Affected::All(Selector::default()),
                    zones: Vec::new(),
                    abilities: card_model::Activations::NotMana,
                },
            });
        }
        if names.next().is_some() {
            self.block("Effect:extra personal prohibition");
            return None;
        }
        Some(Effect::PlayerLasting { abilities, who })
    }

    pub(super) fn remembered_exile_discount(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        rd.get("SetChosenNumber");
        if !triggered
            || !self.in_trigger
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.memory
            || !matches!(chain.effects.as_slice(),[Effect::Note(first)]
                if matches!(first.as_ref(), Effect::ExileTop{who:PlayerRef::Each,count:Amount::Fixed(1)}))
            || rd.get("RememberObjects") != Some("RememberedCard")
            || rd.get("ForgetOnMoved") != Some("Exile")
            || self.svar("X") != Some("Count$ChosenNumber")
        {
            self.block("Effect:expected one remembered exile per library");
            return None;
        }
        let grant = self.sub(rd.get("StaticAbilities")?)?;
        require_fields(
            grant,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("EffectZone", "Command"),
                (
                    "Affected",
                    "Card.IsRemembered+YouOwn,Card.IsRemembered+cmcLTX",
                ),
                ("AffectedZone", "Exile"),
                ("MayPlayWithoutManaCost", "True"),
            ],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::WithoutManaCost(card_model::FreeCast::ExileOwnedOrLesser),
            cost: Cost::default(),
            own_mana: false,
            only_if: None,
        }));
        Some(Effect::Lasting {
            abilities: vec![index],
            about: Some(ObjRef::Noted),
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    pub(super) fn triggered_player_attack_limit(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rule_name = rd.get("StaticAbilities")?;
        let price = rd.rec.get("UnlessCost")?;
        require_fields(
            rd.rec,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule_name),
                ("UnlessCost", price),
                ("UnlessPayer", "TriggeredPlayer"),
                ("RememberObjects", rd.get("RememberObjects")?),
            ],
        )?;
        let grant = self.sub(rule_name)?;
        let target = grant.get("Target")?;
        let subtype = target.strip_suffix(".YouCtrl")?;
        require_fields(
            grant,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Creature.ControlledBy Remembered"),
                ("Target", target),
            ],
        )?;
        // Accept an actual subtype printed on this planeswalker.
        let types = self.face.types.as_slice();
        if !matches!(types,[ty,sub] | [_,ty,sub] if ty=="Planeswalker" && sub==subtype)
            || !card_model::supports_subtype(&[CardType::Planeswalker], subtype)
            || !price.parse::<u32>().is_ok_and(|n| n > 0)
        {
            self.block("Effect:requires a typed planeswalker and a generic combat payment");
            return None;
        }
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::CombatRule {
            affected: Affected::All(Selector {
                types: vec![CardType::Creature],
                ..Default::default()
            }),
            rule: CombatRule::CantAttackPlaneswalkersOfType(subtype.into()),
        });
        Some(Effect::Lasting {
            abilities: vec![index],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// D-2228. CR 601.2f, 701.18b. A cost tied to MayPlaySource
    /// belongs to this permission, never to all spells in exile.
    fn owner_exile_permission(
        &mut self,
        rd: &Rd<'a>,
        chain: &Chain,
        names: &str,
        until_your_next_end_step: bool,
    ) -> Option<Effect> {
        if self.granting != 0
            || self.in_delayed
            || self.in_effect
            || chain.noted_at != Some("Exile")
            || !matches!(chain.effects.as_slice(),[Effect::Note(previous)]
                if matches!(previous.as_ref(), Effect::ExileTop{..}|Effect::Exile{..}
                    | Effect::Dig{to: card_model::CardDest::Exile,..}))
        {
            return None;
        }
        let cleanup = rd.get("SubAbility")?;
        require_fields(
            rd.rec,
            &[
                ("DB", "Effect"),
                (
                    "Duration",
                    if until_your_next_end_step {
                        "UntilYourNextEndStep"
                    } else {
                        "Permanent"
                    },
                ),
                ("StaticAbilities", names),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut records = names.split(',');
        require_fields(
            self.sub(records.next()?)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
                ("MayPlayPlayer", "CardOwner"),
            ],
        )?;
        let opponent_more = if let Some(cost) = records.next() {
            let rule = self.sub(cost)?;
            let amount = rule.get("Amount")?;
            require_fields(
                rule,
                &[
                    ("Mode", "RaiseCost"),
                    ("Type", "Spell"),
                    ("ValidCard", "Card.IsRemembered+CastSa Spell.MayPlaySource"),
                    ("Activator", "Opponent"),
                    ("AffectedZone", "Exile"),
                    ("Amount", amount),
                ],
            )?;
            positive_keyword_number(amount)?
        } else {
            0
        };
        if records.next().is_some() {
            return None;
        }
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::Any,
            only_if: None,
            rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::OwnedExile { opponent_more }),
        });
        Some(Effect::Lasting {
            abilities: vec![index],
            about: Some(ObjRef::Noted),
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step,
        })
    }

    /// CR 601.2i. The static watcher records every later cast by
    /// this controller. The command-zone rule counts those records.
    fn additional_spell_limit(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let rule = rd.get("StaticAbilities")?;
        let watch = rd.get("Triggers")?;
        require_fields(
            rd.rec,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("Triggers", watch),
            ],
        )?;
        let ban = self.sub(rule)?;
        let count = ban.get("CheckSVar")?;
        let mut fields = vec![
            ("Mode", "CantBeCast"),
            ("Caster", "You"),
            ("CheckSVar", count),
        ];
        let threshold = if let Some(test) = ban.get("SVarCompare") {
            fields.push(("SVarCompare", test));
            test.strip_prefix("GE")?
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)?
        } else {
            1
        };
        require_fields(ban, &fields)?;
        if self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        let event = self.sub(watch)?;
        let remember = event.get("Execute")?;
        require_fields(
            event,
            &[
                ("Mode", "SpellCast"),
                ("ValidActivatingPlayer", "You"),
                ("Static", "True"),
                ("Secondary", "True"),
                ("Execute", remember),
            ],
        )?;
        require_fields(
            self.sub(remember)?,
            &[("DB", "Pump"), ("RememberObjects", "TriggeredCard")],
        )?;
        let grant = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::AdditionalSpellLimit(threshold),
            only_if: None,
        });
        Some(Effect::Lasting {
            abilities: vec![grant],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    // D-2551. A delayed trigger has a new resolution frame. Its own
    // local note must supply the card, never an enclosing effect.
    fn delayed_exile_play(&self, rd: &Rd<'a>, chain: &Chain) -> bool {
        let [Effect::Note(exile)] = chain.effects.as_slice() else {
            return false;
        };
        let Some(permission) = rd.rec.get("StaticAbilities") else {
            return false;
        };
        self.granting == 1
            && chain.noted_at == Some("Exile")
            && matches!(
                exile.as_ref(),
                Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(1)
                }
            )
            && rd.rec.get("ForgetOnMoved") == Some("Exile")
            && rd.rec.get("Triggers").is_none()
            && rd.rec.get("ReplacementEffects").is_none()
            && self.records.iter().any(|(name, record)| {
                name == permission
                    && record.get("MayPlay") == Some("True")
                    && record.get("Affected") == Some("Card.IsRemembered")
                    && record.get("AffectedZone") == Some("Exile")
            })
    }

    /// CR 502.3, 611.2c. One targeted player's next untap step.
    /// The command-zone effect watches that step and applies its
    /// rule to matching permanents at the step itself.
    fn opponent_untap_rule(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let rule = rd.rec.get("StaticAbilities")?;
        let expiry = rd.rec.get("Triggers")?;
        require_fields(
            rd.rec,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("Triggers", expiry),
                ("Duration", "Permanent"),
                ("ValidTgts", "Opponent"),
                ("RememberObjects", "Targeted"),
            ],
        )?;
        let ability = self.sub(rule)?;
        let affected = ability.get("Affected")?;
        require_fields(
            ability,
            &[
                ("Mode", "Continuous"),
                ("AffectedZone", "Battlefield"),
                ("Affected", affected),
                (
                    "AddHiddenKeyword",
                    "This card doesn't untap during your next untap step.",
                ),
            ],
        )?;
        let mut types = Vec::new();
        for part in affected.split(',') {
            let kind = super::super::card_type(part.trim().strip_suffix(".RememberedPlayerCtrl")?)?;
            if matches!(
                kind,
                CardType::Instant | CardType::Sorcery | CardType::Kindred
            ) || types.contains(&kind)
            {
                return None;
            }
            types.push(kind);
        }
        let until = self.sub(expiry)?;
        let end = until.get("Execute")?;
        require_fields(
            until,
            &[
                ("Mode", "Phase"),
                ("Phase", "Untap"),
                ("ValidPlayer", "Player.IsRemembered"),
                ("TriggerZones", "Command"),
                ("Static", "True"),
                ("Execute", end),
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
        rd.get("StaticAbilities");
        rd.get("Triggers");
        rd.get("Duration");
        rd.get("RememberObjects");
        self.target_slots(rd, chain, false)?;
        Some(Effect::Lasting {
            abilities: self.give(vec![AbilityDef::DoesntUntap {
                what: card_model::UntapSubject::Matching(Box::new(Selector {
                    types,
                    controller: Who::You,
                    ..Default::default()
                })),
                only_if: None,
            }]),
            about: None,
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// CR 603.7. There is only one possible departure of this
    /// permanent. Forge remembers it on a temporary effect.
    fn watch_own_graveyard(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let trigger = self.sub(rd.get("Triggers")?)?;
        let execute = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Creature.IsRemembered+YouOwn"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("Execute", execute),
            ],
        )?;
        require_fields(
            self.sub(execute)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
            ],
        )?;
        if rd.get("RememberObjects") != Some("Targeted")
            || rd.get("ForgetOnMoved") != Some("Graveyard")
        {
            return None;
        }
        self.target_slots(rd, chain, false)?;
        if chain.targets != [TargetFilter::Creature] || !chain.groups.is_empty() {
            return None;
        }
        Some(Effect::DelayedTrigger {
            ability: self.give(vec![AbilityDef::return_from_your_graveyard()])[0],
            window: DelayWindow::ThisTurn,
            player: None,
            amount: None,
            objects: Some(ObjRef::Target(0)),
            one: true,
            every_time: false,
        })
    }

    pub(super) fn lasting_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        if !triggered
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !self.memory
            && chain.targets.is_empty()
            && chain.effects.is_empty()
            && rec.head() == Some(("AB", "Effect"))
            && rec.get("ForgetOnMoved") == Some("Graveyard")
            && rec.get("ValidTgts") == Some("Creature")
            && rec.get("SubAbility").is_none()
        {
            let watched = self.watch_own_graveyard(rd, chain);
            if watched.is_none() {
                self.block("Effect:expected one target moving to your graveyard");
            }
            return watched;
        }
        if triggered
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !self.memory
            && chain.targets.is_empty()
            && chain.effects.is_empty()
            && rec.get("ValidTgts") == Some("Opponent")
            && rec.get("Triggers").is_some()
            && self.oracle_says("during that player's next untap step")
            && let Some(effect) = self.opponent_untap_rule(rd, chain)
        {
            return Some(effect);
        }
        // D-2443. Only Forge's EffectAi consults this hint about
        // redundant effects. It never limits uses of a permission.
        if rec.get("Stackable") == Some("False") {
            rd.get("Stackable");
        }
        // D-2438. CR 611.2a, 614.12. A temporary entry replacement
        // independent of any permanent affected by earlier instructions.
        if !triggered
            && !self.memory
            && chain.targets.is_empty()
            && let Some(sel) = self.tapped_entry_until_next_turn(rec)
        {
            rd.get("Duration");
            rd.get("ReplacementEffects");
            return Some(Effect::Lasting {
                abilities: self.give(vec![AbilityDef::Replacement {
                    replaces: Replaces::OtherEnters(sel),
                    with: ReplaceWith::EntersTapped,
                }]),
                about: None,
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: true,
                until_your_next_end_step: false,
            });
        }
        if !self.in_effect
            && !self.in_delayed
            && !self.memory
            && rec.head() == Some(("DB", "Effect"))
            && rec.get("Triggers").is_some()
            && rec.get("StaticAbilities").is_some_and(|key| {
                self.records.iter().any(|(name, rule)| {
                    name == key
                        && rule.get("Mode") == Some("CantBeCast")
                        && rule.get("Caster") == Some("You")
                        && rule.get("CheckSVar").is_some()
                })
            })
        {
            let effect = self.additional_spell_limit(rd);
            if effect.is_none() {
                self.block("Effect:unsupported further cast restriction or watcher");
            }
            return effect;
        }
        // D-249. Forge's command-zone effect expires when this
        // one remembered card leaves the specified zone.
        let grave =
            rec.get("TgtZone") == Some("Graveyard") && rec.get("ExileOnMoved") == Some("Graveyard");
        if grave {
            rd.get("TgtZone");
            if rec.get("RememberObjects") != Some("Targeted")
                || rec.get("ValidTgts").is_none()
                || !chain.targets.is_empty()
                || rec.get("TargetMin").unwrap_or("1") != "1"
                || rec.get("TargetMax").unwrap_or("1") != "1"
            {
                self.block("Effect:need one graveyard target");
                return None;
            }
        }
        let own_target = self.target(rd, chain, grave);
        let last = (chain.targets.len() as u8).checked_sub(1);
        let mut watched_player = None;
        let mut include_source = false;
        let about = match rd.get("RememberObjects") {
            Some("Targeted & Self") if own_target.is_none() && !grave => {
                include_source = true;
                Some(self.target_and_source(chain)?)
            }
            Some("TargetedPlayer")
                if own_target == Some(0)
                    && chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Opponent | TargetFilter::Player]
                    ) =>
            {
                watched_player = Some(PlayerRef::Target(0));
                None
            }
            None if own_target.is_some() => {
                self.block("Effect:target not remembered");
                return None;
            }
            None => None,
            Some("Self") => Some(ObjRef::This),
            Some("ThisTargetedCard") if own_target.is_some() => own_target.map(ObjRef::Target),
            // D-2146. CR 400.7j. The permission follows
            // the one card this spell just put into exile.
            Some("Targeted")
                if own_target.is_none()
                    && !grave
                    && chain.groups.is_empty()
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::CardInGraveyard { .. }]
                    )
                    && chain.target_moved == Some((0, "Exile"))
                    && matches!(
                        chain.effects.as_slice(),
                        [Effect::Exile {
                            what: ObjRef::Target(0)
                        }]
                    )
                    && rec.get("ForgetOnMoved") == Some("Exile")
                    && rec.get("SubAbility").is_none() =>
            {
                self.moved_target(chain)
            }
            Some("Targeted" | "ParentTarget") if own_target.or(last).is_some() => {
                if own_target == Some(0) && chain.groups.last().is_some_and(|g| g.pair.is_some()) {
                    // D-563. One lasting effect per legal target.
                    chain.referenced_group = Some(2);
                } else {
                    chain.refers_to_targets.set(true);
                }
                own_target.or(last).map(ObjRef::Target)
            }
            Some(name) if triggered && self.trig.named(name).is_some() => {
                match self.trig.named(name) {
                    Some(Named::This) => Some(ObjRef::This),
                    _ => Some(ObjRef::Triggering),
                }
            }
            Some("RememberedCard")
                if triggered
                    && self.in_effect
                    && self.memory
                    && self.delayed_exile_play(rd, chain) =>
            {
                Some(ObjRef::Noted)
            }
            // D-103: "those cards" of this chain (D-069) — what it just exiled or
            // looked at — become the lasting effect's own cards.
            Some("Remembered" | "RememberedCard") if self.memory && !self.in_effect => {
                Some(ObjRef::Noted)
            }
            Some(other) => {
                self.block(format!("Effect:remembers {}", shape(other)));
                return None;
            }
        };
        // Only an object is remembered here (a player would silently be nothing).
        if let Some(ObjRef::Target(slot)) = about
            && !grave
            && !matches!(
                chain.targets.get(slot as usize),
                Some(TargetFilter::Creature | TargetFilter::Permanent(_))
            )
        {
            self.block("Effect:remembers a target that isn't a permanent");
            return None;
        }
        let noted = about == Some(ObjRef::Noted);
        let mut combat = false;
        let mut until_your_next_turn = false;
        let mut until_your_turn_begins = false;
        let mut until_your_next_end_step = false;
        let (until_end_of_turn, while_source) = match rd.get("Duration") {
            None | Some("EndOfTurn" | "UntilEndOfTurn") => (true, false),
            // D-1389. CombatLasting will remember the actual
            // source. Only its assignment can be restricted.
            Some("UntilHostLeavesPlayOrEndOfCombat")
                if triggered
                    && self.trig.phase == Some(card_model::PhaseBoundary::Combat)
                    && !self.in_spell
                    && about.is_none()
                    && rd.rec.get("StaticAbilities").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && require_fields(
                                    r,
                                    &[
                                        ("Mode", "AssignNoCombatDamage"),
                                        ("ValidCard", "Card.EffectSource"),
                                    ],
                                )
                                .is_some()
                        })
                    })
                    && rd.rec.get("ReplacementEffects").is_none() =>
            {
                combat = true;
                (false, false)
            }
            // D-434. These triggers always resolve during combat.
            Some("UntilEndOfCombat")
                if triggered && self.trig.phase == Some(card_model::PhaseBoundary::Combat) =>
            {
                combat = true;
                (false, false)
            }
            // D-613. A permission that ends at a step boundary,
            // possibly in the current turn (CR 500.4, 611.2a).
            Some("UntilYourNextEndStep")
                if noted
                    && !grave
                    && chain.noted_at == Some("Exile")
                    && rd.rec.get("ForgetOnMoved") == Some("Exile")
                    && self.oracle_says("until your next end step") =>
            {
                until_your_next_end_step = true;
                (false, false)
            }
            // D-109 (CR 500.4, 800.4m): "until your next turn" — ends as it begins.
            // (Not for "those cards": no permission of D-103 lasts that long.)
            Some("UntilYourNextTurn") if !noted => {
                until_your_turn_begins = true;
                (false, false)
            }
            // (A permission for "those cards" lasts while each stays where it is:
            // `ForgetOnMoved$`, below.)
            Some("Permanent") => (false, false),
            // CR 611.2a: "until the end of your next turn".
            Some("UntilTheEndOfYourNextTurn") => {
                until_your_next_turn = true;
                (true, false)
            }
            Some("UntilHostLeavesPlayOrEOT") if !self.in_spell => (true, true),
            Some("UntilHostLeavesPlay") if !self.in_spell => (false, true),
            Some(other) => {
                self.block(format!("Effect:duration {other}"));
                return None;
            }
        };
        // "Forget it when it leaves the battlefield": a permanent that leaves is
        // a new object anyway (CR 400.7), so this says nothing more here.
        let mut forgets = false;
        let mut expires = None;
        let mut milled = false;
        let mut among = false;
        for key in ["ExileOnMoved", "ForgetOnMoved"] {
            match rd.get(key) {
                None => {}
                Some("Battlefield") if about.is_some() && !noted && !grave => {}
                Some("Graveyard,Exile")
                    if key == "ForgetOnMoved"
                        && noted
                        && matches!(
                            chain.effects.iter().rev().find(|e| matches!(e, Effect::Note(_))),
                            Some(Effect::Note(previous)) if matches!(previous.as_ref(), Effect::Mill{..})
                        ) =>
                {
                    among = true;
                    forgets = true;
                }
                Some("Graveyard,Exile")
                    if key == "ExileOnMoved"
                        && noted
                        && until_end_of_turn
                        && !until_your_next_turn
                        && matches!(chain.effects.as_slice(), [Effect::Note(previous)]
                            if matches!(previous.as_ref(), Effect::Mill{who:PlayerRef::You,amount:Amount::Fixed(1)})) =>
                {
                    // D-878. A single permission tracks either
                    // public destination of this mill.
                    milled = true;
                    expires = Some(PlayZone::Graveyard);
                }
                Some("Graveyard") if grave && key == "ExileOnMoved" => {
                    expires = Some(PlayZone::Graveyard);
                }
                Some("Exile") if key == "ExileOnMoved" && noted && chain.noted_one_exile() => {
                    expires = Some(PlayZone::Exile);
                }
                Some("Exile" | "Graveyard") if noted && key == "ForgetOnMoved" => forgets = true,
                Some(zone) => {
                    self.block(format!("Effect:{key} {zone}"));
                    return None;
                }
            }
        }
        // "For as long as it remains exiled": only with the cards forgotten as they
        // leave.
        if noted && !combat && !until_end_of_turn && !forgets && expires.is_none() {
            self.block("Effect:remembered cards for good");
            return None;
        }
        if noted
            && forgets
            && let Some(names) = rd.get("StaticAbilities")
            && self.records.iter().any(|(name, r)| {
                Some(name.as_str()) == names.split(',').next()
                    && r.get("MayPlayPlayer") == Some("CardOwner")
            })
        {
            let result = self.owner_exile_permission(rd, chain, names, until_your_next_end_step);
            if result.is_none() {
                self.block("Effect:unsupported owner play permission");
            }
            return result;
        }
        // What it carries. Each kind of rule has to be one a lasting effect can
        // carry in the engine: named here, so that what is missing can be ranked.
        let mut abilities = Vec::new();
        let was = std::mem::replace(&mut self.in_effect, true);
        let mut carried = Some(());
        for (key, kind) in [
            ("StaticAbilities", Given::Static),
            ("ReplacementEffects", Given::Replacement),
        ] {
            let Some(names) = rd.get(key) else { continue };
            for name in names.split(',').map(str::trim) {
                let what = self
                    .records
                    .iter()
                    .find(|(n, _)| n == name)
                    .and_then(|(_, r)| r.get("Mode").or(r.get("Event")));
                // D-1758. The carried land permission repeats
                // its duration. Both declarations must agree.
                if what == Some("Continuous")
                    && self.records.iter().any(|(n, r)| {
                        n == name
                            && r.get("Affected") == Some("Land.IsRemembered")
                            && r.get("MayPlay") == Some("True")
                            && r.get("Duration") == Some("Permanent")
                    })
                    && rec.get("Duration") != Some("Permanent")
                {
                    self.block("Effect:conflicting land permission duration");
                    carried = None;
                }
                let known = matches!(
                        (kind, what),
                        (
                            Given::Static,
                            Some(
                                "CantBlockBy"
                                | "IgnoreHexproof"
                                | "CanAttackDefender"
                                | "MinMaxBlocker"
                                | "AssignNoCombatDamage"
                                | "CombatDamageToughness"
                                | "CantAttack"
                                | "CantBlock"
                                | "CantAttack,CantBlock"
                                | "CantRegenerate"
                                // Requirements (D-094): "attacks / blocks this
                                // turn if able".
                                | "MustAttack"
                                | "MustBlock"
                                // D-109: "your opponents can't cast spells this
                                // turn", "you may cast spells this turn as though
                                // they had flash", "its activated abilities can't be
                                // activated this turn".
                                | "CantBeCast"
                                | "CastWithFlash"
                                | "CantBeActivated"
                                | "CantAttack,CantBlock,CantBeActivated"
                                // D-111: "your life total can't change until
                                // your next turn".
                                | "CantGainLife"
                                | "CantLoseLife"
                                | "CantChangeLife"
                                // (Only one whose "keywords" are rules: see below.)
                                | "Continuous"
                            )
                        ) | (
                            Given::Replacement,
                            Some(
                                "DamageDone"
                                    | "Counter"
                                    | "GameLoss"
                                    | "GameWin"
                                    | "LifeReduced"
                            )
                        )
                    ) || (combat && kind == Given::Static && what == Some("BlockRestrict"))
                        // D-1466. Only the unconditional global scope.
                        || (kind==Given::Static && what==Some("CantPreventDamage")
                            && until_end_of_turn && !combat && !while_source
                            && about.is_none() && watched_player.is_none())
                        // D-1065. A per-creature tax for attacking
                        // this player lasts independently of the source.
                        || (kind==Given::Static && what==Some("CantAttackUnless")
                            && until_your_turn_begins && !combat && !while_source
                            && about.is_none() && watched_player.is_none() && !noted
                            && self.records.iter().any(|(n,s)|n==name && s.get("Cost").is_some_and(|cost|
                                cost.parse::<u32>().is_ok_and(|n|n>0)
                                && require_fields(s,&[("Mode","CantAttackUnless"),("ValidCard","Creature"),
                                    ("Target","You"),("Cost",cost)]).is_some())))
                        // D-954, D-1339. The rule follows the player through cleanup.
                        || (kind == Given::Static && matches!(what,Some("NumLoyaltyAct" | "IgnoreLegendRule"))
                            && until_end_of_turn && !combat && !while_source
                            && about.is_none() && watched_player.is_none() && !noted)
                        // D-1684. A temporary token multiplier, with
                        // no stored objects and a single controller.
                        || (kind == Given::Replacement && what == Some("CreateToken")
                            && until_end_of_turn && !combat && !while_source
                            && about.is_none() && watched_player.is_none() && !noted)
                        // D-898. An owner-based replacement applies
                        // until cleanup independently of any spell.
                        || (kind == Given::Replacement && what == Some("Moved")
                            && until_end_of_turn && !combat && !while_source
                            && about.is_none() && watched_player.is_none()
                            && self.records.iter().any(|(n, s)| n == name
                                && s.get("ActiveZones") == Some("Command")
                                && s.get("Destination") == Some("Graveyard")))
                        // D-1393, D-2246. Fixed generic discount by type or historic status.
                        || (kind==Given::Static && what==Some("ReduceCost")
                            && !combat && !while_source && !noted
                            && about.is_none() && watched_player.is_none()
                            && (until_your_turn_begins || (until_end_of_turn && !until_your_next_turn))
                            && self.records.iter().any(|(n,s)| n==name && lasting_discount(s)))
                        // D-892. A general rule for casting spells.
                        || (kind == Given::Static
                            && what == Some("RaiseCost")
                            && !combat
                            && !while_source
                            && about.is_none()
                            && watched_player.is_none());
                if !known {
                    self.block(format!(
                        "Effect:{} {}",
                        if kind == Given::Static {
                            "static"
                        } else {
                            "repl"
                        },
                        what.unwrap_or("?")
                    ));
                    carried = None;
                    continue;
                }
                match self.grant(kind, name, ',') {
                    Some(given)
                        if given.iter().any(|&i| {
                            matches!(
                                &self.granted[i as usize],
                                AbilityDef::CombatRule {
                                    affected: Affected::Remembered,
                                    rule: CombatRule::Goad
                                }
                            )
                        }) && (!while_source
                            || until_end_of_turn
                            || combat
                            || !matches!(chain.effects.as_slice(), [Effect::Suspect{what:ObjRef::Target(t),..}]
                                 if about==Some(ObjRef::Target(*t)))) =>
                    {
                        self.block("Effect:expected a lasting goad on the suspected target");
                        carried = None;
                    }
                    Some(given)
                        if given.iter().any(|i| {
                            matches!(&self.granted[*i as usize],
                      AbilityDef::CantBeCountered { spells:Some(s) } if s.cast.is_some())
                        }) && (!until_end_of_turn
                            || until_your_next_turn
                            || while_source
                            || about.is_some()
                            || watched_player.is_some()) =>
                    {
                        self.block("Effect:caster protection must last this turn");
                        carried = None;
                    }
                    // A static ability that changes characteristics is not
                    // something a lasting effect carries.
                    Some(given)
                        if given.iter().any(|i| {
                            matches!(self.granted[*i as usize], AbilityDef::Static { .. })
                        }) =>
                    {
                        self.block("Effect:static Continuous");
                        carried = None;
                    }
                    Some(given)
                        if given.iter().any(|i| {
                            matches!(
                                self.granted[*i as usize],
                                AbilityDef::Replacement {
                                    with: ReplaceWith::Redirect(
                                        card_model::DamageRedirect::Remembered
                                    ),
                                    ..
                                }
                            )
                        }) && !matches!(
                            about,
                            Some(ObjRef::Target(_) | ObjRef::This | ObjRef::Triggering)
                        ) =>
                    {
                        self.block("Effect:redirect needs one remembered permanent");
                        carried = None;
                    }
                    Some(given)
                        if about.is_none()
                            && given.iter().any(|i| {
                                matches!(
                                    self.granted[*i as usize],
                                    AbilityDef::Replacement {
                                        replaces: Replaces::Damage {
                                            by: Some(ObjFilter::Remembered),
                                            ..
                                        },
                                        with: ReplaceWith::Scale(_)
                                    }
                                )
                            }) =>
                    {
                        self.block("Effect:damage multiplier needs a remembered dealer");
                        carried = None;
                    }
                    Some(given) => abilities.extend(given),
                    None => carried = None,
                }
            }
        }
        // "Until end of turn, whenever …", "whenever … this turn": delayed
        // triggered abilities with a stated duration, which trigger every time
        // until it ends (CR 603.7b, D-106) — on no object, from no zone.
        let mut triggers = Vec::new();
        if let Some(names) = rd.get("Triggers")
            && !(about == Some(ObjRef::Target(0))
                && !was
                && chain.targets.len() == 1
                && chain.groups.is_empty()
                && chain.targets[0].requires_creature()
                && self.duplicate_combat_grant(rec, names).is_some())
        {
            // A boon triggers once ("when you next cast …"), on an event the
            // engine's one-shot delayed abilities don't watch yet.
            if rd.get("Boon").is_some() {
                self.block("Effect:Boon (triggers once)");
                carried = None;
            } else if while_source
                || ((until_your_turn_begins || until_your_next_turn)
                    && (about.is_some() || watched_player.is_some()))
                || (until_your_next_turn && !abilities.is_empty())
            {
                self.block("Effect:Triggers for this duration");
                carried = None;
            } else if noted {
                // "Whenever one of those cards …": not built (the cards an effect
                // remembered can be in hidden zones; no card has been read).
                self.block("Effect:Triggers about remembered cards");
                carried = None;
            } else {
                match self.grant(Given::Triggered, names, ',') {
                    Some(given) => {
                        for &i in &given {
                            if until_your_next_turn
                                && !matches!(
                                    &self.granted[i as usize],
                                    AbilityDef::Triggered {
                                        when: Trigger::Cast {
                                            by: Who::You,
                                            copies: false,
                                            ..
                                        },
                                        ..
                                    }
                                )
                            {
                                self.block("Effect:Triggers for this duration");
                                carried = None;
                            }
                            if let Some(why) = lasting_trigger_gap(&self.granted[i as usize]) {
                                self.block(why);
                                carried = None;
                            }
                        }
                        triggers.extend(given);
                    }
                    None => carried = None,
                }
            }
        }
        self.in_effect = was;
        if rd.get("Abilities").is_some() {
            self.block("Effect:Abilities");
            carried = None;
        }
        // (The effect's name is shown nowhere.)
        rd.get("Name");
        carried?;
        // D-487. Bind the player to a single listener for combat damage
        // for this turn. Never silently discard a remembered player.
        let watches = |i: &u16| {
            matches!(
                self.granted[*i as usize],
                AbilityDef::Triggered {
                    when: Trigger::Damage {
                        to: DamageTo::RememberedPlayer,
                        ..
                    },
                    ..
                }
            )
        };
        if (watched_player.is_some() || triggers.iter().any(watches))
            && !(watched_player.is_some()
                && abilities.is_empty()
                && until_end_of_turn
                && matches!(triggers.as_slice(),[i] if watches(i)))
        {
            self.block("Effect:unpaired remembered player");
            return None;
        }
        if abilities.iter().any(|&i| {
            matches!(
                self.granted[i as usize],
                AbilityDef::PlayerRule {
                    rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::GraveyardCreatureThisTurn),
                    ..
                }
            )
        }) && (abilities.len() != 1
            || !triggers.is_empty()
            || !until_end_of_turn
            || while_source
            || until_your_next_turn
            || combat
            || about.is_some())
        {
            self.block("Effect:expected one graveyard allowance until cleanup");
            return None;
        }
        if abilities.is_empty() && triggers.is_empty() {
            self.block("Effect:nothing");
            return None;
        }
        // D-879. Each resolution grants one cast, even if the
        // mill spans several graveyards or different zones.
        let casts_among = abilities.iter().any(|&i| {
            matches!(
                &self.granted[i as usize],
                AbilityDef::PlayerRule {
                    rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::MilledThisTurn),
                    ..
                }
            )
        });
        if casts_among != among
            || (among
                && (abilities.len() != 1
                    || !triggers.is_empty()
                    || !until_end_of_turn
                    || while_source
                    || until_your_next_turn
                    || expires.is_some()))
        {
            self.block("Effect:expected a single cast among milled cards this turn");
            return None;
        }
        if !milled
            && abilities.iter().any(|&i| {
                matches!(
                    &self.granted[i as usize],
                    AbilityDef::PlayerRule {
                        rule: PlayerRule::PlayThose { or_exile: true, .. },
                        ..
                    }
                )
            })
        {
            self.block("Effect:permission needs one preceding mill");
            return None;
        }
        if let Some(zone) = expires {
            // ExileOnMoved removes the entire effect as soon as
            // a remembered card leaves. Only a single permission
            // on a single object can use CR 400.7 this way.
            let [index] = abilities.as_slice() else {
                self.block("Effect:expected one permission");
                return None;
            };
            let cast =
                self.oracle_says("you may cast target ") && !self.oracle_says("you may play");
            let (from, cards) = match &mut self.granted[*index as usize] {
                AbilityDef::PlayerRule {
                    who: Who::You,
                    only_if: None | Some(Condition::AttackedWithToken),
                    rule:
                        PlayerRule::PlayThose {
                            zone,
                            cards,
                            or_exile,
                            ..
                        },
                } if *or_exile == milled => (*zone, Some(cards)),
                AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::WithoutManaCost(card_model::FreeCast::Exile { .. }),
                    ..
                }) => (PlayZone::Exile, None),
                _ => {
                    self.block("Effect:expected a play permission");
                    return None;
                }
            };
            if from != zone
                || forgets
                || !triggers.is_empty()
                || while_source
                || until_your_turn_begins
            {
                self.block("Effect:other zone or duration for a permission");
                return None;
            }
            // Some graveyard scripts name a target type and
            // leave out nonLand. A land face cannot be played
            // under a permission to *cast* the chosen card.
            if grave
                && cast
                && let Some(cards) = cards
                && cards.is_empty()
            {
                cards.push(Selector {
                    not_types: vec![CardType::Land],
                    ..Default::default()
                });
            }
        }
        // D-955. A private look and its life price belong to
        // the same rule on the player until cleanup.
        if abilities.iter().any(|&i| {
            matches!(
                &self.granted[i as usize],
                AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::LibraryTopLife,
                    ..
                })
            )
        }) && (abilities.len() != 2
            || !until_end_of_turn
            || while_source
            || combat
            || about.is_some()
            || watched_player.is_some()
            || !triggers.is_empty())
        {
            self.block("Effect:top-card life permission scope");
            return None;
        }
        if !noted
            && abilities.iter().any(|&i| {
                matches!(
                    &self.granted[i as usize],
                    AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::WithoutManaCost(_),
                        ..
                    })
                )
            })
        {
            self.block("Effect:free play needs remembered cards");
            return None;
        }
        // CR 611.2c. A global limit has no object to remember.
        // A requirement about "those permanents" uses only the
        // set of objects fixed by the preceding instruction.
        if combat {
            let valid = abilities.iter().all(|&i| match &self.granted[i as usize] {
                AbilityDef::PlayerRule {
                    who: Who::Any,
                    rule:
                        PlayerRule::ChooseBlocks {
                            attacking_player: false,
                        },
                    only_if: None,
                }
                | AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule:
                        CombatRule::MaxOpponentBlockers(_)
                        | CombatRule::Assignment(card_model::CombatAssignment::NoDamage),
                } => about.is_none(),
                AbilityDef::CombatRule {
                    affected: Affected::All(s),
                    rule:
                        CombatRule::CantAttackAt {
                            on: Taxed::You,
                            unless: None,
                        },
                } if *s
                    == (Selector {
                        types: vec![CardType::Creature],
                        ..Selector::default()
                    }) =>
                {
                    about.is_none() && rd.rec.get("Duration") == Some("UntilEndOfCombat")
                }
                AbilityDef::CombatRule {
                    affected: Affected::Remembered,
                    rule: CombatRule::MustAttack | CombatRule::MustBlock,
                } => noted && chain.noted_at == Some("Battlefield"),
                _ => false,
            });
            // CR 603.7b. A combat duration can watch the
            // original target once for each combat damage event.
            let watch = abilities.is_empty()
                && about == Some(ObjRef::Target(0))
                && chain.targets == [TargetFilter::Creature]
                && chain.groups.is_empty()
                && rd.rec.get("Duration") == Some("UntilEndOfCombat")
                && matches!(triggers.as_slice(), [i] if matches!(
                    self.granted[*i as usize],
                    AbilityDef::Triggered {when:Trigger::Damage {
                        by:Some(ObjFilter::Remembered), to:DamageTo::Player(_),
                        combat:Some(true), per:DamagePer::Each,
                    }, once_each_turn:false,..}
                ));
            if !valid || (!triggers.is_empty() && !watch) || grave || forgets || expires.is_some() {
                self.block("Effect:unsupported rule for this combat");
                return None;
            }
        }
        // D-1189. On an exile permission, EffectOwner$ You
        // names the controller of this resolving ability, the
        // same player as Forge's default (CR 109.5).
        if noted
            && chain.noted_at == Some("Exile")
            && rd.rec.get("ForgetOnMoved") == Some("Exile")
            && rd.rec.get("EffectOwner") == Some("You")
            && triggers.is_empty()
            && matches!(abilities.as_slice(), [i] if matches!(
                self.granted[*i as usize],
                AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: PlayerRule::PlayThose { zone: PlayZone::Exile, .. },
                    ..
                } | AbilityDef::AlternativeCost(AltCost{
                    kind: AltKind::WithoutManaCost(card_model::FreeCast::ExileInstantSorcery),
                    ..
                })
            ))
        {
            rd.get("EffectOwner");
        }
        if noted
            && chain.note_moved_target.get()
            && !matches!(abilities.as_slice(),[i] if matches!(
                self.granted[*i as usize],
                AbilityDef::PlayerRule {
                    who:Who::You,only_if:None,
                    rule:PlayerRule::PlayThose {zone:PlayZone::Exile,or_exile:false,..}
                }
            ))
        {
            self.block("Effect:expected one permission for the exiled target");
            return None;
        }
        // Other lasting effects about "those cards" carry only a permission.
        if noted
            && !combat
            && abilities.iter().any(|i| {
                !matches!(
                    self.granted[*i as usize],
                    AbilityDef::PlayerRule {
                        rule: PlayerRule::PlayThose { .. }
                            | PlayerRule::CastOneExiledSpell
                            | PlayerRule::ZoneSpell(card_model::ZoneSpell::MilledThisTurn),
                        ..
                    } | AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::WithoutManaCost(
                            card_model::FreeCast::Exile { .. }
                                | card_model::FreeCast::ExileInstantSorcery
                                | card_model::FreeCast::ExileArtifactSubtype(_)
                        ),
                        ..
                    })
                )
            })
        {
            self.block("Effect:remembered cards and other rules");
            return None;
        }
        if until_your_next_end_step
            && !matches!(abilities.as_slice(),[i] if matches!(
                self.granted[*i as usize],
                AbilityDef::PlayerRule {
                    who:Who::You,only_if:None,
                    rule:PlayerRule::PlayThose {zone:PlayZone::Exile,..}
                }
            ))
        {
            self.block("Effect:expected play permission for exiled cards");
            return None;
        }
        let mut parts = Vec::new();
        let lasting = |abilities, about| Effect::Lasting {
            abilities,
            about,
            until_end_of_turn,
            while_source,
            until_your_next_turn,
            until_your_turn_begins,
            until_your_next_end_step,
        };
        if include_source {
            // CR 508.1d. Impose a requirement on each remembered
            // creature, independent of the other creature lasting.
            if !until_end_of_turn
                || while_source
                || until_your_next_turn
                || !triggers.is_empty()
                || !abilities.iter().all(|i| {
                    matches!(
                        self.granted[*i as usize],
                        AbilityDef::CombatRule {
                            affected: Affected::Remembered,
                            rule: CombatRule::MustAttack | CombatRule::MustBlock
                        }
                    )
                })
            {
                self.block("Effect:expected combat requirements this turn");
                return None;
            }
            parts.push(lasting(abilities.clone(), Some(ObjRef::This)));
        }
        if combat && !abilities.is_empty() {
            let about = if rd.rec.get("Duration") == Some("UntilHostLeavesPlayOrEndOfCombat") {
                Some(ObjRef::This)
            } else {
                about
            };
            parts.push(Effect::CombatLasting { abilities, about });
        } else if !abilities.is_empty() {
            parts.push(lasting(abilities, about));
        }
        // Each is about what the effect remembers (its `IsRemembered`), fixed now
        // (CR 603.7c); "this" is its source (603.7d–e).
        for ability in triggers {
            parts.push(Effect::DelayedTrigger {
                ability,
                window: if combat {
                    DelayWindow::ThisCombat
                } else if until_your_turn_begins {
                    // D-2141. The listener lasts through all intervening turns.
                    DelayWindow::UntilYourTurn
                } else if until_your_next_turn {
                    DelayWindow::ThroughNextTurn
                } else if until_end_of_turn {
                    DelayWindow::ThisTurn
                } else {
                    DelayWindow::Next
                },
                player: watched_player,
                amount: None,
                objects: about,
                one: matches!(
                    about,
                    Some(ObjRef::Target(_) | ObjRef::This | ObjRef::Triggering)
                ),
                every_time: true,
            });
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Effect::Seq(parts)
        })
    }
}
