//! Translate repeated actions, including one iteration for each player.

use super::{
    Chain, Rd, Record, Tx, card_type, for_players, monarch_condition, player_counter_kind,
    require_fields,
};
use card_model::{
    Amount, Body, CardType, ContinuousEffect, EachPlayerAction, Effect, Mode, PlayerRef, Selector,
    TargetFilter, Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2f, 701.24d. The loop counts each owner's original
    /// permanents, then two distinct simultaneous entry instructions
    /// consume the same public reveals.
    pub(super) fn shuffle_owned_permanents(&mut self, first: &'a Record) -> Option<Body> {
        let shuffle = first.get("RepeatSubAbility")?;
        let initial = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", shuffle),
                ("SubAbility", initial),
            ],
        )?;
        let shuffle = self.sub(shuffle)?;
        let reveal = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Permanent.RememberedPlayerOwn"),
                ("Imprint", "True"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("Shuffle", "True"),
                ("SubAbility", reveal),
            ],
        )?;
        let reveal = self.sub(reveal)?;
        let n = reveal.get("PeekAmount")?;
        let clear = reveal.get("SubAbility")?;
        require_fields(
            reveal,
            &[
                ("DB", "PeekAndReveal"),
                ("Defined", "Remembered"),
                ("PeekAmount", n),
                ("NoPeek", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(n)? != "Imprinted$Amount" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        let mut next = initial;
        for types in [
            "Artifact.IsRemembered,Creature.IsRemembered,Land.IsRemembered",
            "Enchantment.IsRemembered",
        ] {
            let action = self.sub(next)?;
            next = action.get("SubAbility")?;
            require_fields(
                action,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("ChangeType", types),
                    ("Origin", "Library"),
                    ("Destination", "Battlefield"),
                    ("ForgetChanged", "True"),
                    ("SubAbility", next),
                ],
            )?;
        }
        let bottom = self.sub(next)?;
        let clear = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("LibraryPosition", "-1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ShuffleOwnedPermanents,
        }))
    }

    /// D-1391. Only cards from this pass participate in the comparison.
    /// Check both reset steps and the script's library bound.
    pub(super) fn repeat_color_mill(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let target = match valid {
            "Player" => TargetFilter::Player,
            "Opponent" => TargetFilter::Opponent,
            _ => return None,
        };
        let start = first.get("RepeatSubAbility")?;
        let max = first.get("MaxRepeat")?;
        let check = first.get("RepeatCheckSVar")?;
        let end = first.get("SubAbility")?;
        let mut fields = vec![
            (root, "Repeat"),
            ("ValidTgts", valid),
            ("RepeatSubAbility", start),
            ("MaxRepeat", max),
            ("RepeatCheckSVar", check),
            ("RepeatSVarCompare", "GE2"),
            ("SubAbility", end),
        ];
        if root == "AB" {
            fields.push(("Cost", first.get("Cost")?));
        }
        require_fields(first, &fields)?;
        if self.svar(max)? != "TargetedPlayer$CardsInLibrary" {
            return None;
        }
        let nonland = match self.svar(check)? {
            "Remembered$Valid Card.nonLand+SharesColorWithOther Remembered" => true,
            "Remembered$Valid Card.SharesColorWithOther Remembered" => false,
            _ => return None,
        };
        let start = self.sub(start)?;
        let mill = start.get("SubAbility")?;
        require_fields(
            start,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", mill),
            ],
        )?;
        require_fields(
            self.sub(mill)?,
            &[
                ("DB", "Mill"),
                ("NumCards", "2"),
                ("Defined", "Targeted"),
                ("RememberMilled", "True"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![target],
            groups: vec![],
            effect: Effect::RepeatMillForColor { nonland },
        })
    }

    /// D-687. Both tests must inspect exactly the same subtype of the
    /// current iteration's milled cards. Check both cleanup boundaries.
    pub(super) fn repeat_token_mill(&mut self, first: &'a Record) -> Option<Mode> {
        let begin = first.get("RepeatSubAbility")?;
        let check = first.get("RepeatCheckSVar")?;
        let end = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Repeat"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("RepeatCheckSVar", check),
                ("RepeatSubAbility", begin),
                ("RepeatSVarCompare", "EQ1"),
                ("SubAbility", end),
            ],
        )?;
        let filter = self.svar(check)?.strip_prefix("Remembered$Valid ")?;
        let subtype = card_model::CreatureType::named(filter.strip_prefix("Card.")?)?;
        let begin = self.sub(begin)?;
        let create = begin.get("SubAbility")?;
        require_fields(
            begin,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", create),
            ],
        )?;
        let create = self.sub(create)?;
        let token = create.get("TokenScript")?;
        let mill = create.get("SubAbility")?;
        require_fields(
            create,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("Planeswalker", "True"),
                ("SubAbility", mill),
            ],
        )?;
        let mill = self.sub(mill)?;
        let put = mill.get("SubAbility")?;
        require_fields(
            mill,
            &[
                ("DB", "Mill"),
                ("Defined", "You"),
                ("NumCards", "1"),
                ("RememberMilled", "True"),
                ("SubAbility", put),
            ],
        )?;
        require_fields(
            self.sub(put)?,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "LOYALTY"),
                ("CounterNum", "1"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", filter),
                ("ConditionCompare", "EQ1"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::RepeatTokenMill {
                token: token.into(),
                subtype,
            },
        })
    }

    /// D-472. Check every dependency of the Repeat, including
    /// both independent exits and the empty-library guard.
    pub(super) fn repeated_unique_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let start = first.get("RepeatSubAbility")?;
        let taken = first.get("RepeatCheckSVar")?;
        let done = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("RepeatSubAbility", start),
                ("RepeatCheckSVar", taken),
                ("RepeatSVarCompare", "EQ0"),
                ("RepeatDefined", "Imprinted"),
                ("RepeatPresent", "Card.sharesNameWith Remembered"),
                ("RepeatCompare", "EQ0"),
                ("SubAbility", done),
            ],
        )?;
        if self.svar(taken)? != "Count$ValidHand Card.IsImprinted" {
            return None;
        }
        let remember = self.sub(start)?;
        let clear = remember.get("SubAbility")?;
        require_fields(
            remember,
            &[
                ("DB", "Pump"),
                ("RememberObjects", "Imprinted"),
                ("SubAbility", clear),
            ],
        )?;
        let clear = self.sub(clear)?;
        let exile = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearImprinted", "True"),
                ("SubAbility", exile),
            ],
        )?;
        let exile = self.sub(exile)?;
        let keep = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("Imprint", "True"),
                ("SubAbility", keep),
            ],
        )?;
        let keep = self.sub(keep)?;
        let check = keep.get("ConditionCheckSVar")?;
        let end = keep.get("SubAbility")?;
        require_fields(
            keep,
            &[
                ("DB", "ChangeZone"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "EQ0"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
                ("Defined", "Imprinted"),
                ("Optional", "True"),
                ("SubAbility", end),
            ],
        )?;
        if self.svar(check)? != "Imprinted$Valid Card.sharesNameWith Remembered" {
            return None;
        }
        let end = self.sub(end)?;
        let empty = end.get("ConditionCheckSVar")?;
        require_fields(
            end,
            &[
                ("DB", "StoreSVar"),
                ("SVar", taken),
                ("Type", "Number"),
                ("Expression", "1"),
                ("ConditionCheckSVar", empty),
                ("ConditionSVarCompare", "EQ0"),
            ],
        )?;
        if self.svar(empty)? != "Count$ValidLibrary Card.YouOwn" {
            return None;
        }
        let done = self.sub(done)?;
        let reset = done.get("SubAbility")?;
        require_fields(
            done,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
                ("SubAbility", reset),
            ],
        )?;
        require_fields(
            self.sub(reset)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", taken),
                ("Type", "Number"),
                ("Expression", "0"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileUntilDuplicate,
        })
    }

    // D-2507. One target and one X announcement for every repetition.
    pub(super) fn repeat_double_power(&mut self, first: &'a Record) -> Option<Mode> {
        let step = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("ValidTgts", "Creature"),
                ("RepeatSubAbility", step),
                ("MaxRepeat", "X"),
            ],
        )?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        require_fields(
            self.sub(step)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Targeted"),
                ("NumAtt", "Double"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::RepeatDoublePower,
        })
    }

    // D-1565. The bound must cover all the current candidates
    // on every pass and only cards exiled by this pass can return.
    pub(super) fn repeated_exile_return(&mut self, first: &'a Record) -> Option<Mode> {
        let times = first.get("MaxRepeat")?;
        let batch = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("MaxRepeat", times),
                ("RepeatSubAbility", batch),
            ],
        )?;
        let var = self
            .svar(times)?
            .strip_prefix("SVar$")?
            .strip_suffix("/Plus.1")?;
        if self.svar(var)? != "Count$xPaid" {
            return None;
        }
        let exile = self.sub(batch)?;
        let count = exile.get("ChangeNum")?;
        let back = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Creature.YouCtrl"),
                ("Hidden", "True"),
                ("ChangeNum", count),
                ("RememberChanged", "True"),
                ("SubAbility", back),
            ],
        )?;
        if self.svar(count)? != "Count$Valid Creature.YouCtrl" {
            return None;
        }
        let enter = self.sub(back)?;
        let clean = enter.get("SubAbility")?;
        require_fields(
            enter,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RepeatExileReturn,
        })
    }

    pub(super) fn repeat_reveal_loss(&mut self, first: &'a Record) -> Option<Mode> {
        let dig = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("RepeatSubAbility", dig),
                ("RepeatOptional", "True"),
            ],
        )?;
        let take = self.sub(dig)?;
        let hit = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("RememberChanged", "True"),
                ("SubAbility", hit),
            ],
        )?;
        let life = self.sub(hit)?;
        let amount = life.get("LifeAmount")?;
        let end = life.get("SubAbility")?;
        require_fields(
            life,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", amount),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        (self.svar(amount)? == "Remembered$CardManaCost").then_some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RepeatRevealLoss,
        })
    }

    /// D-115: Forge's `RepeatEach` over players (docs/forge/effects.md §34): the chain
    /// `RepeatSubAbility$` resolved once for each player, the player remembered. Compiled only
    /// where each instruction of that chain is done to or by the player of the repetition:
    /// then the card says "each player [does this], then [that]", and CR 608.2e–f make each
    /// instruction one action for all of them at once (choices in APNAP order) — the
    /// instruction for `RepeatPlayers$`, amounts about that player counted for each. Forge
    /// resolves each repetition whole before the next; the printed card doesn't (608.2e).
    /// The other loops and keys are named blockers.
    pub(super) fn repeat_each(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        // D-2314, CR 118.12, 608.2c. A repeat over the stack
        // describes one decision and aggregate payment per opponent.
        if !triggered
            && self.each.is_none()
            && self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && chain.effects.is_empty()
            && chain.targets.is_empty()
            && rd.rec.head() == Some(("SP", "RepeatEach"))
            && rd.rec.get("RepeatSpellAbilities").is_some()
        {
            let effect = (|| {
                rd.get("RepeatSpellAbilities")?;
                let link = rd.get("RepeatSubAbility")?;
                require_fields(
                    rd.rec,
                    &[
                        ("SP", "RepeatEach"),
                        (
                            "RepeatSpellAbilities",
                            "Spell.OppCtrl,Activated.OppCtrl,Triggered.OppCtrl",
                        ),
                        ("RepeatSubAbility", link),
                    ],
                )?;
                let counter = self.sub(link)?;
                let price = counter.get("UnlessCost")?;
                require_fields(
                    counter,
                    &[
                        ("DB", "Counter"),
                        ("Defined", "Remembered"),
                        ("UnlessCost", price),
                        ("UnlessPayer", "RememberedController"),
                    ],
                )?;
                let n = price.parse::<u32>().ok().filter(|n| *n > 0)?;
                Some(Effect::CounterUnlessEachPaid(n))
            })();
            if effect.is_none() {
                self.block("RepeatEach:unsupported stack payment group");
            }
            return effect;
        }
        // CR 101.4, 118.12. No player sacrifices until all have chosen.
        if triggered
            && self.each.is_none()
            && rd.rec.get("RepeatPlayers") == Some("Opponent")
            && let Some(name) = rd.rec.get("RepeatSubAbility")
            && self.records.iter().any(|(n, r)| {
                n == name
                    && r.head() == Some(("DB", "Token"))
                    && r.get("UnlessCost") == Some("Sac<1/Creature>")
            })
        {
            rd.get("RepeatPlayers");
            rd.get("RepeatSubAbility");
            let body = Rd::new(self.sub(name)?, "Token");
            let token = body.get("TokenScript")?;
            if body.get("UnlessCost") != Some("Sac<1/Creature>")
                || body.get("UnlessPayer") != Some("Player.IsRemembered")
            {
                self.block("RepeatEach:expected a creature payment from each opponent");
                return None;
            }
            body.finish(&mut self.blockers);
            self.ordinary_token(token);
            return Some(Effect::TokenUnlessSacrifice {
                token: token.into(),
            });
        }
        // D-2513. One non-targeted host, all legal controlled Equipment.
        if self.each.is_none()
            && !self.in_effect
            && self.permanent()
            && rd.rec.head() == Some(("AB", "RepeatEach"))
            && rd.rec.get("RepeatCards") == Some("Equipment.YouCtrl")
        {
            rd.get("RepeatCards");
            let name = rd.get("RepeatSubAbility")?;
            require_fields(
                self.sub(name)?,
                &[
                    ("DB", "Attach"),
                    ("Object", "Remembered"),
                    ("Defined", "Self"),
                ],
            )?;
            return Some(Effect::AttachAllControlledEquipment);
        }
        // D-1377. Each attachment can have a different host, but
        // all the moves are one action (CR 608.2f).
        if self.each.is_none()
            && matches!(
                rd.rec.get("RepeatCards"),
                Some("Aura.YouCtrl,Equipment.YouCtrl" | "Equipment.YouCtrl,Aura.YouCtrl")
            )
        {
            rd.get("RepeatCards");
            let Some(name) = rd.get("RepeatSubAbility") else {
                self.block("RepeatEach:no RepeatSubAbility");
                return None;
            };
            let rec = self.sub(name)?;
            let body = Rd::new(rec, "Attach");
            if rec.head() != Some(("DB", "Attach"))
                || body.get("Object") != Some("Remembered")
                || body.get("Choices") != Some("Creature.YouCtrl")
                || body.get("Optional") != Some("True")
            {
                self.block("RepeatEach:expected optional attachment to your creature");
                return None;
            }
            body.get("ChoiceTitle");
            body.finish(&mut self.blockers);
            return Some(Effect::ReassignAttachments);
        }
        // D-334. Bind both uses of Remembered to the same source. No
        // iterator state or intermediate damage can escape this one batch.
        if self.each.is_none()
            && rd.rec.get("RepeatCards") == Some("Creature")
            && rd.rec.get("DamageMap") == Some("True")
        {
            rd.get("RepeatCards");
            rd.get("DamageMap");
            let Some(name) = rd.get("RepeatSubAbility") else {
                self.block("RepeatEach:no RepeatSubAbility");
                return None;
            };
            let rec = self.sub(name)?;
            let body = Rd::new(rec, "DealDamage");
            let amount = body
                .get("NumDmg")
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|n| *n > 0);
            if rec.head() != Some(("DB", "DealDamage"))
                || body.get("Defined") != Some("RememberedController")
                || body.get("DamageSource") != Some("Remembered")
                || amount.is_none()
            {
                self.block("RepeatEach:expected fixed damage from each creature to its controller");
                return None;
            }
            body.finish(&mut self.blockers);
            return amount.map(Effect::EachCreatureDamagesController);
        }
        for key in [
            "RepeatCards",
            "DefinedCards",
            "RepeatTargeted",
            "RepeatTypesFrom",
            "RepeatSpellAbilities",
            "StartingWith",
            "NextTurnForEachPlayer",
            "RepeatOptionalForEachPlayer",
            "AmountFromVotes",
            "ChooseOrder",
            "UseImprinted",
            "ClearRemembered",
            "ClearRememberedBeforeLoop",
            "Optional",
        ] {
            if rd.rec.get(key).is_some() {
                self.block(format!("RepeatEach:{key}"));
                return None;
            }
        }
        if self.each.is_some() {
            self.block("RepeatEach:inside another");
            return None;
        }
        let players = match rd.get("RepeatPlayers") {
            Some("Player") => PlayerRef::Each,
            Some("Player.Opponent" | "Opponent") => PlayerRef::EachOpponent,
            Some(other) => {
                self.block(format!("RepeatEach:RepeatPlayers {other}"));
                return None;
            }
            None => {
                self.block("RepeatEach:no RepeatPlayers");
                return None;
            }
        };
        // Damage, zone changes and life lost in the repetitions "at once" (Forge's maps): each
        // instruction here is one event for all the players anyway.
        for key in ["DamageMap", "ChangeZoneTable"] {
            rd.get(key);
        }
        let Some(name) = rd.get("RepeatSubAbility") else {
            self.block("RepeatEach:no RepeatSubAbility");
            return None;
        };
        let first = self.sub(name)?;
        // D-1742. Both the library reference and the count bind to
        // the same seat. Compute each difference before moving any cards.
        if first.head() == Some(("DB", "Dig")) && first.get("ExileFaceDown").is_some() {
            let dig = Rd::new(first, "Dig");
            let keep = dig
                .get("DigNum")
                .and_then(|v| self.svar(v))
                .and_then(|v| v.strip_prefix("Count$ValidLibrary Card.RememberedPlayerCtrl/Minus."))
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|&n| n > 0);
            if !matches!(players, PlayerRef::Each | PlayerRef::EachOpponent)
                || dig.get("Defined") != Some("Player.IsRemembered")
                || dig.get("ChangeNum") != Some("All")
                || dig.get("DestinationZone") != Some("Exile")
                || dig.get("ExileFaceDown") != Some("True")
                || dig.get("NoReveal") != Some("True")
                || first.get("SubAbility").is_some()
                || keep.is_none()
            {
                self.block("RepeatEach:expected face-down library exile for each player");
                return None;
            }
            dig.finish(&mut self.blockers);
            return keep.map(|keep| Effect::ExileLibrariesFaceDown {
                opponents_only: players == PlayerRef::EachOpponent,
                keep,
            });
        }
        // D-1170. One simultaneous adjustment. Each creature
        // sees its own controller after earlier instructions.
        if first.head() == Some(("DB", "PumpAll"))
            && first.get("ValidCards") == Some("Creature.RememberedPlayerCtrl")
        {
            let signed = first.get("NumAtt")?;
            require_fields(
                first,
                &[
                    ("DB", "PumpAll"),
                    ("ValidCards", "Creature.RememberedPlayerCtrl"),
                    ("NumAtt", signed),
                    ("NumDef", signed),
                ],
            )?;
            let negative = signed.starts_with('-');
            let name = signed.strip_prefix(['+', '-'])?;
            let Some(kind) = self
                .svar(name)
                .and_then(|s| s.strip_prefix("PlayerCountRemembered$Counters."))
                .and_then(|s| player_counter_kind(Some(&s.to_ascii_uppercase())))
            else {
                self.block("RepeatEach:expected the remembered player's counter count");
                return None;
            };
            let affected = Selector {
                types: vec![CardType::Creature],
                controller: if players == PlayerRef::EachOpponent {
                    Who::Opponent
                } else {
                    Who::Any
                },
                ..Selector::default()
            };
            return Some(Effect::ApplyAll {
                affected,
                effects: vec![ContinuousEffect::ModifyByControllerCounters { kind, negative }],
                until_end_of_turn: true,
            });
        }
        // D-1815. One simultaneous discard, then a separate
        // owner-scoped count of qualifying discards for each seat.
        if first.head() == Some(("DB", "LoseLife"))
            && first.get("ConditionSVarCompare") == Some("EQ0")
            && let Some(test) = first.get("ConditionCheckSVar")
            && let Some(raw) = self.face.svars.get(test)
            && raw.starts_with("Remembered$Valid ")
            && raw.ends_with("RememberedPlayerOwn")
        {
            let life = first.get("LifeAmount")?;
            require_fields(
                first,
                &[
                    ("DB", "LoseLife"),
                    ("LifeAmount", life),
                    ("Defined", "Player.IsRemembered"),
                    ("ConditionCheckSVar", test),
                    ("ConditionSVarCompare", "EQ0"),
                ],
            )?;
            let discarded = matches!(chain.effects.as_slice(),[Effect::Note(action)]
            if match action.as_ref(){
                Effect::Discard{who,..}=>*who==players,
                Effect::EachPlayer(EachPlayerAction::Discard(_))=>players==PlayerRef::Each,
                _=>false,
            });
            let Some(loss) = life.parse::<u32>().ok().filter(|n| *n > 0) else {
                self.block("RepeatEach:expected fixed positive life loss");
                return None;
            };
            if !discarded || !self.memory {
                self.block("RepeatEach:expected remembered discard by the same players");
                return None;
            }
            let filter = self.svar(test)?.strip_prefix("Remembered$Valid ")?;
            let mut card = Selector {
                owner: Who::You,
                ..Selector::default()
            };
            if filter == "Card.nonLand+RememberedPlayerOwn" {
                card.not_types.push(CardType::Land);
            } else if let Some(kind) = filter
                .strip_suffix(".RememberedPlayerOwn")
                .and_then(card_type)
            {
                card.types.push(kind);
            } else {
                self.block("RepeatEach:unsupported discarded card test");
                return None;
            }
            return Some(Effect::LoseLife {
                who: players,
                amount: Amount::IfAtLeast {
                    test: Box::new(Amount::PerPlayer(Box::new(Amount::Noted(vec![card])))),
                    at_least: 1,
                    then: 0,
                    otherwise: loss,
                },
            });
        }
        // D-1093. Both numbers are fixed when this instruction
        // resolves. Every opponent sees the same branch.
        if players == PlayerRef::EachOpponent
            && first.head() == Some(("DB", "LoseLife"))
            && first.get("UnlessPayer") == Some("Player.IsRemembered")
            && let Some(cost) = first.get("UnlessCost")
            && let Some(n) = cost
                .strip_prefix("Discard<")
                .and_then(|s| s.strip_suffix("/Card>"))
        {
            let amount = first.get("LifeAmount")?;
            require_fields(
                first,
                &[
                    ("DB", "LoseLife"),
                    ("Defined", "Player.IsRemembered"),
                    ("LifeAmount", amount),
                    ("UnlessCost", cost),
                    ("UnlessPayer", "Player.IsRemembered"),
                ],
            )?;
            let values = |a: Amount| match a {
                Amount::Fixed(n) if n > 0 => Some((n, n)),
                Amount::IfAtLeast {
                    test,
                    at_least: 1,
                    then,
                    otherwise,
                } if *test == Amount::Monarch(Who::You) && then > 0 && otherwise > 0 => {
                    Some((then, otherwise))
                }
                _ => None,
            };
            let mut pair = |key: &str| {
                let a = key
                    .parse::<u32>()
                    .ok()
                    .map(Amount::Fixed)
                    .or_else(|| self.expr(key))?;
                values(a).or_else(|| {
                    self.block(
                        "RepeatEach:expected positive discard and loss with one monarch condition",
                    );
                    None
                })
            };
            let (high_cards, cards) = pair(n)?;
            let (high_life, life) = pair(amount)?;
            let normal = Effect::OpponentsDiscardOrLose { cards, life };
            return Some(if (high_cards, high_life) == (cards, life) {
                normal
            } else {
                Effect::IfElse {
                    test: monarch_condition(Who::You),
                    then: Box::new(Effect::OpponentsDiscardOrLose {
                        cards: high_cards,
                        life: high_life,
                    }),
                    otherwise: Box::new(normal),
                }
            });
        }
        // CR 508.4. The remembered player specifies the defender,
        // not the creator. A single creation batch keeps every
        // token tied to its intended opponent through replacement.
        if matches!(
            first.get("TokenAttacking"),
            Some(
                "RememberedPlayer & Valid Planeswalker.ControlledBy Remembered"
                    | "Remembered"
                    | "RememberedPlayer"
            )
        ) {
            let direct = matches!(
                first.get("TokenAttacking"),
                Some("Remembered" | "RememberedPlayer")
            );
            let body = Rd::new(first, "Token");
            body.get("TokenAttacking");
            let count = body
                .get("TokenAmount")
                .unwrap_or("1")
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0);
            let (Some(count), Some(token)) = (count, body.get("TokenScript")) else {
                self.block("RepeatEach:attacking token or count");
                return None;
            };
            if first.head() != Some(("DB", "Token"))
                || players != PlayerRef::EachOpponent
                || rd.rec.get("ChangeZoneTable") != Some("True")
                || rd.rec.get("DamageMap").is_some()
                || !(body.get("TokenOwner") == Some("You")
                    || (direct && first.get("TokenOwner").is_none()))
                || !matches!(body.get("TokenTapped"), None | Some("True"))
            {
                self.block("RepeatEach:attacking token instructions");
                return None;
            }
            body.finish(&mut self.blockers);
            self.ordinary_token(token);
            return Some(Effect::CreateAttackersPerOpponent {
                token: token.into(),
                count,
                tapped: first.get("TokenTapped").is_some(),
                assignment: if direct {
                    card_model::AttackAssignment::OpponentsOnly
                } else {
                    card_model::AttackAssignment::OpponentsOrWalkers
                },
            });
        }
        // The body's own memory (D-069), forgotten at its end in each repetition.
        let (local, writes) = self.local_memory(first);
        if writes && (!local || self.memory || chain.noted_at.is_some()) {
            self.block("RepeatEach:remembers in the body and outside it");
            return None;
        }
        let state = |chain: &Chain| {
            (
                chain.targets.len(),
                chain.target_moved,
                chain.x.is_some(),
                chain.countered,
                chain.groups.len(),
            )
        };
        let before = state(chain);
        let noted_before = chain.noted_at;
        let saved = std::mem::take(&mut chain.effects);
        let was = (self.each, self.each_memory, self.memory);
        self.each = Some(players);
        self.each_memory = writes;
        self.memory |= writes;
        let mut next = Some(first);
        let (mut ok, mut steps) = (true, 0);
        while let Some(rec) = next {
            steps += 1;
            if steps > 32 {
                self.block("chain:too-long");
                ok = false;
                break;
            }
            let from = chain.effects.len();
            match self.effect(rec, chain, triggered, "DB", false, false) {
                Some(Effect::Seq(v)) if v.is_empty() => {}
                Some(e) => chain.effects.push(e),
                None => ok = false,
            }
            // Check the exact instruction that bound the remembered
            // player. A plain "opponent" would repeat for every seat.
            let recipients = if players == PlayerRef::Each
                && rec.head() == Some(("DB", "DealDamage"))
                && rec.get("Defined") == Some("Player.Opponent+IsRemembered")
            {
                PlayerRef::EachOpponent
            } else {
                players
            };
            for e in chain.effects.iter().skip(from) {
                if !for_players(e, recipients) {
                    self.block("RepeatEach:an instruction not for that player");
                    ok = false;
                }
            }
            next = match Self::continuation(rec) {
                None => None,
                Some(name) => {
                    let r = self.sub(name);
                    ok &= r.is_some();
                    r
                }
            };
        }
        (self.each, self.each_memory, self.memory) = was;
        let effects = std::mem::replace(&mut chain.effects, saved);
        if writes {
            // Nothing after the repetitions can see what they remembered (Forge forgets it
            // in each).
            chain.noted_at = noted_before;
        }
        if !ok {
            return None;
        }
        if state(chain) != before {
            self.block("RepeatEach:a body that targets or sets X");
            return None;
        }
        if effects.is_empty() {
            self.block("RepeatEach:an empty body");
            return None;
        }
        // What the body remembered is each player's own: read only as that player's count.
        if writes {
            for e in &effects {
                let rules = crate::rules::Rules::of(e);
                let individual = rules.count(
                    |v| matches!(v, Amount::PerPlayer(inner) if matches!(**inner,Amount::Noted(_))),
                );
                if rules.noted_references() != individual
                    || rules.has(|s: &card_model::Selector| s.noted.is_some())
                {
                    self.block("RepeatEach:what the body remembered, read for all players");
                    return None;
                }
            }
        }
        for e in &effects {
            if crate::validation::targets::per_player_misplaced(e) {
                self.block("RepeatEach:an amount about that player in this instruction");
                return None;
            }
        }
        let mut effects = effects;
        Some(if effects.len() == 1 {
            effects.remove(0)
        } else {
            Effect::Seq(effects)
        })
    }
}
