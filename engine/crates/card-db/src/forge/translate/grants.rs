//! Compile abilities and keywords granted to other objects. The granting
//! effect records each ability by its position in the compiled card.

use super::{
    Chain, Given, Hidden, Rd, Record, TrigCtx, Tx, color, hidden_ability, independent_keyword,
    keyword, require_fields, shape,
};
use card_model::{
    AbilityDef, ActivationZone, Affected, Amount, Body, CardZone, Condition, ContinuousEffect,
    Cost, DamageTo, Effect, ManaCost, Mode, ObjFilter, ObjRef, PlayerRef, PlayerRule, ReplaceWith,
    Replaces, Selector, TargetFilter, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2b, 611.2c. Only activated abilities are acquired.
    pub(super) fn gain_target_activations(&mut self, first: &'a Record) -> Option<Mode> {
        let rule = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", "Creature"),
                ("TgtZone", "Battlefield"),
                ("StaticAbilities", rule),
                ("RememberLKI", "Targeted"),
                ("Duration", "UntilHostLeavesPlayOrEOT"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.EffectSource"),
                ("GainsAbilitiesOfDefined", "RememberedLKI"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::GainTargetActivations,
        })
    }

    // CR 611.2b. Grant the rule only on resolution. Loss of control
    // ends the rule even if the same player later regains control.
    pub(super) fn control_duration_rule(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        rd.get("Duration")?;
        if let Some(name) = rd.get("StaticAbilities") {
            require_fields(
                rd.rec,
                &[
                    ("DB", "Effect"),
                    ("Duration", "AsLongAsControl"),
                    ("StaticAbilities", name),
                ],
            )?;
            require_fields(
                self.sub(name)?,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "You"),
                    ("SetMaxHandSize", "Unlimited"),
                ],
            )?;
            return Some(Effect::SourceControlLasting {
                abilities: self.give(vec![AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: PlayerRule::NoMaximumHandSize,
                    only_if: None,
                }]),
                about: None,
            });
        }
        let name = rd.get("ReplacementEffects")?;
        require_fields(
            rd.rec,
            &[
                ("DB", "Effect"),
                ("Duration", "AsLongAsControl"),
                ("RememberObjects", "Targeted"),
                ("ForgetOnMoved", "Battlefield"),
                ("ReplacementEffects", name),
            ],
        )?;
        rd.get("RememberObjects");
        rd.get("ForgetOnMoved");
        require_fields(
            self.sub(name)?,
            &[
                ("Event", "Untap"),
                ("ValidCard", "Card.IsRemembered"),
                ("ValidStepTurnToController", "You"),
                ("Layer", "CantHappen"),
            ],
        )?;
        let n = chain.targets.len();
        if n == 0
            || chain.target_moved.is_some()
            || !chain
                .targets
                .iter()
                .all(|t| matches!(t, TargetFilter::Creature | TargetFilter::Permanent(_)))
            || !(n == 1 && chain.groups.is_empty()
                || matches!(chain.groups.as_slice(),[g] if g.first==0 && usize::from(g.count)==n && g.variable.is_none() && g.pair.is_none()))
        {
            return None;
        }
        chain.referenced_group = Some(n);
        let abilities = self.give(vec![AbilityDef::DoesntUntapDuringStep]);
        let rule = |slot| Effect::SourceControlLasting {
            abilities: abilities.clone(),
            about: Some(ObjRef::Target(slot)),
        };
        Some(if n == 1 {
            rule(0)
        } else {
            Effect::Seq((0..n as u8).map(rule).collect())
        })
    }

    /// CR 614.12. A lasting effect checks the controller and type of
    /// each new entrant. It does not use any previously noted group.
    pub(super) fn tapped_entry_until_next_turn(&mut self, effect: &Record) -> Option<Selector> {
        let replacement = effect.get("ReplacementEffects")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", replacement),
                ("Duration", "UntilYourNextTurn"),
            ],
        )?;
        let entry = self.sub(replacement)?;
        let tap = entry.get("ReplaceWith")?;
        let valid = entry.get("ValidCard")?;
        require_fields(
            entry,
            &[
                ("Event", "Moved"),
                ("ValidCard", valid),
                ("Destination", "Battlefield"),
                ("ReplaceWith", tap),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        require_fields(
            self.sub(tap)?,
            &[("DB", "Tap"), ("ETB", "True"), ("Defined", "ReplacedCard")],
        )?;
        let s = self.permanent_selector(valid)?;
        (s.types.len() == 1
            && s == Selector {
                types: s.types.clone(),
                controller: Who::Opponent,
                ..Default::default()
            })
        .then_some(s)
    }

    /// D-134: Forge's hidden keyword on a permanent means its controller's
    /// next untap step. It is consumed by the untap step itself, not by an
    /// attempt to untap that permanent (CR 502.3).
    pub(super) fn doesnt_untap_next(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        api: &str,
        condition: Option<&Condition>,
    ) -> Option<Effect> {
        let by_player = self.oracle_says("during that player's next untap step");
        if self.oracle_says("during your next untap step")
            || self.oracle_says("next two untap steps")
            || (by_player
                && (api != "PumpAll"
                    || condition.is_some()
                    || !matches!(
                        chain.effects.as_slice(),
                        [Effect::TapControlled {
                            player: 0,
                            action: card_model::TapAction::Tap,
                            ..
                        }]
                    )
                    || !matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent]
                    )
                    || !chain.groups.is_empty()))
        {
            self.block("Pump:other untap step");
            return None;
        }
        let abilities = self.give(vec![if by_player {
            AbilityDef::DoesntUntapAtTargetStep
        } else {
            AbilityDef::DoesntUntapNext
        }]);
        let rule = |object| Effect::Lasting {
            abilities: abilities.clone(),
            about: Some(object),
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        };
        if api == "PumpAll" {
            // "Tap all … . Those creatures …": follow the original objects,
            // including those already tapped, even if the tap changes a match.
            let sel = self.valid_cards(rd, api)?;
            // D-1487. A prevention effect lasts all turn, while
            // the next untap restrictions fix their recipients now.
            if !self.memory
                && rd.rec.get("SubAbility").is_none()
                && chain.targets.is_empty()
                && chain.groups.is_empty()
                && let [
                    Effect::Lasting {
                        abilities,
                        about: None,
                        until_end_of_turn: true,
                        ..
                    },
                    rest @ ..,
                ] = chain.effects.as_slice()
                && let [index] = abilities.as_slice()
                && matches!(
                    self.granted.get(usize::from(*index)),
                    Some(AbilityDef::Replacement {
                        replaces: Replaces::Damage {
                            by: None,
                            to: DamageTo::Anything,
                            combat: Some(true),
                            ..
                        },
                        with: ReplaceWith::Prevent,
                    })
                )
            {
                match (rd.rec.get("ValidCards"), rest, condition) {
                    (Some("Creature.attacking"), [], None) => {
                        return Some(rule(ObjRef::Combatants { blockers: false }));
                    }
                    (
                        Some("Creature.attacking,Creature.blocking"),
                        [Effect::TapAll(blockers)],
                        None,
                    ) if *blockers == self.selector("Creature.blocking")?
                        && self.oracle_says(
                            "tap all blocking creatures. prevent all combat damage",
                        ) =>
                    {
                        // Follow the printed order of the two instructions.
                        chain.effects.swap(0, 1);
                        return Some(rule(ObjRef::Combatants { blockers: true }));
                    }
                    (Some("Creature.attacking"), [Effect::If { test, then }], Some(check))
                        if test == check
                            && matches!(&**then, Effect::TapAll(group) if group == &sel) =>
                    {
                        // Test once for the entire conditional sequence,
                        // before tapping or determining which objects to note.
                        let tap = then.clone();
                        chain.effects.pop();
                        return Some(Effect::Seq(vec![Effect::Note(tap), rule(ObjRef::Noted)]));
                    }
                    _ => {}
                }
            }
            let matching_tap = match chain.effects.last() {
                Some(Effect::TapAll(s)) => *s == sel,
                // D-1350. The target selects a controller. Keep every
                // matching permanent, including already tapped ones.
                Some(Effect::TapControlled {
                    player: 0,
                    what,
                    action: card_model::TapAction::Tap,
                }) if chain.targets.len() == 1 && chain.groups.is_empty() => {
                    *what == sel && rd.get("Defined") == Some("Targeted")
                }
                _ => false,
            };
            // D-2438. The optional final entry rule is independent of
            // the group which skips an untap. It cannot read the note.
            let supported_followup = rd.rec.get("SubAbility").is_none_or(|name| {
                !triggered
                    && condition.is_none()
                    && chain.targets.is_empty()
                    && self
                        .sub(name)
                        .and_then(|r| self.tapped_entry_until_next_turn(r))
                        .as_ref()
                        == Some(&sel)
            });
            if self.memory || !supported_followup || !matching_tap {
                self.block("PumpAll:next untap without a matching tap");
                return None;
            }
            let tap = chain.effects.pop().expect("matching tap");
            chain.effects.push(Effect::Note(Box::new(tap)));
            return Some(rule(ObjRef::Noted));
        }
        let mut include_self = false;
        let what = if rd.rec.get("ValidTgts").is_some() {
            ObjRef::Target(self.target(rd, chain, false)?)
        } else if let Some(name @ ("Targeted" | "Targeted & Self" | "ParentTarget")) =
            rd.rec.get("Defined")
        {
            rd.get("Defined");
            if chain.targets.is_empty() || chain.target_moved.is_some() {
                self.block("Pump:next untap without a permanent target");
                return None;
            }
            // ParentTarget is the nearest earlier targeted link. Targeted
            // means the whole chain, restricted here to one target word.
            let n = chain.targets.len();
            let (first, count) = chain
                .groups
                .iter()
                .find(|g| g.first as usize + g.count as usize == n)
                .map_or(((n - 1) as u8, 1), |g| (g.first, g.count));
            if name != "ParentTarget" {
                if first != 0 || chain.referenced_group.is_some_and(|old| old != n) {
                    self.block("Pump:next untap of several target groups");
                    return None;
                }
                // D-2457. Both instructions bind the whole group independently
                // via fresh_group below. The second instruction's condition
                // is outside that iteration and cannot bind a single member.
                let repeated_tap = name == "Targeted"
                    && rd.rec.get("SubAbility").is_none()
                    && chain.targets == [TargetFilter::Creature]
                    && matches!(chain.groups.as_slice(),[g] if g.first==0 && g.count==1
                        && g.variable==Some(card_model::VariableTargets::ExactlyX)
                        && g.division.is_none() && g.pair.is_none())
                    && matches!(chain.effects.as_slice(),[Effect::EachTarget(tap)]
                        if matches!(tap.as_ref(),Effect::Tap{what:ObjRef::Target(0)}));
                if !repeated_tap {
                    chain.referenced_group = Some(n);
                }
            }
            include_self = name == "Targeted & Self";
            if include_self && (count != 1 || self.in_effect || self.in_spell) {
                self.block("Pump:next untap of targets and source");
                return None;
            }
            // As with a directly targeted Pump: repeat the instruction once
            // per legal target in the group (CR 608.2b).
            chain.fresh_group = Some((first, count));
            ObjRef::Target(first)
        } else {
            self.object(rd, chain, triggered)?
        };
        let valid = match what {
            ObjRef::Target(i) => matches!(
                chain.targets[i as usize],
                TargetFilter::Creature | TargetFilter::Permanent(_)
            ),
            ObjRef::This => !self.in_spell,
            ObjRef::Triggering => true,
            _ => false,
        };
        if !valid {
            self.block("Pump:next untap of a nonpermanent");
            return None;
        }
        Some(if include_self {
            Effect::Seq(vec![rule(what), rule(ObjRef::This)])
        } else {
            rule(what)
        })
    }

    /// These abilities as abilities the card gives (`CardDef::granted`, D-064): what a
    /// lasting effect carries. Returns their places in that list.
    pub(super) fn give(&mut self, abilities: Vec<AbilityDef>) -> Vec<u16> {
        abilities
            .into_iter()
            .map(|a| {
                self.granted.push(a);
                (self.granted.len() - 1) as u16
            })
            .collect()
    }

    /// D-772. The affected attacker and the player controlling
    /// the restricted blockers must both be remembered.
    pub(super) fn highest_life_blocks(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChoosePlayer"),
                ("Cost", first.get("Cost")?),
                ("Defined", "You"),
                ("Choices", "Player.withMostLife"),
                ("ChoiceTitle", first.get("ChoiceTitle")?),
                ("SubAbility", next),
            ],
        )?;
        let effect = self.sub(next)?;
        let rule = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("ValidTgts", "Creature"),
                ("RememberObjects", "ChosenPlayer & Targeted"),
                ("ExileOnMoved", "Battlefield"),
                ("StaticAbilities", rule),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantBlockBy"),
                ("ValidAttacker", "Creature.IsRemembered"),
                ("ValidBlocker", "Creature.RememberedPlayerCtrl"),
            ],
        )?;
        let rule = self.granted.len() as u16;
        self.granted.push(card_model::chosen_block_restriction());
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::RestrictHighestLifeBlocks { rule },
        })
    }

    // D-637. The two instructions must name the same initial
    // objects. Carry their IDs forward instead of testing again
    // when blockers are declared or damage would be dealt.
    pub(super) fn remembered_group_rule(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("SubAbility")?;
        let next = self.sub(name)?;
        let remember = next.get("RememberObjects")?;
        let filter = remember.strip_prefix("Valid ")?;
        let affected = self.selector(filter)?;
        let (action, rule, proliferate) = match first.head()? {
            ("SP", "Goad") if matches!(filter, "Creature" | "Creature.OppCtrl") => {
                require_fields(
                    first,
                    &[("SP", "Goad"), ("Defined", remember), ("SubAbility", name)],
                )?;
                let rule = next.get("StaticAbilities")?;
                require_fields(
                    next,
                    &[
                        ("DB", "Effect"),
                        ("RememberObjects", remember),
                        ("StaticAbilities", rule),
                        ("Duration", "UntilYourNextTurn"),
                    ],
                )?;
                require_fields(
                    self.sub(rule)?,
                    &[
                        ("Mode", "Continuous"),
                        ("AffectedZone", "Battlefield"),
                        ("Affected", "Card.IsRemembered"),
                        ("AddHiddenKeyword", "CARDNAME can't block."),
                    ],
                )?;
                (Effect::GoadAll(affected), Hidden::CantBlock, false)
            }
            ("SP", "PumpAll") => {
                require_fields(
                    first,
                    &[
                        ("SP", "PumpAll"),
                        ("ValidCards", filter),
                        ("KW", first.get("KW")?),
                        ("SubAbility", name),
                    ],
                )?;
                let (effects, rules) =
                    self.pump_effects(&Rd::new(first, "PumpAll"), &mut Chain::default())?;
                if !rules.is_empty()
                    || !matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(keywords)] if !keywords.is_empty())
                {
                    return None;
                }
                let prevent = next.get("ReplacementEffects")?;
                let mut fields = vec![
                    ("DB", "Effect"),
                    ("RememberObjects", remember),
                    ("ReplacementEffects", prevent),
                ];
                if let Some(after) = next.get("SubAbility") {
                    fields.push(("SubAbility", after));
                    require_fields(self.sub(after)?, &[("DB", "Proliferate")])?;
                }
                require_fields(next, &fields)?;
                require_fields(
                    self.sub(prevent)?,
                    &[
                        ("Event", "DamageDone"),
                        ("Prevent", "True"),
                        ("ValidTarget", "Card.IsRemembered"),
                    ],
                )?;
                (
                    Effect::ApplyAll {
                        affected,
                        effects,
                        until_end_of_turn: true,
                    },
                    Hidden::Prevent {
                        by_it: false,
                        combat: None,
                    },
                    next.get("SubAbility").is_some(),
                )
            }
            _ => return None,
        };
        let until_your_turn_begins = matches!(rule, Hidden::CantBlock);
        let abilities = self.carry(&[rule], &Affected::Remembered)?;
        let mut steps = vec![
            Effect::Note(Box::new(action)),
            Effect::Lasting {
                abilities,
                about: Some(ObjRef::Noted),
                until_end_of_turn: !until_your_turn_begins,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins,
                until_your_next_end_step: false,
            },
        ];
        if proliferate {
            steps.push(Effect::Proliferate);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(steps),
        })
    }

    /// CR 613.1f. The loss is confined to the remembered object.
    pub(super) fn remove_abilities_rule(&mut self, name: &str) -> Option<()> {
        require_fields(
            self.sub(name)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("RemoveAllAbilities", "True"),
                ("AffectedZone", "Battlefield"),
            ],
        )
    }

    // CR 609.4, 701.46a. The bookkeeping trigger consumes
    // just this permission, even if the grantor has left.
    pub(super) fn next_adapt(&mut self, first: &'a Record) -> Option<Mode> {
        let allow = first.get("StaticAbilities")?;
        let clear = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", "T"),
                ("ValidTgts", "Creature"),
                ("RememberObjects", "ThisTargetedCard"),
                ("StaticAbilities", allow),
                ("Triggers", clear),
            ],
        )?;
        require_fields(
            self.sub(allow)?,
            &[("Mode", "CanAdapt"), ("ValidCard", "Card.IsRemembered")],
        )?;
        let clear = self.sub(clear)?;
        let end = clear.get("Execute")?;
        require_fields(
            clear,
            &[
                ("Mode", "Adapt"),
                ("ValidCard", "Card.IsRemembered"),
                ("Execute", end),
                ("Static", "True"),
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
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::AllowNextAdapt,
        })
    }

    // D-1300. Both clauses apply to spells of the same colors,
    // including the player's own spells. Neither applies to abilities.
    pub(super) fn restrict_colored_spells(&mut self, first: &'a Record) -> Option<Mode> {
        let counter = first.get("ReplacementEffects")?;
        let target = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("SP", "Effect"),
                ("ReplacementEffects", counter),
                ("StaticAbilities", target),
            ],
        )?;
        let r = self.sub(counter)?;
        let causes = r.get("ValidCause")?;
        require_fields(
            r,
            &[
                ("Event", "Counter"),
                ("ValidSA", "Spell.YouCtrl"),
                ("ValidCause", causes),
                ("Layer", "CantHappen"),
            ],
        )?;
        let s = self.sub(target)?;
        let sources = s.get("ValidSource")?;
        require_fields(
            s,
            &[
                ("Mode", "CantTarget"),
                ("ValidTarget", "Creature.YouCtrl"),
                ("ValidSource", sources),
                ("ValidSA", "Spell"),
            ],
        )?;
        let parse = |list: &str, prefix: &str| {
            list.split(',')
                .map(|entry| color(entry.strip_prefix(prefix)?))
                .collect::<Option<Vec<_>>>()
        };
        let colors = parse(causes, "Spell.")?;
        if colors != parse(sources, "Card.")? {
            return None;
        }
        let abilities = self.give(vec![AbilityDef::CantCounterOrTargetWithSpells(colors)]);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities,
                about: None,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        })
    }

    /// D-951. Remembered is the creature, ChosenCard the Equipment.
    /// The same successful choice gates both follow-up instructions.
    pub(super) fn unattach_grant(&mut self, first: &'a Record) -> Option<Mode> {
        let pick = Rd::new(first, "ChooseCard");
        pick.get("Cost")?;
        pick.get("ChoiceTitle");
        if pick.get("Defined") != Some("You")
            || pick.get("Choices") != Some("Creature.YouCtrl+equipped")
            || pick.get("RememberChosen") != Some("True")
        {
            return None;
        }
        let second = self.sub(pick.get("SubAbility")?)?;
        pick.finish(&mut self.blockers);
        let gear = Rd::new(second, "ChooseCard");
        gear.get("ChoiceTitle");
        if second.head() != Some(("DB", "ChooseCard"))
            || gear.get("Defined") != Some("You")
            || gear.get("Choices") != Some("Equipment.AttachedTo Creature.IsRemembered")
        {
            return None;
        }
        let unattach = self.sub(gear.get("SubAbility")?)?;
        gear.finish(&mut self.blockers);
        let tap = unattach.get("SubAbility")?;
        require_fields(
            unattach,
            &[
                ("DB", "Unattach"),
                ("Defined", "ChosenCard"),
                ("SubAbility", tap),
            ],
        )?;
        let tap = self.sub(tap)?;
        let pump = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[
                ("DB", "Tap"),
                ("Defined", "Remembered"),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Equipment"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", pump),
            ],
        )?;
        let pump = self.sub(pump)?;
        let grant = pump.get("KW")?;
        let clean = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("Defined", "Remembered"),
                ("KW", grant),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Equipment"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::UnattachAndGrant(keyword(grant)?),
        })
    }

    /// D-1373. Both indices belong to the granting card.
    pub(super) fn grant_rebound(&mut self) -> Option<ContinuousEffect> {
        let upkeep = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::rebound_upkeep());
        let grant = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Rebound { upkeep });
        Some(ContinuousEffect::GrantAbilities(vec![grant]))
    }

    /// D-1148. A spell gains its own replacement ability. CR 400.7a
    /// carries the grant into the prospective entry layer walk.
    pub(super) fn spell_sunburst(&mut self, record: &Record) -> Option<Effect> {
        require_fields(
            record,
            &[
                ("DB", "Animate"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Keywords", "Sunburst"),
                ("Duration", "Permanent"),
            ],
        )?;
        let grant = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::Sunburst,
        });
        Some(Effect::Apply {
            what: ObjRef::Triggering,
            effects: vec![ContinuousEffect::GrantAbilities(vec![grant])],
            until_end_of_turn: false,
        })
    }

    /// D-1757. A command-zone effect cannot itself deal combat damage.
    /// Require the very same trigger on the actual creature grant.
    pub(super) fn duplicate_combat_grant(&self, rec: &Record, trigger: &str) -> Option<()> {
        let get = |name: &str| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        let rule = rec.get("StaticAbilities")?;
        let grant = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Targeted"),
                ("ForgetOnMoved", "Battlefield"),
                ("StaticAbilities", rule),
                ("Triggers", trigger),
                ("SubAbility", grant),
            ],
        )?;
        require_fields(
            get(rule)?,
            &[
                ("Mode", "CanAttackDefender"),
                ("ValidCard", "Card.IsRemembered"),
            ],
        )?;
        require_fields(
            get(grant)?,
            &[
                ("DB", "Animate"),
                ("Defined", "Targeted"),
                ("Triggers", trigger),
            ],
        )?;
        let listener = get(trigger)?;
        require_fields(
            listener,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Card.Self"),
                ("CombatDamage", "True"),
                ("ValidTarget", "Player"),
                ("Execute", listener.get("Execute")?),
            ],
        )
    }

    /// Rules about `affected` for a lasting effect to carry: added to the card's `granted`
    /// list. Returns their places in it.
    pub(super) fn carry(&mut self, rules: &[Hidden], affected: &Affected) -> Option<Vec<u16>> {
        let mut out = Vec::new();
        for rule in rules {
            let Some(a) = hidden_ability(rule.clone(), affected) else {
                self.block("rule:about several kinds of object");
                return None;
            };
            out.push(self.granted.len() as u16);
            self.granted.push(a);
        }
        Some(out)
    }

    /// CR 702.165. Forge names the grant separately. Require it to
    /// match the non-backup abilities printed below this keyword.
    pub(super) fn backup(&mut self, index: usize, text: &str) -> Option<AbilityDef> {
        let (n, name) = text.split_once(':')?;
        let count = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let rec = self.sub(name)?;
        let mut grants = Vec::new();
        let mut expected = Vec::new();
        let key = match rec.head()? {
            ("DB", "Pump") => "KW",
            ("DB", "Animate") => "Keywords",
            _ => return None,
        };
        expected.push(("DB", rec.get("DB")?));
        let following = self.face.keywords[index + 1..]
            .iter()
            .map(String::as_str)
            .filter(|k| !k.starts_with("Backup:"));
        if let Some(words) = rec.get(key) {
            expected.push((key, words));
            if !following.eq(words.split(" & ")) {
                return None;
            }
            let keys = words
                .split(" & ")
                .map(keyword)
                .collect::<Option<Vec<_>>>()?;
            grants.push(ContinuousEffect::AddKeywords(keys));
        } else if following.count() != 0 {
            return None;
        }
        let (at, _) = self
            .face
            .order
            .iter()
            .enumerate()
            .filter(|(_, k)| **k == 'K')
            .nth(index)?;
        let mut records = self.face.order[at + 1..].iter().filter(|&&k| k != 'K');
        if let Some(kind) = records.next() {
            if records.next().is_some() || rec.get("DB") != Some("Animate") {
                return None;
            }
            let (kind, key, printed) = match kind {
                'A' => (Given::Activated, "Abilities", self.face.abilities.last()?),
                'T' => (Given::Triggered, "Triggers", self.face.triggers.last()?),
                'S' => (Given::Static, "staticAbilities", self.face.statics.last()?),
                _ => return None,
            };
            let var = rec.get(key)?;
            if var.contains(',') || self.sub(var)? != printed {
                return None;
            }
            expected.push((key, var));
            if let Some(ai) = rec.get("sVars") {
                if self.svar(ai)? != "SVar:HasAttackEffect:TRUE" {
                    return None;
                }
                expected.push(("sVars", ai));
            }
            grants.push(ContinuousEffect::GrantAbilities(
                self.grant(kind, var, ',')?,
            ));
        }
        require_fields(rec, &expected)?;
        if grants.is_empty() {
            return None;
        }
        Some(AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: vec![TargetFilter::Creature],
                groups: Vec::new(),
                effect: Effect::Backup { count, grants },
            }),
        })
    }

    /// CR 301.5, 701.21a. The Equipment pays the sacrifice cost.
    /// The host is still the source of the ability and damage.
    fn sacrifice_grantor_damage(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let cost = rec.get("Cost")?;
        let n = rec.get("NumDmg")?;
        require_fields(
            rec,
            &[
                ("AB", "DealDamage"),
                ("Cost", cost),
                ("NumDmg", n),
                ("ValidTgts", "Any"),
            ],
        )?;
        let (payment, label) = cost.strip_suffix('>')?.split_once(" Sac<1/OriginalHost/")?;
        let paid = self.equipment_tap_cost(payment, label)?;
        let amount = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(card_model::sacrifice_grantor_damage(paid.mana, amount))
    }

    /// CR 301.5f. OriginalHost names the granting Equipment in
    /// the cost, damage and return. The label after / is display text.
    fn unattach_damage(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let cost = rec.get("Cost")?;
        let n = rec.get("NumDmg")?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "DealDamage"),
                ("Cost", cost),
                ("NumDmg", n),
                ("DamageSource", "OriginalHost"),
                ("ValidTgts", "Any"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "OriginalHost"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
            ],
        )?;
        let (payment, label) = cost
            .strip_suffix('>')?
            .split_once(" Unattach<OriginalHost/")?;
        let amount = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        let paid = self.equipment_tap_cost(payment, label)?;
        Some(card_model::unattach_damage(paid.mana, amount))
    }

    fn equipment_tap_cost(&mut self, payment: &str, label: &str) -> Option<Cost> {
        if payment.split_whitespace().filter(|t| *t == "T").count() != 1 {
            return None;
        }
        let paid = self.cost(payment)?;
        if label.trim().is_empty()
            || label.contains(['<', '>', '/'])
            || paid.mana.as_ref().is_some_and(ManaCost::has_x)
            || paid
                != (Cost {
                    tap: true,
                    mana: paid.mana.clone(),
                    ..Cost::default()
                })
        {
            return None;
        }
        Some(paid)
    }

    /// Abilities other objects are given ("has \"…\""): each named script variable,
    /// compiled as an ability of whatever gets it and added to the card's `granted`
    /// list. Returns their places in that list.
    pub(super) fn grant(&mut self, kind: Given, names: &str, separator: char) -> Option<Vec<u16>> {
        let mut out = Vec::new();
        // Bound even acyclic chains independently of the cycle check.
        let depth = usize::from(self.granting);
        if depth >= self.grant_path.len() {
            self.block("granted:nested too deep");
            return None;
        }
        // CR 603.1b. A grant can join two events of the same ability.
        // Compile each under its own event before comparing the bodies.
        let pair = if kind == Given::Triggered
            && let Some((first, second)) = names.split_once(separator)
            && !second.contains(separator)
        {
            let a = self.sub(first.trim())?;
            let b = self.sub(second.trim())?;
            a.get("Secondary").is_none()
                && b.get("Secondary") == Some("True")
                && match (a.get("Mode"), b.get("Mode")) {
                    // D-1737. Different names can refer to the same
                    // combatant. Check the normalized bodies below.
                    (Some("AttackerBlockedByCreature"), Some("AttackerBlockedByCreature")) => {
                        a.get("ValidCard") == Some("Card.Self")
                            && b.get("ValidBlocker") == Some("Card.Self")
                            && a.get("ValidBlocker") == b.get("ValidCard")
                            && self.oracle_says("blocks or becomes blocked by this creature")
                    }
                    _ if a.get("Execute") != b.get("Execute") => false,
                    (Some("SpellCast"), Some("Drawn" | "Attacks"))
                    | (Some("Attacks"), Some("Blocks")) => true,
                    (Some("ChangesZone"), other)
                        if a.get("Origin") == Some("Any")
                            && a.get("Destination") == Some("Battlefield")
                            && a.get("ValidCard") == Some("Card.Self") =>
                    {
                        match other {
                            Some("Phase") => {
                                b.get("Phase") == Some("Upkeep")
                                    && b.get("ValidPlayer") == Some("You")
                            }
                            Some("ChangesZone") => {
                                b.get("Origin") == Some("Battlefield")
                                    && b.get("Destination") == Some("Any")
                                    && b.get("ValidCard") == Some("Card.Self")
                            }
                            _ => false,
                        }
                    }
                    _ => false,
                }
        } else {
            false
        };
        for name in names.split(separator).map(str::trim) {
            let rec = self.sub(name)?;
            // D-1838. sub resolves into the face's stable record table.
            // Stop before recursively compiling the same SVar again.
            if self.grant_path[..depth]
                .iter()
                .flatten()
                .any(|prior| std::ptr::eq(*prior, rec))
            {
                self.block("granted:recursive ability");
                return None;
            }
            if self.equipment
                && self.granting == 0
                && !self.in_effect
                && kind == Given::Activated
                && (rec.get("DamageSource") == Some("OriginalHost")
                    || rec
                        .get("Cost")
                        .is_some_and(|c| c.contains("Sac<1/OriginalHost/")))
            {
                let Some(a) = self
                    .unattach_damage(rec)
                    .or_else(|| self.sacrifice_grantor_damage(rec))
                else {
                    self.block("granted:unsupported Equipment detachment, sacrifice or return");
                    return None;
                };
                out.push(u16::try_from(self.granted.len()).ok()?);
                self.granted.push(a);
                continue;
            }
            // Nothing about the ability being compiled around this one carries over.
            let outer = (
                self.in_trigger,
                self.optional_trigger,
                self.trig,
                self.from_zone,
                self.in_spell,
                self.has_x_cost,
                self.enchant,
                self.equipment,
            );
            let outer_additional = std::mem::take(&mut self.additional);
            let outer_took = (
                std::mem::take(&mut self.took_it_for_this),
                std::mem::take(&mut self.took_player_for_you),
            );
            self.in_trigger = false;
            self.optional_trigger = false;
            self.trig = TrigCtx::default();
            self.from_zone = ActivationZone::Battlefield;
            self.in_spell = false;
            self.has_x_cost = false;
            self.enchant = None;
            self.equipment = matches!(
                kind,
                Given::EquipmentTrigger
                    | Given::EquipmentStatic
                    | Given::AnimatedStatic { equipment: true }
            );
            self.grant_path[depth] = Some(rec);
            self.granting += 1;
            let before = self.blockers.len();
            let a = match kind {
                Given::Activated | Given::EmblemActivated => match rec.head() {
                    Some(("AB", _)) => self.ability_in(rec, kind == Given::EmblemActivated),
                    _ => {
                        self.block("granted:not an activated ability");
                        None
                    }
                },
                Given::Triggered | Given::EquipmentTrigger => {
                    let mut one = Vec::new();
                    let outer = std::mem::replace(
                        &mut self.lone_grant,
                        pair || names.split(separator).count() == 1,
                    );
                    self.trigger(0, rec, &mut one);
                    self.lone_grant = outer;
                    one.pop().map(|(_, _, a)| a)
                }
                Given::Static | Given::EquipmentStatic => self.static_ability(rec, false),
                Given::AnimatedStatic { .. } => self.static_ability(rec, true),
                Given::Replacement => self.replacement(rec),
            };
            self.granting -= 1;
            self.grant_path[depth] = None;
            (
                self.in_trigger,
                self.optional_trigger,
                self.trig,
                self.from_zone,
                self.in_spell,
                self.has_x_cost,
                self.enchant,
                self.equipment,
            ) = outer;
            let extra = std::mem::replace(&mut self.additional, outer_additional);
            (self.took_it_for_this, self.took_player_for_you) = outer_took;
            let Some(a) = a else {
                self.explained(before, "granted ability");
                return None;
            };
            if pair && !extra.is_empty() {
                self.block("granted:secondary event with extra abilities");
                return None;
            }
            if pair && let [first] = out.as_slice() {
                if let (
                    AbilityDef::Triggered {
                        when,
                        body,
                        intervening_if: None,
                        once_each_turn: false,
                    },
                    AbilityDef::Triggered {
                        when: second,
                        body: other,
                        intervening_if: None,
                        once_each_turn: false,
                    },
                ) = (&mut self.granted[*first as usize], a)
                    && *body == other
                {
                    *when = match (&*when, second) {
                        (
                            Trigger::BlockedBy {
                                attacker: ObjFilter::This,
                                blocker,
                            },
                            Trigger::BlockedBy {
                                attacker,
                                blocker: ObjFilter::This,
                            },
                        ) if *blocker == attacker && matches!(attacker, ObjFilter::Matching(_)) => {
                            Trigger::BlocksOrBecomesBlockedByThis(attacker)
                        }
                        (Trigger::BlockedBy { .. }, _) => {
                            self.block("granted:inconsistent opposing combatants");
                            return None;
                        }
                        (_, second) => Trigger::Any(vec![when.clone(), second]),
                    };
                    continue;
                }
                self.block("granted:secondary event with different body or conditions");
                return None;
            }
            // ("Can't attack or block" is two abilities.)
            for a in std::iter::once(a).chain(extra) {
                out.push(self.granted.len() as u16);
                self.granted.push(a);
            }
        }
        Some(out)
    }

    /// CR 702.21a. Use the same payment and trigger for printed and
    /// granted ward. The target of the opponent's spell or ability is
    /// the source of ward in both cases.
    pub(super) fn ward(&mut self, rest: &str) -> Option<AbilityDef> {
        if rest.contains(':') {
            self.block("kw:Ward several costs");
            return None;
        }
        let before = self.blockers.len();
        let Some(cost) = Self::waterbend(rest).or_else(|| self.cost(rest)) else {
            if self.blockers.len() == before {
                self.block(format!("kw:Ward cost {}", shape(rest)));
            }
            return None;
        };
        if rest.trim().is_empty()
            || cost.tap
            || cost.sacrifice_self
            || cost.mana.as_ref().is_some_and(|m| m.has_x())
        {
            self.block(format!("kw:Ward cost {}", shape(rest)));
            return None;
        }
        Some(card_model::ward(cost))
    }

    /// CR 702.116. The trigger belongs to the creature, including
    /// when granted. Remember the entire batch for one delayed exile.
    pub(super) fn myriad(&mut self) -> AbilityDef {
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: self.at_end_of_turn(
                    Effect::Myriad,
                    "Exile",
                    TriggerStep::EndCombat,
                    Who::Any,
                ),
            }),
            once_each_turn: false,
        }
    }

    /// CR 702.181a, 603.7 (2026-11-06). The attacker is the
    /// source, even for a granted instance. One delayed instruction
    /// remembers the entire replaced token event.
    pub(super) fn mobilize(&mut self, n: &str) -> Option<AbilityDef> {
        let count = match n {
            "X" => match self.svar("X") {
                Some("Count$CardPower") => Amount::SourcePower,
                Some("Count$ValidGraveyard Creature.YouOwn") => Amount::CardsIn {
                    zone: CardZone::Graveyard,
                    cards: self.card_alts("Creature.YouOwn", true)?,
                },
                _ => {
                    self.block("kw:Mobilize count");
                    return None;
                }
            },
            _ => match n.parse::<u32>() {
                Ok(n) if n > 0 => Amount::Fixed(n),
                _ => {
                    self.block("kw:Mobilize count");
                    return None;
                }
            },
        };
        let token = "r_1_1_warrior";
        self.ordinary_token(token);
        Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: self.at_end_of_turn(
                    Effect::CreateAttackingToken {
                        token: token.to_string(),
                        count,
                        who: PlayerRef::You,
                        tapped: true,
                    },
                    "Sacrifice",
                    TriggerStep::EndStep,
                    Who::Any,
                ),
            }),
            once_each_turn: false,
        })
    }

    // CR 702.135. Register the ordinary Spirit token for both
    // printed and granted instances, including temporary grants.
    pub(super) fn afterlife(&mut self, n: &str) -> Option<AbilityDef> {
        let Some(n) = super::positive_keyword_number(n) else {
            self.block("kw:Afterlife count");
            return None;
        };
        self.ordinary_token(card_model::AFTERLIFE_TOKEN);
        Some(card_model::afterlife(n))
    }

    // CR 702.123. Each instance contributes an independent trigger.
    pub(super) fn fabricate(&mut self, n: &str) -> Option<AbilityDef> {
        let Some(n) = n.parse::<u32>().ok().filter(|n| *n > 0) else {
            self.block("kw:Fabricate count");
            return None;
        };
        self.ordinary_token(card_model::SERVO_TOKEN);
        Some(AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Fabricate(n),
            }),
            once_each_turn: false,
        })
    }

    pub(super) fn granted_keyword(&mut self, k: &str) -> Option<AbilityDef> {
        if let Some(text) = k.strip_prefix("Equip:") {
            let mut fields = text.split(':');
            let cost = fields.next()?;
            let valid = fields.next();
            if cost.is_empty()
                || valid.is_some_and(|v| v.is_empty())
                || fields.next().is_some_and(|desc| desc.contains('$'))
                || fields.next().is_some()
            {
                self.block("kw:Equip grant");
                return None;
            }
            return self.equip_ability(cost, valid);
        }
        if let Some(n) = k.strip_prefix("Afterlife:") {
            return self.afterlife(n);
        }
        if let Some(n) = k.strip_prefix("Fabricate:") {
            return self.fabricate(n);
        }
        if let Some(n) = k.strip_prefix("Mobilize:") {
            return self.mobilize(n);
        }
        if k == "Myriad" {
            return Some(self.myriad());
        }
        match k.strip_prefix("Ward:") {
            Some(cost) => self.ward(cost),
            None => independent_keyword(k),
        }
    }
}
