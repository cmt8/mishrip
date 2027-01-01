//! Translate as-enters choices, counter placement and replacement costs.

use super::{
    LineOrder, Rd, Tx, card_type, keyword, player_counter_kind, require_fields, revolt_condition,
    shape,
};
use card_model::{
    AbilityDef, Affected, Amount, ChoiceOf, Cmp, Color, Condition, ContinuousEffect, CounterKind,
    ReplaceWith, Replaces, Selector, Who,
};
use std::collections::BTreeSet;

impl<'a> Tx<'a> {
    // CR 400.7d. Both names query the incoming spell, whose
    // recorded payment survives its move to the battlefield.
    pub(super) fn entry_mana_source(&mut self, number: &str) -> Option<card_model::PaidSource> {
        let raw = self.face.svars.get(number)?;
        let kind = raw
            .strip_prefix("ReplacedCard$CastTotalManaSpent ")
            .or_else(|| raw.strip_prefix("ReplacedCardLKI$CastTotalManaSpent "))?;
        let source = match kind {
            "Artifact" => card_model::PaidSource::Artifact,
            "Creature" => card_model::PaidSource::Creature,
            "Treasure" => card_model::PaidSource::Treasure,
            _ => return None,
        };
        self.svar(number)?;
        Some(source)
    }

    pub(super) fn enters_with(kind: CounterKind, amount: Amount) -> ReplaceWith {
        match amount {
            Amount::Fixed(n) => ReplaceWith::EntersWithCounters { kind, n },
            amount => ReplaceWith::EntersWithCounted { kind, amount },
        }
    }

