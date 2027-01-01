//! Read copy durations, exceptions and instructions that copy on entry.

use super::{
    AI_HINTS, Given, Rd, Tx, card_type, color, independent_keyword, keywords,
    positive_keyword_number, require_fields, shape,
};
use card_model::{
    AbilityDef, Amount, CardType, CopyExcept, CounterKind, Keyword, ReplaceWith, Replaces,
};

impl<'a> Tx<'a> {
    /// CR 115.3, 707.9b. The source is a legal choice. An optional
    /// target covers both zones and is chosen as the ability stacks.
    pub(super) fn next_turn_copy(&self, first: &super::Record) -> Option<card_model::Mode> {
        let added = first.get("AddTypes")?;
        require_fields(
            first,
            &[
                ("DB", "Clone"),
                ("ValidTgts", "Creature"),
                ("TgtZone", "Battlefield,Graveyard"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("Duration", "UntilYourNextTurn"),
                ("NewName", self.face.name.as_str()),
                ("AddTypes", added),
                ("RemoveCardTypes", "True"),
                ("RemoveSubTypes", "True"),
            ],
        )?;
        if !self.oracle_says("until your next turn")
            || !self.oracle_says(
                "up to one target creature on the battlefield or creature card in a graveyard",
            )
        {
            return None;
        }
        let kinds = added
            .strip_prefix("Legendary & Creature & ")?
            .split(" & ")
            .map(str::to_owned)
            .collect::<Vec<_>>();
        card_model::Mode::copy_creature_until_your_turn(&self.face.name, &kinds)
    }

    pub(super) fn copy_duration(&mut self, rd: &Rd<'a>) -> Option<bool> {
        match rd.get("Duration") {
            None => Some(false),
            Some("UntilEndOfTurn") => Some(true),
            _ => {
                self.block("param:Clone.Duration");
                None
            }
        }
    }

    /// D-1879. Inspect both sides of the delayed reference.
    /// A different payment, destination or duration stays blocked.
    fn copy_origin_trigger(&mut self, rd: &Rd<'a>, name: &str, graveyard: bool) -> Option<u16> {
        // In Forge, CloneAi uses this preference only after
        // CloneEffect has gathered the eligible permanents.
        if rd.get("RememberCloneOrigin") != Some("True")
            || !matches!(rd.get("AiChoiceLogic"), None | Some("BestOppCtrl"))
        {
            return None;
        }
        let immediate = self.sub(name)?;
        let execute = immediate.get("Execute")?;
        let cleanup = immediate.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ImmediateTrigger"),
            ("Execute", execute),
            ("RememberObjects", "RememberedCard"),
            ("SubAbility", cleanup),
        ];
        if graveyard {
            fields.extend([
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
            ]);
        }
        require_fields(immediate, &fields)?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let action = self.sub(execute)?;
        if graveyard {
            // D-2241. The actual chosen model is remembered by the
            // entry replacement. Declining never creates the trigger.
            require_fields(
                action,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "DelayTriggerRememberedLKI"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Exile"),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::exile_copied_card());
            return Some(index);
        }
        let effect = action.get("SubAbility")?;
        require_fields(
            action,
            &[
                ("DB", "Tap"),
                ("Defined", "DelayTriggerRemembered"),
                ("SubAbility", effect),
            ],
        )?;
        let effect = self.sub(effect)?;
        let rule = effect.get("ReplacementEffects")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "DelayTriggerRemembered"),
                ("ForgetOnMoved", "Battlefield"),
                ("ReplacementEffects", rule),
                ("Duration", "AsLongAsControl"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Event", "Untap"),
                ("ValidCard", "Card.IsRemembered"),
                ("ValidStepTurnToController", "You"),
                ("Layer", "CantHappen"),
            ],
        )?;
        let restriction = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::DoesntUntapDuringStep);
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted
            .push(AbilityDef::tap_copied_permanent(restriction));
        Some(index)
    }

    /// CR 707.9e. These follow the selection, but are not part of
    /// the copied text. Check the entire chain including its cleanup.
    fn copy_counters(&mut self, rd: &Rd<'a>, name: &str) -> Option<card_model::CopyCounters> {
        use card_model::CopyCounters;
        let add = self.sub(name)?;
        match add.head()? {
            ("DB", "PutCounter") if add.get("CounterNum") == Some("X") => {
                require_fields(
                    add,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "Self"),
                        ("ETB", "True"),
                        ("CounterType", "P1P1"),
                        ("CounterNum", "X"),
                    ],
                )?;
                if !self.has_x_cost || self.svar("X") != Some("Count$xPaid") {
                    return None;
                }
                Some(CopyCounters::X(CounterKind::PlusOne))
            }
            ("DB", "PutCounter")
                if rd.get("RememberCloneOrigin") == Some("True")
                    && rd.rec.get("Choices") == Some("Creature.Other") =>
            {
                let cleanup = add.get("SubAbility")?;
                require_fields(
                    add,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "Self"),
                        ("ETB", "True"),
                        ("CounterType", "SHIELD"),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", "Creature.YouCtrl"),
                        ("SubAbility", cleanup),
                    ],
                )?;
                require_fields(
                    self.sub(cleanup)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                Some(CopyCounters::IfYouControl(CounterKind::SHIELD))
            }
            ("DB", "Effect") => {
                let when = add.get("ReplacementEffects")?;
                require_fields(
                    add,
                    &[
                        ("DB", "Effect"),
                        ("RememberObjects", "Self"),
                        ("ReplacementEffects", when),
                    ],
                )?;
                let event = self.sub(when)?;
                let first = event.get("ReplaceWith")?;
                require_fields(
                    event,
                    &[
                        ("Event", "Moved"),
                        ("Destination", "Battlefield"),
                        (
                            "ValidCard",
                            "Creature.IsRemembered,Planeswalker.IsRemembered",
                        ),
                        ("ReplaceWith", first),
                        ("ReplacementResult", "Updated"),
                    ],
                )?;
                let mut next = first;
                let mut pairs = Vec::new();
                for (subject, kind, ty, counter) in [
                    (
                        "ReplacedNewCard.Creature",
                        "P1P1",
                        CardType::Creature,
                        CounterKind::PlusOne,
                    ),
                    (
                        "ReplacedNewCard.Planeswalker",
                        "LOYALTY",
                        CardType::Planeswalker,
                        CounterKind::LOYALTY,
                    ),
                ] {
                    let give = self.sub(next)?;
                    next = give.get("SubAbility")?;
                    require_fields(
                        give,
                        &[
                            ("DB", "PutCounter"),
                            ("Defined", subject),
                            ("CounterType", kind),
                            ("ETB", "True"),
                            ("CounterNum", "1"),
                            ("SubAbility", next),
                        ],
                    )?;
                    pairs.push((ty, counter));
                }
                require_fields(
                    self.sub(next)?,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "Self"),
                        ("Origin", "Command"),
                        ("Destination", "Exile"),
                    ],
                )?;
                Some(CopyCounters::ForTypes(pairs))
            }
            _ => None,
        }
    }

    /// CR 614.13a and 707.9e. Require the full two-card payment
    /// and the two distinct uses of the remembered exiled cards.
    fn exile_two_to_copy(&mut self, choose: &super::Record) -> Option<AbilityDef> {
        let available = choose.get("ConditionCheckSVar")?;
        let exile = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("ConditionCheckSVar", available),
                ("ConditionSVarCompare", "GE2"),
                ("Defined", "You"),
                ("Amount", "2"),
                ("ChoiceTitle", choose.get("ChoiceTitle")?),
                ("Choices", "Creature"),
                ("ChoiceZone", "Graveyard"),
                ("RememberChosen", "True"),
                ("SubAbility", exile),
            ],
        )?;
        if self.svar(available)? != "Count$ValidGraveyard Creature" {
            return None;
        }
        let change = self.sub(exile)?;
        let count = change.get("ConditionCheckSVar")?;
        let select = change.get("SubAbility")?;
        require_fields(
            change,
            &[
                ("DB", "ChangeZoneAll"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ2"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ChangeType", "Card.IsRemembered"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", select),
            ],
        )?;
        if self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        let model = self.sub(select)?;
        let add = model.get("SubAbility")?;
        require_fields(
            model,
            &[
                ("DB", "ChooseCard"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ2"),
                ("Defined", "You"),
                ("Amount", "1"),
                ("Mandatory", "True"),
                ("ChoiceTitle", model.get("ChoiceTitle")?),
                ("Choices", "Creature.IsRemembered"),
                ("ChoiceZone", "Exile"),
                ("ForgetChosen", "True"),
                ("SubAbility", add),
            ],
        )?;
        let counters = self.sub(add)?;
        let power = counters.get("CounterNum")?;
        let copy = counters.get("SubAbility")?;
        require_fields(
            counters,
            &[
                ("DB", "PutCounter"),
                ("ETB", "True"),
                ("Defined", "Self"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ1"),
                ("CounterType", "P1P1"),
                ("CounterNum", power),
                ("SubAbility", copy),
            ],
        )?;
        if self.svar(power)? != "Remembered$CardPower" {
            return None;
        }
        let clone = self.sub(copy)?;
        let cleanup = clone.get("SubAbility")?;
        require_fields(
            clone,
            &[
                ("DB", "Clone"),
                ("Defined", "ChosenCard"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ1"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::ExileTwoToCopy,
        })
    }

    /// `K:ETBReplacement:Copy:<SVar>:Optional` with `DB$ Clone | Choices$ <filter>`: "you
    /// may have this enter [tapped] as a copy of [a permanent][, except …]" (CR 707.5,
    /// 614.1c).
    /// CR 707.9a. Entry and turn-up share the same copiable grant.
    pub(super) fn copy_until_turned_down(
        &mut self,
        rec: &super::Record,
        replaces: Replaces,
    ) -> Option<AbilityDef> {
        let trigger = rec.get("AddTriggers")?;
        let grant = self.sub(trigger)?;
        let name = grant.get("Execute")?;
        require_fields(
            rec,
            &[
                ("DB", "Clone"),
                ("Choices", "Creature.Other"),
                ("Duration", "UntilFacedown"),
                ("AddTriggers", trigger),
                ("AddSVars", &format!("{name},{trigger}")),
            ],
        )?;
        require_fields(
            grant,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", name),
                ("OptionalDecider", "You"),
            ],
        )?;
        require_fields(
            self.sub(name)?,
            &[
                ("DB", "SetState"),
                ("Defined", "Self"),
                ("Mode", "TurnFaceDown"),
            ],
        )?;
        let upkeep = AbilityDef::upkeep_turn_down();
        let index = if let Some(index) = self.granted.iter().position(|a| *a == upkeep) {
            index
        } else {
            self.granted.push(upkeep);
            self.granted.len() - 1
        };
        Some(AbilityDef::Replacement {
            replaces,
            with: ReplaceWith::CopyUntilTurnedDown {
                of: self.selector("Creature.Other")?,
                except: vec![CopyExcept::HasAbilities(vec![u16::try_from(index).ok()?])],
            },
        })
    }

    pub(super) fn etb_copy(&mut self, parts: &[&str]) -> Option<AbilityDef> {
        let [_, "Copy", svar, "Optional"] = parts else {
            self.block("kw:ETBReplacement:Copy not optional");
            return None;
        };
        let rec = self.sub(svar)?;
        if rec.head() == Some(("DB", "ChooseCard")) {
            let result = self.exile_two_to_copy(rec);
            if result.is_none() {
                self.block("Clone:unverified entry exile and copy");
            }
            return result;
        }
        if rec.head() != Some(("DB", "Clone")) {
            self.block("kw:ETBReplacement:Copy not Clone");
            return None;
        }
        if rec.get("Duration") == Some("UntilFacedown") {
            return self
                .copy_until_turned_down(rec, Replaces::ThisEnters)
                .or_else(|| {
                    self.block("Clone:unsupported copy until turned down");
                    None
                });
        }
        let rd = Rd::new(rec, "Clone");
        let Some(choices) = rd.get("Choices") else {
            self.block("Clone:enters as a copy without Choices");
            return None;
        };
        // CR 400.7d, 614.12a. As this enters, its own casting
        // payment is available. Other dynamic amounts need a
        // separate binding before they can restrict the choice.
        let of = if let Some((base, variable)) = choices.rsplit_once("+cmcLE")
            && !base.contains(',')
            && self.svar(variable) == Some("Count$CastTotalManaSpent")
        {
            let mut filter = self.selector(base)?;
            if filter.mana_value_min.is_some()
                || filter.mana_value_max.is_some()
                || filter.resolving_mana_value().is_some()
            {
                self.block("Clone:multiple mana value tests");
                return None;
            }
            filter.mana_value_at_most = Some(Box::new(Amount::CastTotalManaSpent));
            Some(filter)
        } else {
            self.selector(choices)
        };
        // D-2315. Forge separates the conditional counters from
        // AddKeywords. Require the printed condition to bind both.
        if rd.rec.get("AddTypes") == Some("Legendary & Snow") {
            let parsed = (|| {
                let next = rec.get("SubAbility")?;
                require_fields(
                    rec,
                    &[
                        ("DB", "Clone"),
                        ("Choices", "Permanent.Other+YouCtrl"),
                        ("AddTypes", "Legendary & Snow"),
                        ("AddKeywords", "Changeling"),
                        ("SubAbility", next),
                    ],
                )?;
                let effect = self.sub(next)?;
                let replacement = effect.get("ReplacementEffects")?;
                require_fields(
                    effect,
                    &[
                        ("DB", "Effect"),
                        ("RememberObjects", "Self"),
                        ("ReplacementEffects", replacement),
                    ],
                )?;
                let event = self.sub(replacement)?;
                let next = event.get("ReplaceWith")?;
                require_fields(
                    event,
                    &[
                        ("Event", "Moved"),
                        ("ValidCard", "Creature.IsRemembered"),
                        ("Destination", "Battlefield"),
                        ("ReplaceWith", next),
                        ("ReplacementResult", "Updated"),
                    ],
                )?;
                let place = self.sub(next)?;
                let n = place.get("CounterNum")?;
                let end = place.get("SubAbility")?;
                require_fields(
                    place,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "ReplacedCard"),
                        ("CounterType", "P1P1"),
                        ("ETB", "True"),
                        ("CounterNum", n),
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
                let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
                if !self.oracle_says("if it's a creature, it enters with")
                    || !self.oracle_says("and has changeling")
                {
                    return None;
                }
                Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::EntersAsCopy {
                        of: of?,
                        except: vec![CopyExcept::Legendary, CopyExcept::Snow],
                        tapped: false,
                        counters: Some(card_model::CopyCounters::IfCreatureWithChangeling(count)),
                        until_end_of_turn: false,
                        graveyard: false,
                        origin_trigger: None,
                    },
                })
            })();
            if parsed.is_none() {
                self.block("Clone:unsupported conditional keyword and entry counters");
            }
            return parsed;
        }
        if rd.rec.get("Embalm").is_some() {
            // CR 702.128b. Embalm modifies the copy only on the
            // token created by the resolving embalm ability.
            if rd.get("Embalm") != Some("True")
                || rd.get("RemoveCost") != Some("True")
                || rd.get("SetColor") != Some("White")
                || rd.get("AddTypes") != Some("Zombie")
                || choices != "Creature.Other"
            {
                self.block("Clone:conditional embalm exceptions");
                return None;
            }
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersAsCopyWithEmbalm { of: of? },
            });
        }
        // D-789. A graveyard model supplies only its face in
        // that zone. Keep additional choice restrictions closed.
        let graveyard = match rd.get("ChoiceZone") {
            None => false,
            Some("Graveyard") if matches!(choices, "Land.Other" | "Creature.Other") => true,
            Some(_) => {
                self.block("Clone:unsupported copy choice zone or filter");
                return None;
            }
        };
        rd.get("ChoiceTitle");
        let mut origin_trigger = None;
        let counters = match rd.get("SubAbility") {
            Some(name)
                if choices == "Creature.Other"
                    && rd.rec.get("RememberCloneOrigin") == Some("True")
                    && self.records.iter().any(|(key, r)| {
                        key == name && r.head() == Some(("DB", "ImmediateTrigger"))
                    }) =>
            {
                origin_trigger = self.copy_origin_trigger(&rd, name, graveyard);
                if origin_trigger.is_none() {
                    self.block("Clone:unsupported reflexive copy effect");
                    return None;
                }
                None
            }
            Some(_) if graveyard => {
                self.block("Clone:unsupported graveyard copy follow-up");
                return None;
            }
            Some(name) => match self.copy_counters(&rd, name) {
                Some(bonus) => Some(bonus),
                None => {
                    self.block("Clone:SubAbility");
                    return None;
                }
            },
            None => None,
        };
        let until_end_of_turn = self.copy_duration(&rd)?;
        let tapped = rd.get("IntoPlayTapped") == Some("True");
        let except = self.copy_except(&rd);
        rd.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersAsCopy {
                of: of?,
                except: except?,
                tapped,
                counters,
                until_end_of_turn,
                graveyard,
                origin_trigger,
            },
        })
    }

    /// The exceptions of a copy effect (CR 707.9): `NonLegendary$`, `AddKeywords$`,
    /// `AddTypes$`, `SetPower$`/`SetToughness$`, `SetColor$`, `SetCreatureTypes$`. Any other
    /// modifier is left unread (and so blocks the card).
    pub(super) fn copy_except(&mut self, rd: &Rd<'a>) -> Option<Vec<CopyExcept>> {
        let mut out = Vec::new();
        let mut ok = true;
        // D-496. A name belongs to the exception, not the card
        // supplying the rest of the copiable characteristics.
        if let Some(name) = rd.get("NewName") {
            let literal = match rd.rec.head() {
                Some((_, "Clone")) => name == self.face.name,
                Some((_, "CopyPermanent")) => self.face.oracle.as_ref().is_some_and(|s| {
                    ["name is ", "named "].into_iter().any(|prefix| {
                        s.split(&format!("{prefix}{name}")).skip(1).any(|tail| {
                            tail.is_empty()
                                || tail.starts_with(['.', ','])
                                || tail.starts_with(" and ")
                        })
                    })
                }),
                _ => false,
            };
            if !literal
                || name.is_empty()
                || name.contains(['$', '|'])
                || name.chars().any(char::is_control)
            {
                self.block("copy:expected a fixed printed name");
                return None;
            }
            out.push(CopyExcept::SetName(name.to_string()));
        }
        if let Some(n) = rd.get("SetLoyalty") {
            if rd.rec.head() != Some(("DB", "CopyPermanent"))
                || rd.rec.get("Defined") != Some("Self")
                || !self.face.types.iter().any(|t| t == "Planeswalker")
                || !self.in_trigger
                || self.in_delayed
                || self.in_effect
                || self.granting != 0
            {
                self.block("copy:starting loyalty requires a planeswalker copying itself");
                return None;
            }
            let Ok(n) = n.parse::<u32>() else {
                self.block("copy:variable starting loyalty");
                return None;
            };
            out.push(CopyExcept::StartingLoyalty(n));
        }
        match rd.get("NonLegendary") {
            None => {}
            Some("True") => out.push(CopyExcept::NotLegendary),
            Some(_) => {
                self.block("copy:NonLegendary");
                ok = false;
            }
        }
        if let Some(s) = rd
            .rec
            .get("AddKeywords")
            .and_then(|s| s.strip_prefix("IfNew Vanishing:"))
            && rd.rec.head() == Some(("DB", "Clone"))
            && rd.rec.get("Choices") == Some("Creature.Other")
        {
            rd.get("AddKeywords");
            let Some(n) = positive_keyword_number(s) else {
                self.block("copy:invalid vanishing number");
                return None;
            };
            let i = self.granted.len() as u16;
            self.granted.extend(card_model::vanishing(Some(n)));
            out.push(CopyExcept::VanishingIfNew {
                n,
                indices: [i, i + 1, i + 2],
            });
        } else if let Some(ks) = rd.get("AddKeywords") {
            let mut keywords = Vec::new();
            for k in ks.split('&').map(str::trim) {
                match self::keywords(k) {
                    Some(k) => keywords.extend(k),
                    // CR 604.3a, 707.9a. A copy exception can add a
                    // characteristic-defining ability to the copiable values.
                    None if k == "Changeling" => keywords.push(Keyword::Changeling),
                    None if k == "Partner" => {
                        // CR 707.9a, 702.124. Copiable, with no
                        // effect on the chosen commanders.
                        out.push(CopyExcept::HasAbilities(vec![self.granted.len() as u16]));
                        self.granted
                            .push(AbilityDef::Commander(card_model::CommanderRule::Partner));
                    }
                    None if k.starts_with("Crew:")
                        && rd.rec.head() == Some(("DB", "Clone"))
                        && rd.rec.get("AddTypes") == Some("Vehicle & Artifact")
                        && rd.rec.get("RemoveCardTypes") == Some("True")
                        && rd.rec.get("RemoveSubTypes") == Some("True")
                        && rd.rec.get("AddKeywords") == Some(k) =>
                    {
                        let Some(crew) = independent_keyword(k) else {
                            self.block("copy:invalid crew value");
                            return None;
                        };
                        out.push(CopyExcept::HasAbilities(self.give(vec![crew])));
                    }
                    None if k == "Myriad" => {
                        // CR 707.9a. This instance is itself copiable.
                        let ability = self.myriad();
                        out.push(CopyExcept::HasAbilities(vec![self.granted.len() as u16]));
                        self.granted.push(ability);
                    }
                    None => {
                        self.block(format!("copy:keyword {k}"));
                        ok = false;
                    }
                }
            }
            if !keywords.is_empty() {
                out.push(CopyExcept::AddKeywords(keywords));
            }
        }
        if let Some(removed) = rd.get("RemoveKeywords") {
            if removed != "Soulbond"
                || rd.rec.head() != Some(("DB", "CopyPermanent"))
                || rd.rec.get("Defined") != Some("Self")
            {
                self.block("copy:unsupported keyword removal");
                return None;
            }
            out.push(CopyExcept::RemoveSoulbond);
        }
        // D-780, CR 707.9a. Resolve the trigger definitions here,
        // before the copied object supplies its own set of names.
        if let Some(names) = rd.get("AddTriggers") {
            let mut outer = std::mem::take(&mut self.used_svars);
            let added = self.grant(Given::Triggered, names, ',');
            let known = rd.get("AddSVars").is_none_or(|vars| {
                vars.split(',').map(str::trim).all(|name| {
                    self.used_svars.contains(name)
                        || (AI_HINTS.contains(&name)
                            && self.face.svars.contains_key(name)
                            && !self.records.iter().any(|(n, _)| n == name))
                })
            });
            self.used_svars.append(&mut outer);
            if !known {
                self.block("copy:unbound additional variable");
                return None;
            }
            out.push(CopyExcept::HasAbilities(added?));
        }
        if rd.rec.get("AddTypes") == Some("Legendary") {
            rd.get("AddTypes");
            if rd.rec.get("NonLegendary").is_some() || rd.rec.get("RemoveCardTypes").is_some() {
                self.block("copy:conflicting legendary or type instructions");
                return None;
            }
            out.push(CopyExcept::Legendary);
        } else if rd.rec.get("AddTypes") == Some("Artifact & Food")
            && rd.rec.head() == Some(("DB", "CopyPermanent"))
            && rd.rec.get("Defined") == Some("TriggeredCardLKICopy")
            && rd.rec.get("RemoveCardTypes") == Some("True")
            && rd.rec.get("RemoveSubTypes") == Some("True")
        {
            rd.get("AddTypes");
            rd.get("RemoveCardTypes");
            rd.get("RemoveSubTypes");
            out.push(CopyExcept::FoodOnly);
        } else if let Some(ts) = rd.get("AddTypes") {
            let (mut card_types, mut subtypes) = (Vec::new(), Vec::new());
            for t in ts.split('&').map(str::trim) {
                match card_type(t) {
                    Some(t) => card_types.push(t),
                    None if self.known.subtypes.contains(t) => subtypes.push(t.to_string()),
                    None => {
                        self.block(format!("copy:AddTypes {}", shape(t)));
                        ok = false;
                    }
                }
            }
            match rd.get("RemoveCardTypes") {
                None => out.push(CopyExcept::AddTypes {
                    card_types,
                    subtypes,
                }),
                Some("True")
                    if rd.rec.head() == Some(("AB", "CopyPermanent"))
                        && card_types == [CardType::Creature]
                        && subtypes.len() == 1
                        && let Some(kind) = card_model::CreatureType::named(&subtypes[0])
                        && rd.get("RemoveSubTypes") == Some("True") =>
                {
                    out.push(CopyExcept::CreatureOnly(kind));
                }
                Some("True")
                    if ts == "Artifact"
                        && rd.rec.head() == Some(("DB", "Clone"))
                        && rd.rec.get("Choices") == Some("Creature") =>
                {
                    out.push(CopyExcept::ArtifactOnly)
                }
                Some("True")
                    if ts == "Vehicle & Artifact"
                        && rd.rec.head() == Some(("DB", "Clone"))
                        && rd.rec.get("Choices") == Some("Creature.OppCtrl")
                        && rd.get("RemoveSubTypes") == Some("True")
                        && rd
                            .rec
                            .get("AddKeywords")
                            .is_some_and(|k| k.starts_with("Crew:")) =>
                {
                    out.push(CopyExcept::VehicleOnly)
                }
                Some(_) => {
                    self.block("copy:unsupported card type replacement");
                    return None;
                }
            }
        }
        match (rd.get("SetPower"), rd.get("SetToughness")) {
            (None, None) => {}
            (Some(p), Some(t)) => match (p.parse::<i32>(), t.parse::<i32>()) {
                (Ok(power), Ok(toughness)) => out.push(CopyExcept::SetPT { power, toughness }),
                _ => {
                    self.block("copy:SetPower variable");
                    ok = false;
                }
            },
            _ => {
                self.block("copy:SetPower without SetToughness");
                ok = false;
            }
        }
        if let Some(cs) = rd.get("AddColors") {
            let colors = cs
                .split(',')
                .map(str::trim)
                .map(color)
                .collect::<Option<Vec<_>>>();
            if let Some(colors) = colors
                && rd.rec.get("SetColor").is_none()
            {
                out.push(CopyExcept::AddColors(colors));
            } else {
                self.block("copy:AddColors");
                ok = false;
            }
        }
        // CR 707.9a. Resolve these indices on the card providing
        // the exception, even on a subsequent copy of the copy.
        for (key, kind) in [
            ("AddAbilities", Given::Activated),
            ("AddStaticAbilities", Given::Static),
        ] {
            if let Some(name) = rd.get(key) {
                if name.is_empty() || name.contains(['&', ',']) {
                    self.block(format!("copy:{key} needs one ability"));
                    return None;
                }
                let mut outer = std::mem::take(&mut self.used_svars);
                let added = self.grant(kind, name, '&');
                let bound = key != "AddAbilities"
                    || rd.rec.get("AddTriggers").is_some()
                    || rd.get("AddSVars").is_none_or(|v| {
                        v.split(',')
                            .map(str::trim)
                            .all(|n| self.used_svars.contains(n))
                    });
                self.used_svars.append(&mut outer);
                if !bound {
                    self.block("copy:unbound added ability reference");
                    return None;
                }
                out.push(CopyExcept::HasAbilities(added?));
            }
        }
        if let Some(cs) = rd.get("SetColor") {
            let mut colors = Vec::new();
            for c in cs.split(',').map(str::trim) {
                match color(c) {
                    Some(c) => colors.push(c),
                    None if c == "Colorless" => {}
                    None => {
                        self.block(format!("copy:SetColor {c}"));
                        ok = false;
                    }
                }
            }
            out.push(CopyExcept::SetColors(colors));
        }
        if let Some(ts) = rd.get("SetCreatureTypes") {
            let mut types = Vec::new();
            for t in &card_model::split_subtypes(ts) {
                if self.known.subtypes.contains(t) {
                    types.push(t.to_string());
                } else {
                    self.block(format!("copy:SetCreatureTypes {}", shape(t)));
                    ok = false;
                }
            }
            out.push(CopyExcept::SetCreatureTypes(types));
        }
        ok.then_some(out)
    }
}
