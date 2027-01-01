//! Effects, immediate triggers and remembered groups.

use super::super::{Record, Tx, keyword, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, DamagePer, DamageTo, DelayWindow, Effect, Mode,
    ObjFilter, ObjRef, PlayerRef, ReplaceWith, Replaces, TargetFilter, TargetGroup, Trigger,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_effects(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        self.private_link_mode(input)?;
        if root == "DB"
            && !triggered
            && !priced_mode
            && self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !self.memory
            && first.head() == Some(("DB", "Effect"))
            && first.get("RememberObjects") == Some("TargetedSource")
            && first.get("StaticAbilities").is_some()
        {
            let mode = self.prevent_spell_damage(first);
            if mode.is_none() {
                self.block("Effect:unsupported prevention for target spell");
            }
            return Break(mode);
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "Effect"))
            && first.get("RememberObjects") == Some("Caster & Valid Permanent.OppCtrl")
        {
            let mode = self.damage_caster_grant(first);
            if mode.is_none() {
                self.block("Effect:unsupported damage to a granting caster");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.in_trigger
            && self.trig.it.contains(&"TriggeredAttacker")
            && self.trig.is_player("TriggeredDefendingPlayer")
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("DB", "Effect"))
            && first.get("EffectOwner") == Some("TriggeredDefendingPlayer")
            && first.get("Triggers").is_some()
        {
            return Break(self.defender_cast_watch(first).or_else(|| {
                self.block("Effect:defending player's cast watch");
                None
            }));
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.in_trigger
            && self.trig.spell
            && self.trig.player_is_you
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && first.head() == Some(("DB", "Effect"))
            && first.get("RememberObjects") == Some("TriggeredCard")
            && first.get("ConditionPresent") == Some("Card.inZoneStack")
        {
            let mode = self.resolving_spell_return(first);
            if mode.is_none() {
                self.block("Effect:unsupported resolving spell return");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Effect"))
            && first.get("RememberObjects") == Some("Targeted")
            && first.get("ValidTgts") == Some("Creature.nonLegendary")
            && first.get("ReplacementEffects").is_some()
        {
            let mode = self.next_entry_copy(first);
            if mode.is_none() {
                self.block("Effect:unsupported entry copy sequence");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_effects(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.in_trigger
            && self.trig.spell
            && first.head() == Some(("DB", "Effect"))
            && first.get("RememberObjects") == Some("TriggeredCard")
            && (first.get("ForgetOnMoved") == Some("Stack")
                || first.get("ExileOnMoved") == Some("Stack"))
            && first.get("ReplacementEffects").is_some()
        {
            return Break(self.triggered_entry(first));
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Effect"))
            && first.get("ReplacementEffects").is_some()
            && first.get("StaticAbilities").is_some_and(|exec| {
                self.records
                    .iter()
                    .any(|(name, r)| name == exec && r.get("Mode") == Some("CantTarget"))
            })
        {
            let result = self.restrict_colored_spells(first);
            if result.is_none() {
                self.block("Effect:unsupported counter and target restrictions");
            }
            return Break(result);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Effect"))
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && first.get("RememberLKI") == Some("Targeted")
            && first.get("Duration") == Some("UntilHostLeavesPlayOrEOT")
        {
            let mode = self.gain_target_activations(first);
            if mode.is_none() {
                self.block("Effect:unsupported activated ability grant");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Effect"))
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && self.from_zone == ActivationZone::Battlefield
            && first.get("TgtZone") == Some("Graveyard")
            && first.get("ExileOnMoved") == Some("Graveyard")
            && first.get("RememberObjects") == Some("Targeted")
        {
            if first.get("Triggers").is_some() {
                let mode = self.graveyard_cast_activations(first);
                if mode.is_none() {
                    self.block("Effect:expected a graveyard cast and a linked activation grant");
                }
                return Break(mode);
            }
            if first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(name, r)| name == next && r.get("ReplacementEffects").is_some())
            }) {
                let mode = self.linked_target_graveyard_spell(first);
                if mode.is_none() {
                    self.block("Effect:expected linked graveyard permission and stack replacement");
                }
                return Break(mode);
            }
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Effect"))
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && self.from_zone == ActivationZone::Battlefield
            && first.get("Triggers").is_some()
            && let Some(p) = first.get("StaticAbilities")
            && self.records.iter().any(|(name, rule)| {
                name == p
                    && rule.get("AffectedZone") == Some("Graveyard")
                    && (rule.get("MayPlayLimit").is_some() || rule.get("RaiseCost").is_some())
            })
        {
            let mode = self.graveyard_creature_finality(first);
            if mode.is_none() {
                self.block(
                    "Effect:expected a graveyard creature permission with a linked finality counter",
                );
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Effect"))
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.get("RememberObjects") == Some("ThisTargetedCard")
            && let Some(mode) = self.next_adapt(first)
        {
            return Break(Some(mode));
        }
        self.remembered_group_mode(input)?;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.combat_source
            && self.trig.is_player("TriggeredTarget")
            && !self.optional_trigger
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "ImmediateTrigger"))
            && first.get("UnlessCost").is_some()
            && first.get("ConditionCheckSVar").is_some()
        {
            let mode = self.life_checked_payment(first);
            if mode.is_none() {
                self.block("ImmediateTrigger:unsupported damage payment or consequence");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.died
            && self.trig.it_is_this
            && !self.optional_trigger
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "ImmediateTrigger"))
            && first.get("UnlessCost") == Some("PayEnergy<X>")
        {
            let mode = self.reflexive_target_energy(first);
            if mode.is_none() {
                self.block("ImmediateTrigger:unsupported energy price or remembered action");
            }
            return Break(mode);
        }
        if !priced_mode
            && matches!((triggered, root), (true, "DB") | (false, "SP"))
            && first.head() == Some((root, "Effect"))
            && first.get("Triggers").is_some_and(|key| {
                self.records.iter().any(|(n, t)| {
                    n == key
                        && t.get("Mode") == Some("SpellCast")
                        && t.get("OneOff") == Some("True")
                })
            })
            && let Some(mode) = self.next_cast_entry(first, root, false)
        {
            return Break(Some(mode));
        }
        Continue(())
    }

    pub(super) fn remaining_effects(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Effect"))
            && first.get("RememberObjects") == Some("TriggeredTarget")
            && first.get("ReplacementEffects").is_some()
            && self.trig.is_player("TriggeredTarget")
        {
            let mode = self.damage_recipient_effect(first);
            if mode.is_none() {
                self.block("Effect:unsupported damage recipient replacement");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Effect"))
            && first.get("ValidTgts") == Some("Player.wasDealtCombatDamageThisTurnBySource")
        {
            let mode = self.damaged_player_restriction(first);
            if mode.is_none() {
                self.block("Effect:unsupported damaged player restriction");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn private_link_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "DB"
            && !priced_mode
            && !self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !self.memory
            && self.from_zone == ActivationZone::Battlefield
            && ((triggered
                && first.head() == Some(("DB", "Dig"))
                && first.get("Defined") == Some("Opponent")
                && first.get("WithMayLook") == Some("True"))
                || (!triggered
                    && first.head() == Some(("DB", "Effect"))
                    && first.get("StaticAbilities").is_some()))
            && let Some(mode) = self.private_linked_play(first, triggered)
        {
            return Break(Some(mode));
        }
        Continue(())
    }

    pub(super) fn remembered_group_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "AB"
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.get("Planeswalker") == Some("True")
            && first.get("TargetMin") == Some("0")
            && first.get("TargetMax") == Some("2")
            && (first.head() == Some(("AB", "Effect"))
                && first.get("Duration") == Some("UntilYourNextTurn")
                && first.get("Triggers").is_some()
                || first.head() == Some(("AB", "Pump"))
                    && first.get("ValidTgts") == Some("Planeswalker.YouCtrl+Other")
                    && first
                        .get("SubAbility")
                        .and_then(|name| self.records.iter().find(|(s, _)| s == name))
                        .is_some_and(|(_, r)| r.head() == Some(("DB", "DelayedTrigger")))
                || first.head() == Some(("AB", "Tap"))
                    && first.get("ValidTgts") == Some("Permanent.nonLand")
                    && first
                        .get("SubAbility")
                        .and_then(|name| self.records.iter().find(|(s, _)| s == name))
                        .is_some_and(|(_, r)| {
                            r.get("KW")
                                == Some(
                                    "HIDDEN This card doesn't untap during your next untap step.",
                                )
                        }))
        {
            let result = self.remember_group(first);
            if result.is_none() {
                self.block("loyalty:unsupported target group or remembered effect");
            }
            return Break(result);
        }
        Continue(())
    }

    /// D-1273. A single optional target group survives into both
    /// instructions. Keep the original objects, even if control changes.
    fn remember_group(&mut self, first: &'a Record) -> Option<Mode> {
        let cost = first.get("Cost")?;
        let mut fields = vec![
            ("Cost", cost),
            ("Planeswalker", "True"),
            ("TargetMin", "0"),
            ("TargetMax", "2"),
        ];
        let group = TargetGroup {
            first: 0,
            min: 0,
            count: 2,
            one_graveyard: false,
            division: None,
            variable: None,
            pair: None,
        };
        let (filter, effect) = match first.head()? {
            // CR 603.7c. Unlike a separate listener per target,
            // this is a single end-step trigger for the entire group.
            ("AB", "Pump") => {
                let delayed = first.get("SubAbility")?;
                let filter = "Planeswalker.YouCtrl+Other";
                fields.extend([
                    ("AB", "Pump"),
                    ("ValidTgts", filter),
                    ("SubAbility", delayed),
                ]);
                require_fields(first, &fields)?;
                let delayed = self.sub(delayed)?;
                let action = delayed.get("Execute")?;
                require_fields(
                    delayed,
                    &[
                        ("DB", "DelayedTrigger"),
                        ("Mode", "Phase"),
                        ("Phase", "End Of Turn"),
                        ("ValidPlayer", "Player"),
                        ("Execute", action),
                        ("RememberObjects", "Targeted"),
                    ],
                )?;
                require_fields(
                    self.sub(action)?,
                    &[("DB", "Phases"), ("Defined", "DelayTriggerRememberedLKI")],
                )?;
                let filter = TargetFilter::Permanent(vec![self.permanent_selector(filter)?]);
                let ability = self.give(vec![AbilityDef::phase_group_at_end()])[0];
                (
                    filter,
                    Effect::DelayedTrigger {
                        ability,
                        window: DelayWindow::Next,
                        player: None,
                        amount: None,
                        objects: Some(ObjRef::TargetedPermanents),
                        one: false,
                        every_time: false,
                    },
                )
            }
            ("AB", "Effect") => {
                let name = first.get("Triggers")?;
                fields.extend([
                    ("AB", "Effect"),
                    ("ValidTgts", "Creature"),
                    ("Triggers", name),
                    ("ForgetOnMoved", "Battlefield"),
                    ("Duration", "UntilYourNextTurn"),
                    ("RememberObjects", "Targeted"),
                ]);
                if let Some(label) = first.get("Name") {
                    fields.push(("Name", label));
                }
                require_fields(first, &fields)?;
                let listener = self.sub(name)?;
                let action = listener.get("Execute")?;
                require_fields(
                    listener,
                    &[
                        ("Mode", "DamageDealtOnce"),
                        ("CombatDamage", "True"),
                        ("ValidSource", "Creature.IsRemembered"),
                        ("Execute", action),
                    ],
                )?;
                let draw = self.sub(action)?;
                let mut required = vec![("DB", "Draw"), ("Defined", "You")];
                if draw.get("NumCards").is_some() {
                    required.push(("NumCards", "1"));
                }
                require_fields(draw, &required)?;
                let ability = self.give(vec![AbilityDef::Triggered {
                    when: Trigger::Damage {
                        by: Some(ObjFilter::Remembered),
                        to: DamageTo::Anything,
                        combat: Some(true),
                        per: DamagePer::Source,
                    },
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(1),
                        },
                    }),
                }])[0];
                let watch = |i| Effect::DelayedTrigger {
                    ability,
                    window: DelayWindow::UntilYourTurn,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Target(i)),
                    one: true,
                    every_time: true,
                };
                (
                    TargetFilter::Creature,
                    Effect::Together(vec![watch(0), watch(1)]),
                )
            }
            ("AB", "Tap") => {
                let next = first.get("SubAbility")?;
                fields.extend([
                    ("AB", "Tap"),
                    ("ValidTgts", "Permanent.nonLand"),
                    ("SubAbility", next),
                ]);
                require_fields(first, &fields)?;
                require_fields(
                    self.sub(next)?,
                    &[
                        ("DB", "Pump"),
                        ("Defined", "Targeted"),
                        ("Duration", "Permanent"),
                        (
                            "KW",
                            "HIDDEN This card doesn't untap during your next untap step.",
                        ),
                    ],
                )?;
                let abilities = self.give(vec![AbilityDef::DoesntUntapNext]);
                let tap = |i| Effect::Tap {
                    what: ObjRef::Target(i),
                };
                let skip = |i| Effect::Lasting {
                    abilities: abilities.clone(),
                    about: Some(ObjRef::Target(i)),
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                    while_source: false,
                };
                let filter =
                    TargetFilter::Permanent(vec![self.permanent_selector("Permanent.nonLand")?]);
                (
                    filter,
                    Effect::Seq(vec![
                        Effect::Together(vec![tap(0), tap(1)]),
                        Effect::Together(vec![skip(0), skip(1)]),
                    ]),
                )
            }
            _ => return None,
        };
        Some(Mode {
            targets: vec![filter; 2],
            groups: vec![group],
            effect,
        })
    }

    /// CR 603.7 and 614.12. A replacement for the exact spell
    /// named by the trigger, including a trigger carried by mana.
    fn triggered_entry(&mut self, grant: &'a Record) -> Option<Mode> {
        let replace = grant.get("ReplacementEffects")?;
        let mut install = vec![
            ("DB", "Effect"),
            ("RememberObjects", "TriggeredCard"),
            ("ReplacementEffects", replace),
        ];
        let count = grant.get("SetChosenNumber");
        if let Some(n) = count {
            install.extend([("SetChosenNumber", n), ("ExileOnMoved", "Stack")]);
        } else if grant.get("ExileOnMoved") == Some("Stack") {
            install.push(("ExileOnMoved", "Stack"));
        } else {
            install.push(("ForgetOnMoved", "Stack"));
        }
        require_fields(grant, &install)?;
        let entry = self.sub(replace)?;
        let put = entry.get("ReplaceWith")?;
        require_fields(
            entry,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Card.IsRemembered"),
                ("Destination", "Battlefield"),
                ("ReplaceWith", put),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        let counter = self.sub(put)?;
        let mut fields = vec![
            ("DB", "PutCounter"),
            ("Defined", "ReplacedCard"),
            ("ETB", "True"),
            ("CounterType", "P1P1"),
        ];
        let with = if let Some(n) = count {
            fields.push(("CounterNum", "Count$ChosenNumber"));
            require_fields(counter, &fields)?;
            let value = self.svar(n)?;
            if let Some(kind) = value.strip_prefix("Count$CardCounters.") {
                if !self.permanent()
                    || self.in_effect
                    || self.granting != 0
                    || self.in_delayed
                    || kind == "ALL"
                {
                    return None;
                }
                ReplaceWith::EntersWithCountersFromSource(self.counter_kind(Some(kind))?)
            } else {
                let types = value
                    .strip_prefix("Count$Valid ")?
                    .split(',')
                    .map(|s| card_model::CreatureType::named(s.trim().strip_suffix(".YouCtrl")?))
                    .collect::<Option<Vec<_>>>()?;
                ReplaceWith::EntersWithCountersForTypes(types)
            }
        } else if grant.get("ExileOnMoved") == Some("Stack") {
            // CR 611.2d. A variable set from this creature spell,
            // independent of any X in the spell's own mana cost.
            let n = counter.get("CounterNum")?;
            fields.push(("CounterNum", n));
            require_fields(counter, &fields)?;
            let subtract = self
                .svar(n)?
                .strip_prefix("Remembered$CardManaCost/Minus.")?
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)?;
            ReplaceWith::EntersWithCountersFromSpellValue { subtract }
        } else {
            let pump = counter.get("SubAbility")?;
            let number = counter.get("CounterNum")?;
            fields.extend([("CounterNum", number), ("SubAbility", pump)]);
            require_fields(counter, &fields)?;
            let n = number.parse::<u32>().ok().filter(|n| *n > 0)?;
            let add = self.sub(pump)?;
            let kw = add.get("KW")?;
            require_fields(
                add,
                &[
                    ("DB", "Pump"),
                    ("Defined", "ReplacedCard"),
                    ("PumpZone", "Stack"),
                    ("Duration", "UntilYourNextTurn"),
                    ("KW", kw),
                ],
            )?;
            ReplaceWith::EntersWithCountersAndKeyword {
                n,
                keyword: keyword(kw)?,
            }
        };
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedEnters {
                per_command_cast: false,
            },
            with,
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities: vec![index],
                about: Some(ObjRef::Triggering),
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        })
    }

    /// The caster and the affected permanents are remembered together.
    /// Only the caster remains a damage recipient once the grant begins.
    fn damage_caster_grant(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || self.permanent()
            || self.memory
        {
            return None;
        }
        let ability = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("SP", "Effect"),
                ("StaticAbilities", ability),
                ("RememberObjects", "Caster & Valid Permanent.OppCtrl"),
            ],
        )?;
        let grant = self.sub(ability)?;
        let trigger = grant.get("AddTrigger")?;
        require_fields(
            grant,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Permanent.IsRemembered"),
                ("AddTrigger", trigger),
            ],
        )?;
        let damage = self.sub(trigger)?;
        let execute = damage.get("Execute")?;
        require_fields(
            damage,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Card.Self"),
                ("ValidTarget", "Player.OriginalHostRemembered"),
                ("Execute", execute),
            ],
        )?;
        let sacrifice = self.sub(execute)?;
        let next = sacrifice.get("SubAbility")?;
        require_fields(sacrifice, &[("DB", "Sacrifice"), ("SubAbility", next)])?;
        let loss = self.sub(next)?;
        let amount = loss.get("LifeAmount")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "TriggeredSourceController"),
                ("LifeAmount", amount),
            ],
        )?;
        let life = super::super::positive_keyword_number(amount)?;
        let id = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::granting_caster_damage(life));
        Some(Mode::grant_damage_to_caster(id))
    }
}