    /// `K:etbCounter:<type>:<amount>[:<condition>[:<description>]]` — "this permanent
    /// enters with N counters on it".
    pub(super) fn etb_counter(&mut self, k: &str) -> Option<AbilityDef> {
        let parts: Vec<&str> = k.split(':').collect();
        let kind = self.counter_kind(parts.get(1).copied());
        if let Some(&clause) = parts.get(3)
            && clause != "no Condition"
        {
            let n = parts.get(2)?.parse::<u32>().ok().filter(|n| *n > 0);
            let (Some(n), Some(test)) = (n, self.entry_condition(clause)) else {
                self.block("kw:etbCounter-condition");
                return None;
            };
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersWithIf {
                    kind: kind?,
                    n,
                    test,
                },
            });
        }
        let text = parts.get(2).copied().unwrap_or("1");
        // D-2409, CR 614.12. Only this permanent's own entry
        // replacement has the required pre-entry battlefield here.
        if self
            .face
            .svars
            .get(text)
            .is_some_and(|s| s.starts_with("Count$LastStateBattlefield "))
        {
            let raw = self
                .svar(text)?
                .strip_prefix("Count$LastStateBattlefield ")?;
            let (filter, plus) = match raw.split_once('/') {
                None => (raw, None),
                Some((filter, op)) => {
                    let Some(n) = op.strip_prefix("Plus.").and_then(|n| n.parse::<u32>().ok())
                    else {
                        self.block("kw:entry battlefield arithmetic");
                        return None;
                    };
                    (filter, Some(n))
                }
            };
            if !filter
                .strip_suffix(".YouCtrl+Other")
                .is_some_and(|ty| ty == "Creature" || card_model::is_creature_type(ty))
            {
                self.block("kw:entry battlefield filter");
                return None;
            }
            let count = Amount::Count(self.selector(filter)?);
            let amount = match plus {
                Some(n) => Amount::Calc(Box::new(count), card_model::Calc::Plus(n)),
                None => count,
            };
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: Self::enters_with(kind?, amount),
            });
        }
        // D-1545. The two card types form a union. A split card can
        // have both types but contributes just one counter.
        if self.face.keywords.iter().any(|kw| kw == "Delve")
            && kind == Some(CounterKind::PlusOne)
            && self.face.svars.get(text).is_some_and(|v| {
                v == "Count$ValidExile Instant.ExiledWithSource,Sorcery.ExiledWithSource"
            })
        {
            self.used_svars.insert(text.to_string());
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersWithDelvedSpells,
            });
        }
        let amount = if self.has_multikicker()
            && self
                .face
                .svars
                .get(text)
                .is_some_and(|v| v == "Count$TimesKicked")
        {
            self.used_svars.insert(text.to_string());
            Some(Amount::TimesKicked)
        } else {
            self.counted(text, true)
        };
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: Self::enters_with(kind?, amount?),
        })
    }

    /// CR 614.12. The check happens before entry, including for a
    /// token with no object id yet. No context of a resolving ability.
    fn entry_condition(&mut self, clause: &str) -> Option<card_model::EntryCondition> {
        use card_model::EntryCondition;
        if clause.contains('|') {
            return None;
        }
        if clause == "ValidCard$ Card.Self+wasCastByYou" {
            return Some(EntryCondition::CastByYou);
        }
        if clause == "ValidCard$ Card.Self+escaped" {
            return Some(EntryCondition::Escaped);
        }
        let mut check = if clause == "Revolt$ True" {
            revolt_condition()
        } else if let Some(filter) = clause.strip_prefix("IsPresent$ ") {
            Condition::Control {
                what: self.selector(filter)?,
                at_least: 1,
            }
        } else {
            let name = clause.strip_prefix("CheckSVar$ ")?;
            if self.has_kicker()
                && let Some(value) = self.face.svars.get(name)
                && matches!(value.as_str(), "Count$Kicked.1.0" | "Count$Kicked.0.1")
            {
                self.svar(name)?;
                return Some(EntryCondition::Kicked(value == "Count$Kicked.1.0"));
            }
            let amount = if name.starts_with("Count$") {
                self.expr_text(name, 0)?
            } else if self
                .face
                .svars
                .get(name)
                .is_some_and(|v| v == "Count$wasCastFromYourHandByYou.1.0")
            {
                self.svar(name)?;
                return Some(EntryCondition::CastFromYourHand);
            } else {
                self.expr(name)?
            };
            if !amount.stands_alone() {
                return None;
            }
            Condition::Compare {
                amount,
                cmp: Cmp::AtLeast,
                n: 1,
            }
        };
        let mut needs_context = false;
        check.selectors_mut(&mut |s| {
            needs_context |=
                s.chosen.is_some() || s.noted.is_some() || s.resolving_mana_value().is_some()
        });
        (!needs_context).then(|| EntryCondition::Check(Box::new(check)))
    }

    /// `K:ETBReplacement:Other:<SVar>:Mandatory:Battlefield:<ValidCard>` whose SVar puts
    /// counters on the entering permanent, or an as-entering choice.
    pub(super) fn etb_replacement(&mut self, k: &str) -> Option<AbilityDef> {
        let parts: Vec<&str> = k.splitn(6, ':').collect();
        // "As this enters, choose a creature type / a color" (CR 614.1c, 614.12a).
        if let [_, "Other", svar] = parts.as_slice() {
            return self.etb_choice(svar);
        }
        if let [_, "Other", svar, "Optional"] = parts.as_slice() {
            let exchange = (|| {
                let rec = self.sub(svar)?;
                let next = rec.get("SubAbility")?;
                if rec.head() == Some(("DB", "Tap")) {
                    // D-1745. No separate trigger. The controller is
                    // the player chosen by the entry event.
                    require_fields(
                        rec,
                        &[
                            ("DB", "Tap"),
                            ("ETB", "True"),
                            ("Defined", "Self"),
                            ("SubAbility", next),
                        ],
                    )?;
                    let more = self.sub(next)?;
                    let (kind, count) = match more.head()? {
                        ("DB", api @ ("Radiation" | "Poison")) => {
                            let n = more.get("Num")?;
                            require_fields(more, &[("DB", api), ("Defined", "You"), ("Num", n)])?;
                            (
                                if api == "Radiation" {
                                    CounterKind::RAD
                                } else {
                                    CounterKind::POISON
                                },
                                n,
                            )
                        }
                        ("DB", "PutCounter") => {
                            let ty = more.get("CounterType")?;
                            let n = more.get("CounterNum")?;
                            require_fields(
                                more,
                                &[
                                    ("DB", "PutCounter"),
                                    ("Defined", "You"),
                                    ("CounterType", ty),
                                    ("CounterNum", n),
                                ],
                            )?;
                            (player_counter_kind(Some(ty))?, n)
                        }
                        _ => return None,
                    };
                    let n = count.parse::<u32>().ok().filter(|&n| n > 0)?;
                    return Some(AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::MayEnterTappedForCounters { kind, n },
                    });
                }
                let mut fields = vec![
                    ("DB", "ChooseCard"),
                    ("Defined", "You"),
                    ("Choices", "Creature.Other"),
                    ("SubAbility", next),
                ];
                if let Some(title) = rec.get("ChoiceTitle") {
                    fields.push(("ChoiceTitle", title));
                }
                require_fields(rec, &fields)?;
                require_fields(
                    self.sub(next)?,
                    &[("DB", "ExchangeTextBox"), ("Defined", "Self & ChosenCard")],
                )?;
                Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::ExchangeText,
                })
            })();
            if exchange.is_none() {
                self.block("kw:ETBReplacement:optional choice");
            }
            return exchange;
        }
        // "You may have this enter as a copy of …" (CR 707.5, 614.1c).
        if parts.get(1) == Some(&"Copy") {
            return self.etb_copy(&parts);
        }
        let [_, "Other", svar, "Mandatory", "Battlefield", valid] = parts.as_slice() else {
            self.block("kw:ETBReplacement");
            return None;
        };
        let Some(rec) = self.records.iter().find(|(n, _)| n == svar).map(|(_, r)| r) else {
            self.block("kw:ETBReplacement");
            return None;
        };
        if rec.head() != Some(("DB", "PutCounter")) || rec.get("Defined") != Some("ReplacedCard") {
            self.block("kw:ETBReplacement");
            return None;
        }
        let rec = self.sub(svar)?;
        let rd = Rd::new(rec, "ETBReplacement PutCounter");
        rd.get("Defined");
        if rd.get("ETB") != Some("True") {
            self.block("kw:ETBReplacement");
            return None;
        }
        let kind = self.counter_kind(rd.get("CounterType"));
        let number = rd.get("CounterNum").unwrap_or("1");
        // CR 400.7d. The payment belongs to the entering card, not
        // the permanent with this replacement ability.
        if let Some(source) = self.entry_mana_source(number) {
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::Replacement {
                replaces: Replaces::OtherEnters(self.selector(valid)?),
                with: ReplaceWith::EntersWithSourceMana {
                    kind: kind?,
                    source,
                },
            });
        }
        // CR 614.12. Compare against the incoming permanent, not
        // the replacement's source or the spell on the stack.
        if let Some(test) = self
            .face
            .svars
            .get(number)
            .and_then(|v| v.strip_prefix("Count$Compare ReplacedCard$CardManaCost "))
        {
            let mut parts = test.split('.');
            let (cmp, threshold) = self.compare(parts.next()?)?;
            let then = parts.next()?.parse::<u32>().ok().filter(|&n| n > 0)?;
            let otherwise = parts.next()?.parse::<u32>().ok().filter(|&n| n > 0)?;
            if parts.next().is_some() {
                return None;
            }
            self.svar(number)?;
            let mut sel = self.permanent_selector(valid)?;
            // Factor out a shared "other" for the description.
            if !sel.one_of.is_empty() && sel.one_of.iter().all(|branch| branch.other) {
                sel.other = true;
                for branch in &mut sel.one_of {
                    branch.other = false;
                }
            }
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::Replacement {
                replaces: Replaces::OtherEnters(sel),
                with: ReplaceWith::EntersWithCountersByManaValue {
                    kind: kind?,
                    cmp,
                    threshold,
                    then,
                    otherwise,
                },
            });
        }
        let amount = self.counted(number, false)?;
        let sel = self.selector(valid)?;
        let with = if let Some(name) = rd.get("ConditionCheckSVar") {
            // CR 614.12. This ability belongs to a permanent already
            // in play. Cast and payment facts about the entering
            // permanent cannot serve as its own history.
            let test = self.entry_condition(&format!("CheckSVar$ {name}"));
            let (Some(test @ card_model::EntryCondition::Check(_)), Amount::Fixed(n @ 1..)) =
                (test, amount)
            else {
                self.block("ETBReplacement:unsupported check for another permanent");
                return None;
            };
            ReplaceWith::EntersWithIf {
                kind: kind?,
                n,
                test,
            }
        } else if let Some(sub) = rd.get("SubAbility") {
            // D-640. The granted subtype and counters are a single
            // replacement, including when the source has zero power.
            let extra = self.sub(sub)?;
            let subtype = extra.get("Types")?;
            require_fields(
                extra,
                &[
                    ("DB", "Animate"),
                    ("Defined", "ReplacedCard"),
                    ("Duration", "Permanent"),
                    ("Types", subtype),
                ],
            )?;
            if kind? != CounterKind::PlusOne
                || amount != Amount::SourcePower
                || !matches!(*valid, "Creature.YouCtrl+Other" | "Creature.Other+YouCtrl")
                || !card_model::is_creature_type(subtype)
            {
                self.block("ETBReplacement:unsupported extra subtype");
                return None;
            }
            ReplaceWith::EntersWithPowerAndSubtype(subtype.to_string())
        } else {
            Self::enters_with(kind?, amount)
        };
        rd.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces: Replaces::OtherEnters(sel),
            with,
        })
    }

    // CR 614.12a, 122.6. One choice of a subset, followed by
    // entry counters based on the number of counters removed.
    fn remove_for_entry(&mut self, svar: &str) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 {
            return None;
        }
        let remove = self.sub(svar)?;
        let choices = remove.get("Choices")?;
        let next = remove.get("SubAbility")?;
        require_fields(
            remove,
            &[
                ("DB", "RemoveCounter"),
                ("Choices", choices),
                ("ChoiceOptional", "True"),
                ("CounterType", "All"),
                ("RememberAmount", "True"),
                ("SubAbility", next),
            ],
        )?;
        let mut types = Vec::new();
        for choice in choices.split(',') {
            let ty = card_type(choice.trim().strip_suffix(".HasCounters")?)?;
            if !card_model::KeepByType::PERMANENT_TYPES.contains(&ty) || types.contains(&ty) {
                return None;
            }
            types.push(ty);
        }
        let put = self.sub(next)?;
        let count = put.get("CounterNum")?;
        let end = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("ETB", "True"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
                ("CounterNum", count),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let n = match self.svar(count)?.strip_prefix("Count$RememberedNumber")? {
            "" => 1,
            times => times
                .strip_prefix("/Times.")?
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)?,
        };
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersByRemovingCounters { types, n },
        })
    }

    /// D-1747. The three flags have no independent use. The choice is on
    /// the permanent, so CR 400.7 implements the entire validated reset.
    pub(super) fn keyword_pair_entry(
        &mut self,
        svar: &str,
        abilities: &mut Vec<(usize, AbilityDef)>,
        order: &LineOrder,
    ) -> Option<()> {
        let face = self.face;
        if !face.abilities.is_empty() || !face.replacements.is_empty() || face.keywords.len() != 1 {
            return None;
        }
        let choice = self.sub(svar)?;
        let names = choice.get("Choices")?;
        require_fields(choice, &[("DB", "GenericChoice"), ("Choices", names)])?;
        let [reset] = face.triggers.as_slice() else {
            return None;
        };
        let mut clear = reset.get("Execute")?;
        require_fields(
            reset,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("Execute", clear),
                ("Static", "True"),
            ],
        )?;
        let affected = face.statics.first()?.get("Affected")?;
        let kind = card_model::CreatureType::named(affected.strip_suffix(".YouCtrl")?)?;
        let mut pairs = Vec::new();
        let mut flags = BTreeSet::new();
        let mut names = names.split(',');
        for i in 0..3 {
            let option = self.sub(names.next()?)?;
            let flag = option.get("SVar")?;
            if flag.is_empty() || !flags.insert(flag) || self.svar(flag)? != "Number$0" {
                return None;
            }
            require_fields(
                option,
                &[
                    ("DB", "StoreSVar"),
                    ("SVar", flag),
                    ("Type", "Number"),
                    ("Expression", "1"),
                ],
            )?;
            let grant = face.statics.get(i)?;
            let kws = grant.get("AddKeyword")?;
            let mut fields = vec![
                ("Mode", "Continuous"),
                ("Affected", affected),
                ("AddKeyword", kws),
                ("CheckSVar", flag),
                ("SVarCompare", "EQ1"),
            ];
            if i != 0 {
                fields.push(("Secondary", "True"));
            }
            require_fields(grant, &fields)?;
            let (one, two) = kws.split_once(" & ")?;
            pairs.push([keyword(one)?, keyword(two)?]);
            let stage = self.sub(clear)?;
            let mut fields = vec![
                ("DB", "StoreSVar"),
                ("SVar", flag),
                ("Type", "Number"),
                ("Expression", "0"),
            ];
            if i != 2 {
                clear = stage.get("SubAbility")?;
                fields.push(("SubAbility", clear));
            }
            require_fields(stage, &fields)?;
        }
        if names.next().is_some() {
            return None;
        }
        // Only independent fixed P/T bonuses may follow these flags.
        for bonus in face.statics.iter().skip(3) {
            let power = bonus.get("AddPower")?;
            let toughness = bonus.get("AddToughness")?;
            power.parse::<i32>().ok()?;
            toughness.parse::<i32>().ok()?;
            let count = bonus.get("PresentCompare")?;
            count.strip_prefix("GE")?.parse::<u32>().ok()?;
            require_fields(
                bonus,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("IsPresent", affected),
                    ("PresentCompare", count),
                    ("AddPower", power),
                    ("AddToughness", toughness),
                ],
            )?;
        }
        let [a, b] = pairs[0];
        let c = pairs[1][1];
        let keys = [a, b, c];
        if pairs[1] != [b, c] || pairs[2] != [a, c] || !card_model::KeywordPair::valid_menu(keys) {
            return None;
        }
        let s = Selector {
            subtypes: vec![kind.name().into()],
            controller: Who::You,
            ..Selector::default()
        };
        abilities.push((
            0,
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Choose(ChoiceOf::KeywordPair(keys)),
            },
        ));
        abilities.push((
            order.statics[0],
            AbilityDef::Static {
                only_if: None,
                affected: Affected::All(s),
                effects: vec![ContinuousEffect::ChosenKeywordPair(keys)],
            },
        ));
        Some(())
    }

    /// D-1869. The roll and the counter placement are both
    /// instructions of the same as-enters replacement.
    fn entry_roll(&mut self, svar: &str) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 {
            return None;
        }
        let first = self.sub(svar)?;
        let x = first.get("Amount")?;
        let result = first.get("ResultSVar")?;
        let place = first.get("SubAbility")?;
        if result.is_empty()
            || self.face.svars.contains_key(result)
            || self.svar(x)? != "Count$xPaid"
        {
            return None;
        }
        let mut fields = vec![
            ("DB", "RollDice"),
            ("Amount", x),
            ("ETB", "True"),
            ("ResultSVar", result),
            ("SubAbility", place),
        ];
        let sides = if let Some(sides) = first.get("Sides") {
            fields.push(("Sides", sides));
            sides.parse::<u16>().ok().filter(|n| *n > 0)?
        } else {
            6
        };
        require_fields(first, &fields)?;
        let rec = self.sub(place)?;
        let kind = rec.get("CounterType")?;
        require_fields(
            rec,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", result),
                ("ETB", "True"),
            ],
        )?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithRolledCounters {
                kind: self.counter_kind(Some(kind))?,
                sides,
            },
        })
    }

    /// CR 114.2, 609.4b. A single linked permission belongs to the
    /// emblem's owner. The printed spending clause disambiguates the
    /// pair of color and type flags, as in D-1830.
    fn entry_exile_emblem(&mut self, svar: &str) -> Option<AbilityDef> {
        let rec = self.sub(svar)?;
        let rule = rec.get("StaticAbilities")?;
        let name = rec.get("Name")?;
        let image = rec.get("Image")?;
        if !name.starts_with("Emblem")
            || !image.starts_with("emblem_")
            || !self.oracle_says("mana of any color to cast those spells")
            || self.oracle_says("mana of any type")
        {
            return None;
        }
        require_fields(
            rec,
            &[
                ("DB", "Effect"),
                ("Name", name),
                ("Image", image),
                ("StaticAbilities", rule),
                ("Duration", "Permanent"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlayIgnoreType", "True"),
                ("MayPlayIgnoreColor", "True"),
                ("MayPlay", "True"),
                ("Affected", "Card.ExiledWithEffectSource"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let id = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: card_model::PlayerRule::PlayEmblemExile,
            only_if: None,
        });
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersEmblem {
                abilities: vec![id],
            },
        })
    }

    /// CR 607.2e. The entry replacement and upkeep must write
    /// the same variable and use the same live life-total count.
    pub(super) fn life_note_fields(&mut self, name: &str) -> Option<(&'a str, &'a str)> {
        if !self.permanent() || self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let note = self.sub(name)?;
        let value = note.get("SVar")?;
        let count = note.get("Expression")?;
        require_fields(
            note,
            &[
                ("DB", "StoreSVar"),
                ("SVar", value),
                ("Type", "CountSVar"),
                ("Expression", count),
            ],
        )?;
        if self.svar(value)? != "Number$0" || self.svar(count)? != "Count$YourLifeTotal" {
            return None;
        }
        Some((count, value))
    }

    /// `K:ETBReplacement:Other:<SVar>` whose SVar is `DB$ ChooseType | Type$ Creature` or
    /// `DB$ ChooseColor`, chosen by the permanent's controller: "As this enters, choose a
    /// creature type / a color." A Tap record uses the standard entry
    /// replacement. Any other effect there is named by its API.
    fn etb_choice(&mut self, svar: &str) -> Option<AbilityDef> {
        let Some(rec) = self.records.iter().find(|(n, _)| n == svar).map(|(_, r)| r) else {
            self.block("kw:ETBReplacement");
            return None;
        };
        let api = match rec.head() {
            Some(("DB", "StoreSVar")) => {
                if self.life_note_fields(svar).is_none() {
                    self.block("kw:ETBReplacement:unsupported life note");
                    return None;
                }
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::NoteLife,
                });
            }
            Some(("DB", "Effect")) if rec.get("Name").is_some_and(|n| n.starts_with("Emblem")) => {
                let entry = self.entry_exile_emblem(svar);
                if entry.is_none() {
                    self.block("kw:ETBReplacement:unsupported entry emblem");
                }
                return entry;
            }
            Some(("DB", "RollDice")) => {
                let entry = self.entry_roll(svar);
                if entry.is_none() {
                    self.block("kw:ETBReplacement:unsupported die roll");
                }
                return entry;
            }
            Some(("DB", "RemoveCounter")) => {
                let entry = self.remove_for_entry(svar);
                if entry.is_none() {
                    self.block("kw:ETBReplacement:counter removal");
                }
                return entry;
            }
            Some(("DB", "Tap")) => {
                let rec = self.sub(svar)?;
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: self.enters_with_record(rec, true)?,
                });
            }
            Some(("DB", "AlterAttribute")) if rec.get("Attributes") == Some("Prepared") => {
                let rec = self.sub(svar)?;
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: self.enters_with_record(rec, true)?,
                });
            }
            Some(("DB", "NameCard"))
                if self.permanent() && !self.in_effect && self.granting == 0 =>
            {
                let rd = Rd::new(self.sub(svar)?, "ETBReplacement NameCard");
                let nonland = match (rd.get("Defined"), rd.get("ValidCards")) {
                    (Some("You"), None) => false,
                    (Some("You"), Some("Card.nonLand")) => true,
                    _ => {
                        self.block("entry name:unsupported chooser or restriction");
                        return None;
                    }
                };
                rd.finish(&mut self.blockers);
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Choose(ChoiceOf::CardName { nonland }),
                });
            }
            Some(("DB", "ChoosePlayer")) if rec.get("RememberChosen") == Some("True") => {
                let first = self.sub(svar)?;
                let Some(next) = first.get("SubAbility") else {
                    self.block("entry players:missing second choice");
                    return None;
                };
                let second = self.sub(next)?;
                if !self.permanent()
                    || require_fields(
                        first,
                        &[
                            ("DB", "ChoosePlayer"),
                            ("Defined", "You"),
                            ("Choices", "Player"),
                            ("RememberChosen", "True"),
                            ("SubAbility", next),
                        ],
                    )
                    .is_none()
                    || require_fields(
                        second,
                        &[
                            ("DB", "ChoosePlayer"),
                            ("Defined", "You"),
                            ("Choices", "NonChosenPlayer"),
                        ],
                    )
                    .is_none()
                {
                    self.block("entry players:expected two distinct players");
                    return None;
                }
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Choose(ChoiceOf::TwoPlayers),
                });
            }
            Some(("DB", "ChooseDirection")) => {
                let first = self.sub(svar)?;
                if !self.permanent()
                    || self.granting != 0
                    || self.in_effect
                    || self.in_delayed
                    || require_fields(first, &[("DB", "ChooseDirection")]).is_none()
                    || self
                        .face
                        .statics
                        .iter()
                        .filter(|r| {
                            r.get("DefenderNotNearestToYouInChosenDirection") == Some("True")
                        })
                        .count()
                        != 1
                {
                    self.block("entry direction:expected a single linked attack restriction");
                    return None;
                }
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Choose(ChoiceOf::direction()),
                });
            }
            Some(("DB", "GenericChoice")) if rec.get("SetChosenMode") == Some("True") => {
                let rec = self.sub(svar)?;
                let rd = Rd::new(rec, "entry words");
                let Some((a, b)) = rd.get("Choices").and_then(|v| v.split_once(',')) else {
                    self.block("entry words:expected a pair");
                    return None;
                };
                if rd.get("Defined") != Some("You")
                    || rd.get("SetChosenMode") != Some("True")
                    // Forge preserves the printed words under text changes.
                    || !matches!(rd.get("LockInText"),None|Some("True"))
                    || !matches!(rd.get("ShowChoice"), None | Some("ExceptSelf"))
                    || a == b
                    || !self.permanent()
                {
                    self.block("entry words:unsupported choice");
                    return None;
                }
                rd.finish(&mut self.blockers);
                let (Some(first), Some(second)) = (
                    card_model::ChoiceWord::new(a),
                    card_model::ChoiceWord::new(b),
                ) else {
                    self.block("entry words:unsupported labels");
                    return None;
                };
                for label in [a, b] {
                    let action = self.sub(label)?;
                    if action.head() != Some(("DB", "Pump"))
                        || action.get("SpellDescription") != Some(label)
                        || action.params.len() != 2
                    {
                        self.block("entry words:option must be a bare label");
                        return None;
                    }
                }
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Choose(ChoiceOf::Words([first, second])),
                });
            }
            Some((
                "DB",
                api @ ("ChooseType" | "ChooseColor" | "ChooseNumber" | "ChoosePlayer"),
            )) => api,
            Some((_, api)) => {
                self.block(format!("kw:ETBReplacement:{api}"));
                return None;
            }
            None => {
                self.block("kw:ETBReplacement");
                return None;
            }
        };
        let rec = self.sub(svar)?;
        let rd = Rd::new(rec, format!("ETBReplacement {api}"));
        // Applied to the entering card (as every choice here is).
        if !matches!(rd.get("ETB"), None | Some("True")) {
            self.block(format!("param:ETBReplacement {api}.ETB"));
        }
        let with = if api == "ChooseType"
            && rd.rec.get("Type") == Some("Creature")
            && let Some(list) = rd.get("ValidTypes")
        {
            self.choice(&rd, api)?;
            let names = list
                .split(',')
                .map(|s| card_model::CreatureType::named(s.trim()))
                .collect::<Option<Vec<_>>>();
            let Some(names) = names.filter(|v| v.iter().collect::<BTreeSet<_>>().len() == v.len())
            else {
                self.block("ChooseType:expected distinct creature types");
                return None;
            };
            ReplaceWith::ChooseCreatureType(names)
        } else if api == "ChooseType"
            && rd.rec.get("Type") == Some("Card")
            && let Some(list) = rd.get("InvalidTypes")
        {
            rd.get("Type");
            // CR 205.2a. An exclusion from card types is distinct
            // from an instruction restricted to permanent types.
            let excluded = list
                .split(',')
                .map(|word| card_type(word.trim()))
                .collect::<Option<Vec<_>>>();
            let Some(choices) = excluded
                .as_deref()
                .and_then(card_model::CardTypeChoices::excluding)
                .filter(|_| {
                    rd.get("Defined") == Some("You")
                        && self.oracle_says("choose a card type other than")
                })
            else {
                self.block("ChooseType:expected distinct excluded card types on entry");
                return None;
            };
            ReplaceWith::Choose(ChoiceOf::CardType(choices))
        } else if api == "ChooseNumber" {
            let min = rd.get("Min").and_then(|s| s.parse::<u8>().ok());
            let max = rd.get("Max").and_then(|s| s.parse::<u8>().ok());
            if let (Some(min), Some(max)) = (min, max)
                && min <= max
                && matches!(rd.get("Defined"), None | Some("You"))
            {
                ReplaceWith::Choose(ChoiceOf::Number {
                    min: min.into(),
                    max: max.into(),
                })
            } else if rd.rec.get("Min").is_none()
                && rd.rec.get("Max").is_none()
                && rd.get("Defined") == Some("You")
                && self.face.statics.iter().any(|s| {
                    s.get("Mode") == Some("CantBeCast")
                        && s.get("ValidCard") == Some("Card.nonCreature+cmcEQChosen")
                })
            {
                ReplaceWith::Choose(ChoiceOf::Number {
                    min: 0,
                    max: u32::MAX,
                })
            } else {
                self.block("kw:ETBReplacement:ChooseNumber needs an explicit public range");
                return None;
            }
        } else {
            ReplaceWith::Choose(self.choice(&rd, api)?)
        };
        if rd.get("SubAbility").is_some() {
            self.block(format!("kw:ETBReplacement:{api}+SubAbility"));
            return None;
        }
        rd.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with,
        })
    }

    /// A creature type (CR 205.3m), listed card type (CR 205.2),
    /// color (CR 105.4), or a player as this enters (CR 614.12a).
    pub(super) fn choice(&mut self, rd: &Rd<'a>, api: &str) -> Option<ChoiceOf> {
        match rd.get("Defined") {
            None | Some("You") => {}
            Some(other) => {
                self.block(format!("{api}:chooser {}", shape(other)));
                return None;
            }
        }
        match api {
            "ChoosePlayer" => {
                if rd.rec.get("Defined") != Some("You") || rd.get("Choices") != Some("Player") {
                    self.block("kw:ETBReplacement:ChoosePlayer");
                    return None;
                }
                Some(ChoiceOf::Player)
            }
            "ChooseType" => match rd.get("Type") {
                Some("Creature") => Some(ChoiceOf::CreatureType),
                Some("Basic Land") => Some(ChoiceOf::BasicLand),
                Some("Card")
                    if rd.rec.get("ValidTypes").is_none()
                        && rd.rec.get("InvalidTypes").is_none() =>
                {
                    Some(ChoiceOf::CardType(
                        card_model::CardTypeChoices::UNRESTRICTED,
                    ))
                }
                // CR 110.4. Card types that also occur on permanent
                // cards need not themselves be permanent types.
                Some("Card")
                    if self.in_spell
                        && rd.rec.get("ValidTypes").is_none()
                        && rd.rec.get("InvalidTypes") == Some("Instant,Sorcery,Kindred")
                        && self.oracle_says("choose a permanent type") =>
                {
                    rd.get("InvalidTypes");
                    card_model::CardTypeChoices::new(&card_model::KeepByType::PERMANENT_TYPES)
                        .map(ChoiceOf::CardType)
                }
                Some("Card") if rd.rec.get("ValidTypes").is_some() => {
                    let types = rd
                        .get("ValidTypes")?
                        .split(',')
                        .map(|name| card_type(name.trim()))
                        .collect::<Option<Vec<_>>>();
                    let Some(list) = types.as_deref().and_then(card_model::CardTypeChoices::new)
                    else {
                        self.block("ChooseType:expected distinct card types");
                        return None;
                    };
                    Some(ChoiceOf::CardType(list))
                }
                other => {
                    self.block(format!("ChooseType:{}", other.unwrap_or("?")));
                    None
                }
            },
            "ChooseColor" => match rd.get("Exclude") {
                None => Some(ChoiceOf::Color),
                Some(name) => {
                    let excluded = match name {
                        "white" => Color::White,
                        "blue" => Color::Blue,
                        "black" => Color::Black,
                        "red" => Color::Red,
                        "green" => Color::Green,
                        _ => {
                            self.block("ChooseColor.Exclude:expected one color");
                            return None;
                        }
                    };
                    Some(ChoiceOf::ColorExcept(excluded))
                }
            },
            _ => unreachable!("not a choice: {api}"),
        }
    }
}
