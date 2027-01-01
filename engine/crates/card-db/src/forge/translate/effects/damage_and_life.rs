//! Read damage sources, recipients, amounts and life-setting effects.

use super::super::{Chain, Named, Rd, Tx, require_fields};
use card_model::{
    AbilityDef, Amount, Calc, CardType, Cmp, Condition, DamageBy, DamageTo, Effect, Measure,
    ObjRef, PlayerRef, ReplaceWith, Replaces, Selector, TargetFilter, TargetRef,
};

impl<'a> Tx<'a> {
    pub(super) fn deal_damage(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-1466. This marker can be redundant with a preceding
        // unconditional prohibition that is already in force.
        if rd.rec.get("NoPrevention") == Some("True")
            && let Some(Effect::Lasting {
                abilities,
                about: None,
                until_end_of_turn: true,
                ..
            }) = chain.effects.last()
            && abilities.iter().any(|&i| {
                matches!(
                    self.granted[i as usize],
                    AbilityDef::CantPreventDamage(card_model::Unpreventable::All)
                )
            })
        {
            rd.get("NoPrevention");
        }
        if chain.damage_map_start {
            rd.get("DamageMap");
        }
        let source = rd.get("DamageSource");
        let parent = if source == Some("ParentTarget") {
            Some(self.parent_permanent(chain)?)
        } else {
            None
        };
        let slot = if let Some(index) = parent
            && rd.rec.get("TargetUnique").is_some()
        {
            Some(self.distinct_parent_recipient(rd, chain, Some(ObjRef::Target(index)))?)
        } else {
            self.target(rd, chain, false)
        };
        let to = match slot {
            Some(slot) => Some(TargetRef::Target(slot)),
            // One instruction can narrow the remembered
            // player to the opponents among those players.
            None if self.each == Some(PlayerRef::Each)
                && rd.rec.get("Defined") == Some("Player.Opponent+IsRemembered")
                && source.is_none() =>
            {
                rd.get("Defined");
                Some(TargetRef::Players(PlayerRef::EachOpponent))
            }
            // CR 608.2h. A spell's controller can change
            // between targeting this permanent and resolution.
            None if triggered
                && self.trig.targeting_spell
                && rd.rec.get("Defined") == Some("TriggeredSourceController")
                && source.is_none() =>
            {
                rd.get("Defined");
                Some(TargetRef::Players(PlayerRef::TriggeringController))
            }
            None if triggered
                && self.trig.it.contains(&"TriggeredAttacker")
                && rd.rec.get("Defined") == Some("TriggeredAttackerController")
                && source == Some("TriggeredAttackerLKICopy") =>
            {
                rd.get("Defined");
                Some(TargetRef::Players(PlayerRef::TriggeringController))
            }
            None if rd.rec.get("Defined") == Some("ChosenPlayer")
                && self.granting == 0
                && !self.in_delayed
                && !self.in_effect =>
            {
                rd.get("Defined");
                Some(TargetRef::Players(PlayerRef::ChosenAtEntry))
            }
            None if triggered
                && self.trig.damage_recipient
                && rd.rec.get("Defined") == Some("TriggeredTarget")
                && rd.rec.get("ValidTgts").is_none()
                && source.is_none() =>
            {
                rd.get("Defined");
                Some(TargetRef::EventRecipient)
            }
            None if (chain.tap_x
                || triggered
                    && self.trig.it == ["TriggeredCard", "TriggeredAttacker"]
                    && self.granting == 0
                    && !self.in_delayed
                    && !self.in_effect)
                && rd.rec.get("Defined")
                    == Some(
                        "TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender",
                    ) =>
            {
                rd.get("Defined");
                Some(TargetRef::AttackDestination)
            }
            None => self.recipient(rd, chain, triggered),
        };
        let by = match source {
            None => DamageBy::This,
            // D-783. A granted trigger has the permanent
            // carrying it as its source (CR 113.7).
            // CR 603.7d–e. Damage is dealt by the source of the creating effect.
            Some("EffectSource") if triggered && self.in_effect && self.in_trigger => {
                DamageBy::This
            }
            Some("Self") if triggered && self.granting > 0 && !self.in_effect => DamageBy::This,
            Some("TriggeredCard") if triggered => DamageBy::Triggering,
            Some("TriggeredCardLKICopy")
                if triggered && self.trig.named("TriggeredCard") == Some(Named::It) =>
            {
                DamageBy::Triggering
            }
            Some("TriggeredAttackerLKICopy")
                if triggered && self.trig.it.contains(&"TriggeredAttacker") =>
            {
                DamageBy::Triggering
            }
            Some("TriggeredTarget" | "TriggeredTargetLKICopy")
                if triggered && self.trig.named("TriggeredTarget") == Some(Named::It) =>
            {
                DamageBy::Triggering
            }
            Some("ParentTarget") => DamageBy::Target(parent?),
            // "Target creature deals damage …": the chain's one target, a
            // permanent (it deals the damage as it last existed, CR 608.2h).
            Some("Targeted")
                if chain.targets.len() == 1
                    && matches!(
                        chain.targets[0],
                        TargetFilter::Creature | TargetFilter::Permanent(_)
                    ) =>
            {
                chain.refers_to_targets.set(true);
                DamageBy::Target(0)
            }
            Some(other) => {
                self.block(format!("param:DealDamage.DamageSource={other}"));
                return None;
            }
        };
        // ParentTargeted is that same permanent, even though this link
        // has a different target. Read its power here, after any pump.
        self.damage_parent = parent;
        let mut when_kicked = None;
        let amount = rd.get("NumDmg").and_then(|n| {
            // D-2205. Bind to the Army only in a remembered
            // reflexive trigger. Validation proves the parent.
            if triggered
                && self.in_delayed
                && chain.noted_at == Some("Battlefield")
                && to == Some(TargetRef::Target(0))
                && rd.rec.get("ValidTgts") == Some("Creature.OppCtrl")
                && self.svar(n) == Some("TriggerRemembered$CardPower")
            {
                return Some(Amount::AmassedPower);
            }
            if let Some(slot) = parent
                && rd.rec.get("ExcessDamage").is_none()
                && rd.rec.get("ExcessDamageCondition").is_none()
                && let Some((then, otherwise)) = self.kicked_power(n, slot)
            {
                when_kicked = Some(then);
                return Some(otherwise);
            }
            // D-1874. The same power expression can be written
            // directly on the damage link instead of an SVar.
            if n == "ParentTargeted$CardPower"
                && !self.face.svars.contains_key(n)
                && let Some(slot) = parent
            {
                return Some(Amount::OfTarget {
                    slot,
                    what: Measure::Power,
                });
            }
            // D-1791. Count spells from this recipient's perspective
            // only when the recipient is the triggering caster.
            if triggered
                && self.trig.spell
                && to == Some(TargetRef::Players(PlayerRef::TriggeringPlayer))
                && rd.rec.get("Defined") == Some("TriggeredActivator")
                && self.face.svars.get(n).is_some_and(|v| {
                    v.starts_with("Count$ThisTurnCast_")
                        && v.ends_with("ControlledBy TriggeredActivator")
                })
            {
                let filter = self
                    .svar(n)?
                    .strip_prefix("Count$ThisTurnCast_")?
                    .strip_suffix("ControlledBy TriggeredActivator")?;
                if !filter.ends_with(['.', '+']) || filter.contains([',', '$']) {
                    self.block("expr:unsupported caster-relative spell filter");
                    return None;
                }
                let base = self.cast_this_turn(&format!("{filter}YouCtrl"))?;
                return Some(Amount::PerPlayer(Box::new(base)));
            }
            self.amount(n, chain)
        });
        self.damage_parent = None;
        let by = if rd.rec.get("ExcessDamage") == Some("TargetedController")
            && rd.rec.get("ExcessDamageCondition").is_none()
            && matches!(rd.rec.get("ValidTgts"), Some("Creature" | "Creature.Other"))
            && matches!(rd.rec.get("TargetMax"), None | Some("1"))
            && matches!(to, Some(TargetRef::Target(_)))
            && source.is_none()
            && !chain.damage_map_start
        {
            // D-1629. This instruction itself sends excess to
            // the creature's controller (CR 120.4a).
            rd.get("ExcessDamage");
            DamageBy::ThisWithExcess
        } else if rd.rec.get("ExcessDamage").is_some()
            || rd.rec.get("ExcessDamageCondition").is_some()
        {
            let DamageBy::Target(i) = by else {
                self.block("param:DealDamage.ExcessDamage");
                return None;
            };
            if rd.get("ExcessDamage") != Some("ThisTargetedController")
                || rd.get("ExcessDamageCondition") != Some("Card.withTrample")
                || rd.rec.get("ValidTgts") != Some("Creature.YouDontCtrl")
                || parent != Some(i)
                || chain.damage_map_start
                || !matches!(amount,Some(Amount::OfTarget{slot,what:Measure::Power}) if slot==i)
            {
                self.block("param:DealDamage.ExcessDamage");
                return None;
            }
            DamageBy::TramplingTarget(i)
        } else {
            by
        };
        let to = to?;
        let hit = |amount| Effect::DealDamage { to, amount, by };
        let base = hit(amount?);
        Some(if let Some(amount) = when_kicked {
            Effect::IfElse {
                test: Condition::Compare {
                    amount: Amount::IfKicked {
                        then: 1,
                        otherwise: 0,
                    },
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: Box::new(hit(amount)),
                otherwise: Box::new(base),
            }
        } else {
            base
        })
    }

    pub(super) fn set_life(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let who = self.player_subject(rd, chain, triggered)?;
        let text = rd.get("LifeAmount")?;
        // D-812. Keep signed life totals out of unsigned X
        // and read them when this instruction resolves.
        let amount = if let Ok(n) = text.parse::<u32>() {
            Amount::Fixed(n)
        } else if self.each.is_some() {
            self.per_player_amount(text)??
        } else {
            match (self.svar(text)?, who) {
                ("TargetedPlayer$LifeTotal/Twice", PlayerRef::Target(0))
                    if chain.targets.len() == 1 =>
                {
                    chain.refers_to_targets.set(true);
                    Amount::Calc(Box::new(Amount::LifeOf(who)), Calc::Times(2))
                }
                ("Count$YourLifeTotal/Twice", PlayerRef::You) => {
                    Amount::Calc(Box::new(Amount::LifeOf(who)), Calc::Times(2))
                }
                (
                    "PlayerCountDefinedTriggeredSourceController$LifeTotal/Twice",
                    PlayerRef::TriggeringController,
                ) if triggered && rec.get("Defined") == Some("TriggeredSourceController") => {
                    Amount::Calc(Box::new(Amount::LifeOf(who)), Calc::Times(2))
                }
                ("Count$ValidLibrary Card.YouOwn", PlayerRef::You) => Amount::LibraryOf(who),
                (
                    "PlayerCountPlayers$LowestLifeTotal" | "PlayerCountPlayers$HighestLifeTotal",
                    PlayerRef::Each,
                )
                | (
                    "Count$YourStartingLife"
                    | "Count$YourStartingLife/HalfUp"
                    | "Count$YourStartingLife/HalfDown",
                    PlayerRef::You,
                ) => self.expr(text)?,
                (value, PlayerRef::You)
                    if value.starts_with("Count$CardCounters.")
                        || value.starts_with("Count$Valid ") =>
                {
                    self.expr(text)?
                }
                _ => {
                    self.block("SetLife:unsupported amount or player");
                    return None;
                }
            }
        };
        Some(Effect::SetLife { who, amount })
    }

    pub(super) fn each_damage(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let fixed = match rd.get("NumDmg") {
            Some("Count$CardPower") => None,
            Some("1") => Some(1),
            _ => {
                self.block("EachDamage:unsupported source amount");
                return None;
            }
        };
        rd.get("DamageDesc");
        let (sources, recipient) = match (
            rd.get("ValidCards"),
            rd.get("DefinedDamagers"),
            rd.get("EachToItself"),
        ) {
            (Some(group @ ("Creature" | "Creature.tapped")), None, Some("True"))
                if fixed.is_none()
                    && rd.rec.get("ValidTgts").is_none()
                    && rd.rec.get("Defined").is_none() =>
            {
                (self.selector(group)?, None)
            }
            (Some("Dragon.YouCtrl"), None, None)
                if triggered
                    && fixed.is_some()
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && rd.rec.get("ValidTgts").is_none()
                    && rd.get("Defined") == Some("TriggeredAttackerLKICopy") =>
            {
                (self.selector("Dragon.YouCtrl")?, Some(ObjRef::Triggering))
            }
            (None, Some(raw), None) if raw.starts_with("Valid ") => {
                let sources = self.permanent_selector(&raw[6..])?;
                let i = if rd.rec.get("ValidTgts").is_some()
                    && matches!(rd.get("Defined"), None | Some("Targeted"))
                {
                    self.target(rd, chain, false)?
                } else if rd.rec.get("ValidTgts").is_none()
                    && matches!(rd.get("Defined"), Some("Targeted" | "ParentTarget"))
                {
                    chain.refers_to_targets.set(true);
                    self.parent_permanent(chain)?
                } else {
                    self.block("EachDamage:unsupported target");
                    return None;
                };
                if !chain.targets[i as usize].requires_creature() {
                    self.block("EachDamage:expected a creature");
                    return None;
                }
                (sources, Some(ObjRef::Target(i)))
            }
            _ => {
                self.block("EachDamage:unsupported recipients or sources");
                return None;
            }
        };
        Some(Effect::DamageByEach {
            sources,
            recipient,
            fixed,
        })
    }

    /// D-2269. Forge uses the same remembered-group spelling for a
    /// creature check and a permanent check. The printed condition
    /// determines what to test if the recipient later changes type.
    pub(super) fn group_death_scope(&mut self, rd: &Rd<'a>, damage: &Effect) -> Option<bool> {
        let clear = rd.rec.get("SubAbility")?;
        let defined = rd.get("ReplaceDyingDefined")?;
        if !self.memory
            || self.in_effect
            || self.in_delayed
            || !matches!(
                damage,
                Effect::DamageEach {
                    amount: Amount::Fixed(1..),
                    ..
                }
            )
            || rd.get("RememberDamaged") != Some("True")
        {
            return None;
        }
        require_fields(
            rd.rec,
            &[
                ("SP", "DamageAll"),
                ("ValidCards", rd.rec.get("ValidCards")?),
                ("NumDmg", rd.rec.get("NumDmg")?),
                ("RememberDamaged", "True"),
                ("ReplaceDyingDefined", defined),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;

        let oracle = self.face.oracle.as_deref()?.to_lowercase();
        let mut conditions =
            oracle.match_indices(" dealt damage this way would die this turn, exile it instead.");
        let (at, _) = conditions.next()?;
        if conditions.next().is_some() {
            return None;
        }
        let subject = &oracle[..at];
        if subject.ends_with("if a creature")
            && matches!(defined, "Remembered" | "Remembered.Creature")
        {
            Some(true)
        } else if subject.ends_with("if a permanent") && defined == "Remembered" {
            Some(false)
        } else {
            None
        }
    }

    /// CR 614.4, 704.4. Install the replacement before checking
    /// state-based actions. The first instruction supplies the
    /// actual hits or refers to a target chosen earlier.
    pub(super) fn exile_on_death(
        &mut self,
        first: Effect,
        replaces: Replaces,
        about: ObjRef,
    ) -> Option<Effect> {
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces,
            with: ReplaceWith::Exile,
        });
        Some(Effect::Seq(vec![
            first,
            Effect::Lasting {
                abilities: vec![index],
                about: Some(about),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        ]))
    }

    pub(super) fn damage_all(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        api: &str,
    ) -> Option<Effect> {
        let amount = rd.get("NumDmg").and_then(|n| self.amount(n, chain));
        let players = match rd.get("ValidPlayers") {
            None => None,
            Some("Player") => Some(Effect::DamageEachPlayer {
                amount: amount.clone()?,
            }),
            Some("Player.Opponent" | "Opponent")
                if triggered
                    && rd.rec.get("ValidCards").is_none()
                    && match rd.rec.get("DamageSource") {
                        Some("TriggeredTargetLKICopy") => {
                            self.trig.named("TriggeredTarget") == Some(Named::It)
                        }
                        Some("TriggeredCard") => self.trig.spell,
                        _ => false,
                    } =>
            {
                rd.get("DamageSource");
                Some(Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::EachOpponent),
                    amount: amount.clone()?,
                    by: DamageBy::Triggering,
                })
            }
            Some("Player.Opponent" | "Opponent") => Some(Effect::DealDamage {
                to: TargetRef::Players(PlayerRef::EachOpponent),
                amount: amount.clone()?,
                by: DamageBy::This,
            }),
            Some("OppNonTriggeredTarget")
                if triggered
                    && self.trig.is_player("TriggeredTarget")
                    && rd.rec.get("ValidCards").is_none() =>
            {
                let by = match rd.get("DamageSource") {
                    None => DamageBy::This,
                    Some("TriggeredSource") => match self.trig.named("TriggeredSource") {
                        Some(Named::This) => DamageBy::This,
                        Some(Named::It) => DamageBy::Triggering,
                        None => {
                            self.block("DamageAll:missing unique triggering source");
                            return None;
                        }
                    },
                    Some(_) => {
                        self.block("param:DamageAll.DamageSource");
                        return None;
                    }
                };
                Some(Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::OtherOpponents),
                    amount: amount.clone()?,
                    by,
                })
            }
            Some(other) => {
                self.block(format!("param:DamageAll.ValidPlayers={other}"));
                return None;
            }
        };
        // CR 120.4b–c (2026-11-06): one source, one simultaneous
        // instruction including both permanents and players. A targeting
        // restriction (ValidTgts) is still a blocker.
        Some(match players {
            Some(players) if rd.rec.get("ValidCards").is_none() => players,
            _ => {
                let cards = Effect::DamageEach {
                    each: self.valid_cards(rd, api)?,
                    amount: amount?,
                };
                match players {
                    Some(players) => Effect::Together(vec![cards, players]),
                    None => cards,
                }
            }
        })
    }

    pub(super) fn exchange_life_totals(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let rule = match (
            rec.get("ValidTgts"),
            rec.get("TargetMin"),
            rec.get("TargetMax"),
        ) {
            (Some("Opponent"), None, None) => card_model::LifeExchange::Opponent,
            (Some("Player"), Some("2"), Some("2")) => card_model::LifeExchange::Players,
            _ => {
                self.block("ExchangeLife:expected one opponent or two players");
                return None;
            }
        };
        self.target_slots(rd, chain, false)?;
        Some(Effect::ExchangeLifeTotals(rule))
    }

    pub(super) fn exchange_life_stat(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let stat = match rd.get("Mode") {
            Some("Power") => card_model::CreatureStat::Power,
            Some("Toughness") => card_model::CreatureStat::Toughness,
            _ => {
                self.block("ExchangeLifeVariant:unsupported characteristic");
                return None;
            }
        };
        if !matches!(
            (rec.get("ValidTgts"), rec.get("Defined")),
            (None, Some("You")) | (Some("Opponent" | "Player.Opponent" | "Player"), None)
        ) {
            self.block("ExchangeLifeVariant:expected one player");
            return None;
        }
        let who = self.player_subject(rd, chain, triggered)?;
        Some(Effect::ExchangeLifeWithStat { who, stat })
    }

    pub(super) fn prevent_combat_damage(&mut self) -> Option<Effect> {
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::Damage {
                unblocked: false,
                by_zone: None,
                untapped: false,
                delirium: false,
                your_turn: None,
                by: None,
                to: DamageTo::Anything,
                combat: Some(true),
            },
            with: ReplaceWith::Prevent,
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

    pub(super) fn prevent_next_damage(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let to = match self.target(rd, chain, false) {
            Some(slot) => TargetRef::Target(slot),
            None => self.recipient(rd, chain, triggered)?,
        };
        let Some(n) = rd.get("Amount") else {
            self.block("PreventDamage:no-Amount");
            return None;
        };
        Some(match self.amount(n, chain)? {
            Amount::Fixed(amount) => Effect::PreventNext { to, amount },
            amount => Effect::PreventNextCounted { to, amount },
        })
    }

    pub(super) fn amassed_power_damage(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        condition: &mut Option<Condition>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        rd.get("DamageSource");
        if !matches!(&*condition,Some(Condition::Compare{amount:Amount::Noted(cards),cmp:Cmp::Exactly,n:1})
            if cards.as_slice()==[Selector{types:vec![CardType::Creature],..Default::default()}])
            || rec.get("ConditionDefined") != Some("Remembered")
            || rd.get("ValidCards") != Some("Creature.nonArmy")
            || rd.get("NumDmg").and_then(|n| self.svar(n)) != Some("Remembered$CardPower")
            || !chain.targets.is_empty()
            || !chain.groups.is_empty()
        {
            self.block("DamageAll:expected the amassed Army's power to each non-Army creature");
            return None;
        }
        *condition = None;
        Some(Effect::AmassedPowerDamage(Selector {
            types: vec![CardType::Creature],
            not_subtypes: vec!["Army".into()],
            ..Default::default()
        }))
    }

    pub(super) fn triggered_group_damage(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("DamageSource");
        rd.get("ValidCards");
        rd.get("ValidPlayers");
        if rd.get("NumDmg").and_then(|v| self.svar(v)) != Some("TriggerCount$DamageAmount") {
            self.block("DamageAll:expected damage dealt to the remembered permanent");
            return None;
        }
        Some(Effect::DealDamage {
            by: DamageBy::Triggering,
            to: TargetRef::OtherCreaturesAndPlayers,
            amount: Amount::TriggeringAmount,
        })
    }

    pub(super) fn damage_other_creatures(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        rd.get("DamageSource");
        let source = if chain.target_moved == Some((0, "Battlefield"))
            && chain.groups.is_empty()
            && let [first] = chain.effects.as_slice()
            && crate::validation::links::returned_creature_target(&chain.targets, first)
        {
            self.moved_target(chain)?;
            0
        } else {
            let slot = self.parent_permanent(chain)?;
            if !chain.targets[slot as usize].requires_creature() {
                self.block("DamageAll:expected parent creature power to each other creature");
                return None;
            }
            slot
        };
        if rd.get("ValidCards") != Some("Creature.NotDefinedTargeted")
            || rd.get("NumDmg").and_then(|name| self.svar(name)) != Some("ParentTargeted$CardPower")
        {
            self.block("DamageAll:expected parent creature power to each other creature");
            return None;
        }
        let opponents = match rd.get("ValidPlayers") {
            None => false,
            Some("Player.Opponent" | "Opponent") => true,
            Some(players) => {
                self.block(format!("DamageAll:parent damage to {players}"));
                return None;
            }
        };
        chain.refers_to_targets.set(true);
        Some(Effect::CreatureDamagesOthers { source, opponents })
    }

    pub(super) fn damage_player_and_permanents(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let only_permanents = rd.get("ValidPlayers").is_none();
        let planeswalkers = rd.get("ValidCards") == Some("Creature,Planeswalker");
        self.target(rd, chain, false)?;
        let Some(amount) = rd
            .get("NumDmg")
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| *n > 0)
        else {
            self.block("DamageAll:targeted player needs fixed damage");
            return None;
        };
        Some(Effect::DamagePlayerAndPermanents {
            amount,
            planeswalkers,
            only_permanents,
        })
    }
}
