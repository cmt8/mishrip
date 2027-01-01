//! Translate replacement events and the effects they substitute.
//! Damage, draws, counters and zone changes share the same reader and
//! report unsupported fields through the enclosing translation.

use super::{
    Rd, Record, Tx, card_type, color, counter_recipient, negate, player_counter_kind,
    require_fields, shape,
};
use card_model::{
    AbilityDef, AffectZone, Amount, AsEnters, BasicLandType, Body, Calc, CardType, ChoiceOf, Cmp,
    Condition, CounterKind, DamageBy, DamageTo, Effect, Keyword, ManaType, Mode, ObjFilter,
    OfChosen, PlayerRef, PlayerRule, ReplaceWith, Replaces, Selector, TargetFilter, TargetRef,
    Trigger, Who,
};

impl<'a> Tx<'a> {
    /// D-809. CR 120.4c. Both thresholds and the amount
    /// expression must refer to exactly the same minimum life.
    fn damage_life_limit(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        let player = rec.get("ValidPlayer")?;
        let floor = player
            .strip_prefix("You.lifeGE")?
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0 && i32::try_from(n).is_ok())?;
        let threshold = format!("LT{floor}");
        let change = rec.get("ReplaceWith")?;
        let mut fields = vec![
            ("Event", "LifeReduced"),
            ("ValidPlayer", player),
            ("IsDamage", "True"),
            ("Result", threshold.as_str()),
            ("ReplaceWith", change),
        ];
        let needs_creature = rec.get("IsPresent").is_some();
        if needs_creature {
            fields.push(("IsPresent", "Creature.YouCtrl"));
        }
        if self.granting == 0 {
            if !self.permanent() {
                return None;
            }
            fields.push(("ActiveZones", "Battlefield"));
        }
        require_fields(rec, &fields)?;
        let replace = self.sub(change)?;
        let value = replace.get("VarValue")?;
        require_fields(
            replace,
            &[
                ("DB", "ReplaceEffect"),
                ("VarName", "Amount"),
                ("VarValue", value),
            ],
        )?;
        let difference = self
            .svar(value)?
            .strip_prefix("ReplaceCount$Amount/LimitMax.")?;
        if self.svar(difference)? != format!("Count$YourLifeTotal/Minus.{floor}") {
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: Replaces::DamageLifeLoss { needs_creature },
            with: ReplaceWith::LifeFloor(floor),
        })
    }

    fn replace_game_loss(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let next = rec.get("ReplaceWith")?;
        require_fields(
            rec,
            &[
                ("Event", "GameLoss"),
                ("ActiveZones", "Battlefield"),
                ("ValidPlayer", "You"),
                ("ReplaceWith", next),
            ],
        )?;
        let exile = self.sub(next)?;
        let next = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
                ("SubAbility", next),
            ],
        )?;
        let set = self.sub(next)?;
        let amount = set.get("LifeAmount")?;
        require_fields(
            set,
            &[
                ("DB", "SetLife"),
                ("Defined", "You"),
                ("LifeAmount", amount),
            ],
        )?;
        let total = match amount.parse::<u32>() {
            Ok(n) => Some(n),
            Err(_) if self.svar(amount)? == "Count$YourStartingLife" => None,
            Err(_) => return None,
        };
        Some(AbilityDef::Replacement {
            replaces: Replaces::YourGameLoss,
            with: ReplaceWith::ExileAndSetLife(total),
        })
    }

    pub(super) fn replacement(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        // CR 702.188. Consume the cast condition and its payment
        // reference together. Other returns do not provide this value.
        if rec.get("Event") == Some("Moved")
            && rec.get("ValidCard") == Some("Card.Self+webSlinged+wasCast")
        {
            if self.granting != 0
                || self.in_effect
                || self.in_delayed
                || !self
                    .face
                    .keywords
                    .iter()
                    .any(|k| k.starts_with("Web-slinging:"))
            {
                return None;
            }
            let add = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "Moved"),
                    ("ValidCard", "Card.Self+webSlinged+wasCast"),
                    ("Destination", "Battlefield"),
                    ("ReplacementResult", "Updated"),
                    ("ReplaceWith", add),
                ],
            )?;
            let add = self.sub(add)?;
            let n = add.get("CounterNum")?;
            require_fields(
                add,
                &[
                    ("DB", "PutCounter"),
                    ("ETB", "True"),
                    ("Defined", "Self"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", n),
                ],
            )?;
            if self.svar(n)? != "CastSA>Returned$CardManaCost" {
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersWithReturnedManaValue,
            });
        }

        // CR 702.85b. A permission within the cascade instruction.
        // The exiled group stays public and the spell offer still follows.
        if rec.get("Event") == Some("Cascade") {
            if !self.permanent()
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.oracle_says("as you cascade")
                || !self.oracle_says("you may put a land card")
            {
                return None;
            }
            let name = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "Cascade"),
                    ("ValidPlayer", "You"),
                    ("ActiveZones", "Battlefield"),
                    ("ReplaceWith", name),
                    ("ReplacementResult", "Updated"),
                ],
            )?;
            require_fields(
                self.sub(name)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Hidden", "True"),
                    ("Origin", "Exile"),
                    ("ChooseFromDefined", "ReplacedCards.Land"),
                    ("ChangeNum", "1"),
                    ("Destination", "Battlefield"),
                    ("Tapped", "True"),
                ],
            )?;
            return Some(AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::CascadeLand,
                only_if: None,
            });
        }
        if rec.get("Event") == Some("Attached") {
            // CR 701.3. A choice as we attach, without replacing the event.
            if !self.equipment || self.in_effect || self.in_delayed || self.granting != 0 {
                return None;
            }
            let choose = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "Attached"),
                    ("ValidCard", "Card.Self"),
                    ("ValidTarget", "Creature"),
                    ("ReplaceWith", choose),
                    ("ActiveZones", "Battlefield"),
                ],
            )?;
            let name = self.sub(choose)?;
            let sub = name.get("SubAbility")?;
            require_fields(
                name,
                &[
                    ("DB", "NameCard"),
                    ("Defined", "You"),
                    ("ValidCards", "Creature"),
                    ("SubAbility", sub),
                ],
            )?;
            require_fields(
                self.sub(sub)?,
                &[
                    ("DB", "ChooseType"),
                    ("Defined", "You"),
                    ("Type", "Creature"),
                ],
            )?;
            return Some(AbilityDef::ChooseAsAttached);
        }
        // CR 614.17. A prohibition, independent of any
        // ability-removal effect this Aura may also have.
        if !self.in_effect
            && self.granting == 0
            && self.enchant == Some("Creature")
            && require_fields(
                rec,
                &[
                    ("Event", "TurnFaceUp"),
                    ("ValidCard", "Card.EnchantedBy+faceDown"),
                    ("Layer", "CantHappen"),
                    ("ActiveZones", "Battlefield"),
                ],
            )
            .is_some()
        {
            return Some(AbilityDef::CantTurnEnchantedFaceUp);
        }
        // D-1154. CR 708.11. This is an as-turned-up replacement,
        // independent of how the permanent entered the battlefield.
        if rec.get("Event") == Some("TurnFaceUp") {
            let result = (|| {
                if self.in_effect || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let change = rec.get("ReplaceWith")?;
                let mut fields = vec![
                    ("Event", "TurnFaceUp"),
                    ("ValidCard", "Card.Self"),
                    ("ActiveZones", "Battlefield"),
                    ("ReplaceWith", change),
                ];
                if rec.get("Secondary").is_some() {
                    fields.push(("Secondary", "True"));
                }
                if rec.get("Optional") == Some("True")
                    && rec.get("ReplacementResult") == Some("Updated")
                {
                    fields.extend([("Optional", "True"), ("ReplacementResult", "Updated")]);
                    require_fields(rec, &fields)?;
                    let copy = self.sub(change)?;
                    return self.copy_until_turned_down(copy, Replaces::ThisTurnsFaceUp);
                }
                require_fields(rec, &fields)?;
                let put = self.sub(change)?;
                if put.get("DB") == Some("Attach") && self.enchant == Some("Creature") {
                    let mut fields = vec![
                        ("DB", "Attach"),
                        ("Choices", "Creature"),
                        ("Object", "Self"),
                        ("Optional", "True"),
                    ];
                    if let Some(title) = put.get("ChoiceTitle") {
                        fields.push(("ChoiceTitle", title));
                    }
                    require_fields(put, &fields)?;
                    return Some(AbilityDef::Replacement {
                        replaces: Replaces::ThisTurnsFaceUp,
                        with: ReplaceWith::MayAttachOnTurnUp,
                    });
                }
                let n = put.get("CounterNum")?;
                require_fields(
                    put,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "Self"),
                        ("CounterType", "P1P1"),
                        ("CounterNum", n),
                    ],
                )?;
                let amount = if let Ok(count @ 1..) = n.parse::<u32>() {
                    Amount::Fixed(count)
                } else {
                    let filter = self.svar(n)?.strip_prefix("Count$Valid ")?;
                    let sel = self.permanent_selector(filter)?;
                    if !sel.simple_branch() {
                        return None;
                    }
                    Amount::Count(sel)
                };
                Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisTurnsFaceUp,
                    with: ReplaceWith::TurnUpCounters(amount),
                })
            })();
            if result.is_none() {
                self.block("repl:turn-up counters");
            }
            return result;
        }
        // D-1150. Count and ignore are paired on a single batch.
        if rec.get("Event") == Some("RollDice") {
            let result = (|| {
                if self.in_effect || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let change = rec.get("ReplaceWith")?;
                require_fields(
                    rec,
                    &[
                        ("Event", "RollDice"),
                        ("ActiveZones", "Battlefield"),
                        ("ValidPlayer", "You"),
                        ("ReplaceWith", change),
                    ],
                )?;
                let more = self.sub(change)?;
                let ignore = more.get("SubAbility")?;
                require_fields(
                    more,
                    &[
                        ("DB", "ReplaceEffect"),
                        ("VarName", "Number"),
                        ("VarValue", "ReplaceCount$Number/Plus.1"),
                        ("SubAbility", ignore),
                    ],
                )?;
                require_fields(
                    self.sub(ignore)?,
                    &[
                        ("DB", "ReplaceEffect"),
                        ("VarName", "Ignore"),
                        ("VarValue", "ReplaceCount$Ignore/Plus.1"),
                    ],
                )?;
                Some(AbilityDef::Replacement {
                    replaces: Replaces::RollDice,
                    with: ReplaceWith::ExtraDie,
                })
            })();
            if result.is_none() {
                self.block("repl:extra die and ignore lowest");
            }
            return result;
        }
        // CR 614.1a. A granted ability can be lost before the
        // permanent leaves. This isn't a lasting replacement.
        if !self.in_effect
            && rec.get("Event") == Some("Moved")
            && rec.get("Origin") == Some("Battlefield")
            && rec.get("Destination").is_none()
            && rec.get("ValidCard") == Some("Card.Self")
            && let Some(change) = rec.get("ReplaceWith")
            && require_fields(
                rec,
                &[
                    ("Event", "Moved"),
                    ("ActiveZones", "Battlefield"),
                    ("Origin", "Battlefield"),
                    ("ValidCard", "Card.Self"),
                    ("ReplaceWith", change),
                ],
            )
            .is_some()
            && let Some(next) = self.sub(change)
            && require_fields(
                next,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("Defined", "ReplacedCard"),
                ],
            )
            .is_some()
        {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisLeaves,
                with: ReplaceWith::Exile,
            });
        }
        // D-1223. The replacement changes only the destination
        // of a discard caused by an effect. No reveal or shuffle.
        if rec.get("Event") == Some("Moved") && rec.get("Discard").is_some() {
            let result = (|| {
                if self.in_effect || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let change = rec.get("ReplaceWith")?;
                require_fields(
                    rec,
                    &[
                        ("Event", "Moved"),
                        ("ActiveZones", "Battlefield"),
                        ("ValidCard", "Card.YouCtrl"),
                        ("Discard", "True"),
                        ("EffectOnly", "True"),
                        ("Optional", "True"),
                        ("ReplaceWith", change),
                    ],
                )?;
                let to = self.sub(change)?;
                require_fields(
                    to,
                    &[
                        ("DB", "ChangeZone"),
                        ("Hidden", "True"),
                        ("Origin", "All"),
                        ("Destination", "Library"),
                        ("NoShuffle", "True"),
                        ("Defined", "ReplacedCard"),
                    ],
                )?;
                Some(AbilityDef::Replacement {
                    replaces: Replaces::EffectDiscard,
                    with: ReplaceWith::OptionalLibraryTop,
                })
            })();
            if result.is_none() {
                self.block("repl:unsupported discard destination");
            }
            return result;
        }
        // D-1146. An unconditional conversion of the mana the
        // replacement's controller would lose, preserving its riders.
        if rec.get("Event") == Some("LoseMana") {
            let result = (|| {
                if self.in_effect || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let change = rec.get("ReplaceWith")?;
                require_fields(
                    rec,
                    &[
                        ("Event", "LoseMana"),
                        ("ValidPlayer", "You"),
                        ("ActiveZones", "Battlefield"),
                        ("ReplacementResult", "Replaced"),
                        ("ReplaceWith", change),
                    ],
                )?;
                let convert = self.sub(change)?;
                let kind = convert.get("ReplaceType")?;
                require_fields(convert, &[("DB", "ReplaceMana"), ("ReplaceType", kind)])?;
                let mana = if kind == "C" {
                    ManaType::Colorless
                } else {
                    ManaType::from_color(color(kind)?)
                };
                Some(AbilityDef::Replacement {
                    replaces: Replaces::LoseMana,
                    with: ReplaceWith::ConvertMana(mana),
                })
            })();
            if result.is_none() {
                self.block("repl:unspent mana conversion");
            }
            return result;
        }
        if rec.get("Event") == Some("RemoveCounter") && rec.get("Layer") == Some("CantHappen") {
            if self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("ValidCard")?;
            let who = match affected {
                "Permanent" => Who::Any,
                "Permanent.YouCtrl" => Who::You,
                "Permanent.OppCtrl" => Who::Opponent,
                _ => return None,
            };
            require_fields(
                rec,
                &[
                    ("Event", "RemoveCounter"),
                    ("Layer", "CantHappen"),
                    ("ActiveZones", "Battlefield"),
                    ("ValidCard", affected),
                    ("ValidCounterType", "STUN"),
                ],
            )?;
            return Some(AbilityDef::CantRemoveStunCounters(who));
        }
        if rec.get("Event") == Some("GameLoss") && rec.get("ReplaceWith").is_some() {
            let result = self.replace_game_loss(rec);
            if result.is_none() {
                self.block("repl:unsupported game loss replacement");
            }
            return result;
        }
        if rec.get("Event") == Some("LifeReduced") && rec.get("IsDamage").is_some() {
            if !self.in_effect
                && self.granting == 0
                && self.permanent()
                && require_fields(
                    rec,
                    &[
                        ("Event", "LifeReduced"),
                        ("ValidPlayer", "You"),
                        ("IsDamage", "True"),
                        ("Monarch", "True"),
                        ("Layer", "CantHappen"),
                        ("ActiveZones", "Battlefield"),
                    ],
                )
                .is_some()
            {
                return Some(AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: PlayerRule::DamageCausesNoLifeLoss,
                    only_if: Some(super::monarch_condition(Who::You)),
                });
            }
            let limit = self.damage_life_limit(rec);
            if limit.is_none() {
                self.block("repl:unsupported damage-related life limit");
            }
            return limit;
        }
        // D-807. CR 101.2 and 614.17. CantHappen is a prohibition
        // checked before any replacement can change a loss.
        if let Some(event @ ("GameLoss" | "GameWin")) = rec.get("Event")
            && rec.get("Layer") == Some("CantHappen")
        {
            let who = match rec.get("ValidPlayer")? {
                "You" => Who::You,
                "Opponent" => Who::Opponent,
                "Player" => Who::Any,
                _ => return None,
            };
            let mut fields = vec![
                ("Event", event),
                ("Layer", "CantHappen"),
                ("ValidPlayer", rec.get("ValidPlayer")?),
            ];
            if self.granting == 0 {
                if !self.permanent() {
                    return None;
                }
                fields.push(("ActiveZones", "Battlefield"));
            }
            if rec.get("Secondary").is_some() {
                fields.push(("Secondary", "True"));
            }
            let rule = if event == "GameLoss" {
                let life_only = rec.get("ValidLoseReason").is_some();
                if life_only {
                    fields.push(("ValidLoseReason", "LifeReachedZero"));
                }
                PlayerRule::CantLoseGame { life_only }
            } else {
                PlayerRule::CantWinGame
            };
            let only_if = if self.equipment
                && self.granting == 0
                && who == Who::You
                && rule == (PlayerRule::CantLoseGame { life_only: true })
                && rec.get("IsPresent").is_some()
            {
                fields.push(("IsPresent", "Card.Self+AttachedTo Creature"));
                Some(Condition::attached_to_creature())
            } else {
                None
            };
            require_fields(rec, &fields)?;
            return Some(AbilityDef::PlayerRule { who, rule, only_if });
        }
        if rec.get("Event") == Some("CopySpell") {
            if self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let next = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "CopySpell"),
                    ("ActiveZones", "Battlefield"),
                    ("ValidPlayer", "You"),
                    ("ValidSpell", "Spell"),
                    ("ReplaceWith", next),
                ],
            )?;
            let add = self.sub(next)?;
            let value = add.get("VarValue")?;
            require_fields(
                add,
                &[
                    ("DB", "ReplaceEffect"),
                    ("VarName", "Amount"),
                    ("VarValue", value),
                ],
            )?;
            return (self.svar(value)? == "ReplaceCount$Amount/Plus.1")
                .then_some(AbilityDef::AdditionalSpellCopy);
        }
        // D-2470. The new instruction is ordinary connive,
        // including when the original instruction was connive N.
        if rec.get("Event") == Some("Connive") {
            let result = (|| {
                if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let next = rec.get("ReplaceWith")?;
                require_fields(
                    rec,
                    &[
                        ("Event", "Connive"),
                        ("ActiveZones", "Battlefield"),
                        ("ValidCard", "Creature.YouCtrl"),
                        ("ReplaceWith", next),
                    ],
                )?;
                let draw = self.sub(next)?;
                let connive = draw.get("SubAbility")?;
                require_fields(draw, &[("DB", "Draw"), ("SubAbility", connive)])?;
                require_fields(
                    self.sub(connive)?,
                    &[("DB", "Connive"), ("Defined", "ReplacedCard")],
                )?;
                Some(AbilityDef::DrawBeforeConnive)
            })();
            if result.is_none() {
                self.block("repl:Connive needs a draw then the same creature's ordinary connive");
            }
            return result;
        }
        // D-2305. An exploration replaced with two distinct explorations.
        if rec.get("Event") == Some("Explore") {
            let result = (|| {
                if self.in_effect || self.granting != 0 || !self.permanent() {
                    return None;
                }
                let next = rec.get("ReplaceWith")?;
                require_fields(
                    rec,
                    &[
                        ("Event", "Explore"),
                        ("ActiveZones", "Battlefield"),
                        ("ValidExplorer", "Creature.YouCtrl"),
                        ("ReplaceWith", next),
                    ],
                )?;
                require_fields(
                    self.sub(next)?,
                    &[("DB", "Explore"), ("Defined", "ReplacedCard"), ("Num", "2")],
                )?;
                Some(AbilityDef::DoubleExplore)
            })();
            if result.is_none() {
                self.block("repl:Explore scope or number");
            }
            return result;
        }
        if rec.get("Event") == Some("Transform") {
            if self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let next = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "Transform"),
                    ("ValidCard", "Card.Self"),
                    ("ReplaceWith", next),
                ],
            )?;
            let effect = self.sub(next)?;
            if require_fields(
                effect,
                &[
                    ("DB", "ChoosePlayer"),
                    ("Defined", "You"),
                    ("Choices", "Player.Opponent"),
                ],
            )
            .is_some()
            {
                return Some(AbilityDef::AsTransformsChooseOpponent);
            }
            let rd = Rd::new(effect, "as transforms");
            if effect.head() != Some(("DB", "Effect"))
                || !rd.get("Name").is_some_and(|n| n.starts_with("Emblem"))
            {
                self.block("transform:expected an emblem");
                return None;
            }
            let Effect::Emblem { abilities } = self.emblem(&rd)? else {
                return None;
            };
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::AsTransformsEmblem { abilities });
        }
        // D-481. Resolve the find before the search's ordinary destination,
        // including cards found in other zones of the very same search.
        if rec.get("FoundSearchingLibrary").is_some() {
            if self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let replace = rec.get("ReplaceWith")?;
            require_fields(
                rec,
                &[
                    ("Event", "Moved"),
                    ("ValidCard", "Card.OppOwn"),
                    ("FoundSearchingLibrary", "True"),
                    ("Origin", "Library"),
                    ("ReplaceWith", replace),
                    ("ActiveZones", "Battlefield"),
                ],
            )?;
            let exile = self.sub(replace)?;
            let grant = exile.get("SubAbility")?;
            require_fields(
                exile,
                &[
                    ("DB", "ChangeZone"),
                    ("Hidden", "True"),
                    ("Origin", "All"),
                    ("Destination", "Exile"),
                    ("Defined", "ReplacedCard"),
                    ("SubAbility", grant),
                ],
            )?;
            let effect = self.sub(grant)?;
            let permission = effect.get("StaticAbilities")?;
            require_fields(
                effect,
                &[
                    ("DB", "Effect"),
                    ("Duration", "Permanent"),
                    ("StaticAbilities", permission),
                    ("RememberObjects", "ReplacedCard"),
                    ("ForgetOnMoved", "Exile"),
                ],
            )?;
            require_fields(
                self.sub(permission)?,
                &[
                    ("Mode", "Continuous"),
                    ("MayPlay", "True"),
                    ("Affected", "Card.IsRemembered"),
                    ("AffectedZone", "Exile"),
                    ("MayPlayIgnoreColor", "True"),
                ],
            )?;
            return Some(AbilityDef::PlayerRule {
                who: Who::Opponent,
                rule: card_model::PlayerRule::ExileFound,
                only_if: None,
            });
        }
        // D-2509. Keep incoming damage intact and remove only the
        // previous marks. This is not a prevention shield.
        if !self.in_effect
            && self.granting == 0
            && self.permanent()
            && rec.get("Event") == Some("DamageDone")
            && let Some(link) = rec.get("ReplaceWith")
            && require_fields(
                rec,
                &[
                    ("Event", "DamageDone"),
                    ("ActiveZones", "Battlefield"),
                    ("ValidTarget", "Card.Self"),
                    ("ReplaceWith", link),
                    ("ReplacementResult", "Updated"),
                ],
            )
            .is_some()
            && let Some(heal) = self.sub(link)
            && require_fields(heal, &[("DB", "HealDamage"), ("Defined", "ReplacedTarget")])
                .is_some()
        {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::Damage {
                    by: None,
                    by_zone: None,
                    unblocked: false,
                    untapped: false,
                    to: DamageTo::Permanent(ObjFilter::This),
                    combat: None,
                    your_turn: None,
                    delirium: false,
                },
                with: ReplaceWith::HealOtherDamage,
            });
        }
        let event = rec.get("Event").unwrap_or("?");
        let rd = Rd::new(rec, format!("repl {event}"));
        if event == "Mill" {
            let result = (|| {
                if self.in_effect
                    || !self.permanent()
                    || rd.get("ActiveZones") != Some("Battlefield")
                    || rd.get("ValidPlayer") != Some("Player.Opponent")
                {
                    return None;
                }
                let with = self.sub(rd.get("ReplaceWith")?)?;
                let value = with.get("VarValue")?;
                require_fields(
                    with,
                    &[
                        ("DB", "ReplaceEffect"),
                        ("VarName", "Number"),
                        ("VarValue", value),
                    ],
                )?;
                let calc = self.replace_count(value, "Number")?;
                if !matches!(calc, Calc::Plus(1..) | Calc::Times(2..)) {
                    return None;
                }
                Some(AbilityDef::Replacement {
                    replaces: Replaces::OpponentMills,
                    with: ReplaceWith::Scale(calc),
                })
            })();
            if result.is_none() {
                self.block("repl:Mill requires increasing the number an opponent mills");
            }
            rd.finish(&mut self.blockers);
            return result;
        }
        if event == "Proliferate" {
            let result = (|| {
                if self.in_effect
                    || !self.permanent()
                    || rd.get("ActiveZones") != Some("Battlefield")
                    || rd.get("ValidPlayer") != Some("You")
                {
                    return None;
                }
                require_fields(
                    self.sub(rd.get("ReplaceWith")?)?,
                    &[
                        ("DB", "ReplaceEffect"),
                        ("VarName", "Num"),
                        ("VarValue", "ReplaceCount$Num/Twice"),
                    ],
                )?;
                Some(AbilityDef::Replacement {
                    replaces: Replaces::Proliferate,
                    with: ReplaceWith::Twice,
                })
            })();
            if result.is_none() {
                self.block("repl:Proliferate requires doubling your proliferations");
            }
            rd.finish(&mut self.blockers);
            return result;
        }
        if event == "ProduceMana" && rd.rec.get("ManaAmount").is_some() {
            // CR 106.12b, 616.1. The threshold tests the whole
            // production event as modified so far.
            let result = (|| {
                if self.in_effect
                    || !self.permanent()
                    || rd.get("ActiveZones") != Some("Battlefield")
                    || rd.get("ValidCard") != Some("Land")
                    || rd.get("ManaAmount") != Some("GE2")
                {
                    return None;
                }
                let with = Rd::new(self.sub(rd.get("ReplaceWith")?)?, "ReplaceMana");
                if with.rec.head() != Some(("DB", "ReplaceMana"))
                    || with.get("ReplaceMana") != Some("C")
                {
                    return None;
                }
                with.finish(&mut self.blockers);
                Some(AbilityDef::Replacement {
                    replaces: Replaces::LandProducesMultiple,
                    with: ReplaceWith::OneColorless,
                })
            })();
            if result.is_none() {
                self.block("repl:expected replacement of multi-mana land taps with one colorless");
            }
            rd.finish(&mut self.blockers);
            return result;
        }
        if event == "ProduceMana" {
            // CR 106.12b. Replace the whole batch a tapped
            // permanent produces. No type, actor or amount filters.
            let multiplier = (|| {
                if self.in_effect
                    || !self.permanent()
                    || rd.get("ActiveZones") != Some("Battlefield")
                    || rd.get("ValidActivator") != Some("You")
                {
                    return None;
                }
                let basic_land_only = match rd.get("ValidCard")? {
                    "Permanent" => false,
                    "Land.Basic" => true,
                    _ => return None,
                };
                let with = Rd::new(self.sub(rd.get("ReplaceWith")?)?, "ReplaceMana");
                if with.rec.head() != Some(("DB", "ReplaceMana")) {
                    return None;
                }
                let n = match with.get("ReplaceAmount")? {
                    "2" => 2,
                    "3" => 3,
                    _ => return None,
                };
                with.finish(&mut self.blockers);
                Some(AbilityDef::Replacement {
                    replaces: Replaces::ProduceMana { basic_land_only },
                    with: ReplaceWith::Scale(card_model::Calc::Times(n)),
                })
            })();
            if multiplier.is_none() {
                self.block("repl:ProduceMana requires an unconditional multiplier for your taps");
            }
            rd.finish(&mut self.blockers);
            return multiplier;
        }
        if event == "DrawCards" {
            // CR 121.2a. This modifies the instruction before any single draw.
            let out = (|| {
                if self.in_effect
                    || !self.permanent()
                    || rd.get("ActiveZones") != Some("Battlefield")
                {
                    return None;
                }
                let next = self.sub(rd.get("ReplaceWith")?)?;
                if rd.rec.get("ValidPlayer") == Some("You") {
                    rd.get("ValidPlayer");
                    if self.svar(rd.get("CheckSVar")?)? != "Count$ValidHand Card.YouOwn" {
                        return None;
                    }
                    let limit = rd
                        .get("SVarCompare")?
                        .strip_prefix("LE")?
                        .parse::<u32>()
                        .ok()?;
                    require_fields(
                        next,
                        &[("DB", "Draw"), ("NumCards", "ReplaceCount$Number/Plus.1")],
                    )?;
                    return Some(AbilityDef::Replacement {
                        replaces: Replaces::DrawWithSmallHand(limit),
                        with: ReplaceWith::DrawOneMore,
                    });
                }
                if !matches!(rd.get("ValidPlayer"), Some("Opponent" | "Player.Opponent"))
                    || rd.get("Number") != Some("GE2")
                {
                    return None;
                }
                require_fields(next, &[("DB", "Draw"), ("Defined", "You & ReplacedPlayer")])?;
                Some(AbilityDef::Replacement {
                    replaces: Replaces::OpponentDrawsMultiple,
                    with: ReplaceWith::DrawTogether,
                })
            })();
            if out.is_none() {
                self.block("repl:DrawCards unsupported count, condition or follow-up");
            }
            rd.finish(&mut self.blockers);
            return out;
        }
        if event == "Draw" {
            let out = self.replace_draw(&rd);
            rd.finish(&mut self.blockers);
            return out;
        }
        if event == "Untap" {
            let a = self.untap_restriction(&rd);
            rd.finish(&mut self.blockers);
            return a;
        }
        // CR 614.10. Keep the grant and check just before that
        // extra turn would actually begin, one turn at a time.
        if event == "BeginTurn"
            && !self.in_effect
            && rd.get("ActiveZones") == Some("Battlefield")
            && rd.get("ExtraTurn") == Some("True")
            && rd.get("Skip") == Some("True")
        {
            let who = match rd.get("ValidPlayer") {
                None | Some("Player") => Who::Any,
                Some("Opponent" | "Player.Opponent") => Who::Opponent,
                Some("You") => Who::You,
                Some(_) => {
                    self.block("repl:BeginTurn extra turn player");
                    return None;
                }
            };
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ExtraTurn(who),
                with: ReplaceWith::Skip,
            });
        }
        // CR 614.10 (D-137, D-445). Skip an entire step before it
        // begins. Other player restrictions, zones and optional or
        // conditional skips are different replacement effects.
        if event == "BeginPhase"
            && !self.in_effect
            && rd.rec.get("ActiveZones") == Some("Battlefield")
            && matches!(rd.rec.get("Phase"), Some("Untap" | "Upkeep" | "Draw"))
            && rd.rec.get("Skip") == Some("True")
        {
            rd.get("ActiveZones");
            let replaces = match rd.get("Phase") {
                Some("Untap") if self.permanent() => Replaces::Untap,
                Some("Upkeep") => Replaces::Upkeep,
                Some("Draw") if self.permanent() && rd.get("ValidPlayer") == Some("You") => {
                    Replaces::YourDrawStep
                }
                _ => {
                    self.block("repl:draw step needs the permanent's controller");
                    return None;
                }
            };
            rd.get("Skip");
            rd.finish(&mut self.blockers);
            return Some(AbilityDef::Replacement {
                replaces,
                with: ReplaceWith::Skip,
            });
        }
        if event == "DamageDone"
            && let Some(target) = rd.get("DamageTarget")
        {
            return self.damage_redirect(&rd, target);
        }
        // CR 615.1a: "Prevent all [combat] damage that would be dealt [to …] [by …]."
        if event == "DamageDone" && rd.rec.get("PreventionEffect") == Some("True") {
            if rd
                .rec
                .get("ReplaceWith")
                .and_then(|n| self.sub(n))
                .is_some_and(|w| {
                    matches!(
                        w.head(),
                        Some((
                            "DB",
                            "RemoveCounter"
                                | "PutCounter"
                                | "ImmediateTrigger"
                                | "Mill"
                                | "GainLife"
                                | "Draw"
                                | "Token"
                                | "Dig"
                                | "ChoosePlayer"
                        ))
                    )
                })
            {
                return self.prevent_then(&rd);
            }
            return self.prevent_portion(&rd);
        }
        if event == "DamageDone" && rd.rec.get("Prevent") == Some("True") {
            rd.get("Prevent");
            // ("Secondary": this line shares its printed sentence with another one.)
            rd.get("Secondary");
            // An effect object is in the command zone; a permanent's ability works on
            // the battlefield.
            let zone = match rd.get("ActiveZones") {
                None => true,
                Some("Command") => self.in_effect,
                Some("Battlefield") => !self.in_effect,
                Some(_) => false,
            };
            if !zone {
                self.block("repl:DamageDone zone");
            }
            let replaces = self.damage_replaces(&rd)?;
            // CR 615.12. An additional instruction using the damage
            // amount does not depend on successful prevention.
            let with = if let Some(check) = rd.get("CheckSVar") {
                if self.in_effect
                    || !self.equipment
                    || self.granting != 0
                    || rd.rec.get("ValidTarget") != Some("Creature.EquippedBy")
                    || !matches!(
                        replaces,
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::Host),
                            ..
                        }
                    )
                    || self.svar(check) != Some("Count$Party")
                    || rd.get("SVarCompare") != Some("EQ4")
                {
                    self.block("repl:unsupported damage prevention condition");
                    return None;
                }
                ReplaceWith::PreventWithFullParty
            } else if self.granting > 0
                && !self.in_effect
                && matches!(
                    replaces,
                    Replaces::Damage {
                        by: Some(ObjFilter::This),
                        to: DamageTo::Player(Who::Any),
                        combat: Some(true),
                        by_zone: None,
                        unblocked: false,
                        untapped: false,
                        delirium: false,
                        your_turn: None,
                    }
                )
                && let Some(name) = rd.rec.get("ReplaceWith")
                && let Some(draw) = self.sub(name)
                && let Some(amount) = draw.get("NumCards")
                && require_fields(
                    draw,
                    &[
                        ("DB", "Draw"),
                        ("Defined", "CardController & ReplacedTarget"),
                        ("NumCards", amount),
                    ],
                )
                .is_some()
                && self.svar(amount) == Some("ReplaceCount$DamageAmount/HalfDown")
            {
                rd.get("ReplaceWith");
                ReplaceWith::PreventThen {
                    effect: card_model::AfterPrevention::DrawHalfEach,
                    per_source: true,
                    always: true,
                }
            } else {
                ReplaceWith::Prevent
            };
            rd.finish(&mut self.blockers);
            if !zone {
                return None;
            }
            return Some(AbilityDef::Replacement { replaces, with });
        }
        // "If a source you control would deal damage to …, it deals double that damage /
        // that much damage plus 2 instead" (D-073).
        if event == "DamageDone"
            && rd.rec.get("PreventionEffect").is_none()
            && rd.rec.get("DamageTarget").is_none()
        {
            if rd
                .rec
                .get("ReplaceWith")
                .and_then(|n| self.sub(n))
                .is_some_and(|w| matches!(w.head(), Some(("DB", "PutCounter" | "Mill"))))
            {
                return self.damage_conversion(&rd);
            }
            return self.damage_scaled(&rd);
        }
        if event == "Moved" && rd.rec.get("Destination") == Some("Battlefield") {
            if rd.rec.get("Layer") == Some("CantHappen") {
                let ban = self.entry_prohibition(rec);
                if ban.is_none() {
                    self.block("repl:unsupported entry prohibition");
                }
                return ban;
            }
            return self.moved_enters(&rd);
        }
        if event == "Moved" && rd.rec.get("Destination") == Some("Graveyard") {
            return self.moved_to_graveyard(&rd);
        }
        if event == "CreateToken" {
            if self.in_effect {
                // D-1684. EffectEffect installs this replacement in
                // the command zone even for a battlefield template.
                if !matches!(
                    rd.get("ActiveZones"),
                    None | Some("Battlefield" | "Command")
                ) || rec.get("ValidToken") != Some("Card.YouCtrl")
                    || rec.get("ValidPlayer").is_some()
                    || !rec.get("ReplaceWith").is_some_and(|name| {
                        self.records
                            .iter()
                            .any(|(n, r)| n == name && r.get("Type") == Some("Amount"))
                    })
                {
                    self.block("Effect:expected token multiplier for its controller");
                    return None;
                }
                return self.replace_create_token(&rd);
            }
            if rec.get("Layer") == Some("Copy") {
                let replacement = self.first_token_copies(rec);
                if replacement.is_none() {
                    self.block("repl:CreateToken unsupported copy event");
                }
                return replacement;
            }
            if rec.get("Optional") == Some("True") {
                let replacement = self.optional_token_template(rec);
                if replacement.is_none() {
                    self.block("repl:CreateToken unsupported template choice");
                }
                return replacement;
            }
            return self.replace_create_token(&rd);
        }
        if event == "AddCounter" {
            return self.replace_add_counter(&rd);
        }
        if event == "Counter" {
            return self.cant_be_countered(&rd);
        }
        // D-458. Only the amount of the opponent's loss is
        // replaced. Damage, prevention and life floors differ.
        if event == "LifeReduced" {
            if !self.replacement_zone(&rd, event)
                || self.in_effect
                || rd.get("ValidPlayer") != Some("Opponent")
                || rd.get("PlayerTurn") != Some("True")
            {
                self.block("repl:LifeReduced player or turn");
                return None;
            }
            let with = rd.get("ReplaceWith").and_then(|name| self.sub(name));
            rd.finish(&mut self.blockers);
            let Some(sub) = with.filter(|w| w.head() == Some(("DB", "ReplaceEffect"))) else {
                self.block("repl:LifeReduced instruction");
                return None;
            };
            let change = Rd::new(sub, "repl LifeReduced ReplaceEffect");
            let var = change.get("VarName");
            let value = change.get("VarValue");
            change.finish(&mut self.blockers);
            if var != Some("Amount")
                || value.and_then(|v| self.replace_count(v, "Amount")) != Some(Calc::Times(2))
            {
                self.block("repl:LifeReduced amount");
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces: Replaces::OpponentLosesLifeOnYourTurn,
                with: ReplaceWith::Scale(Calc::Times(2)),
            });
        }
        if event == "GainLife" {
            return self.replace_gain_life(&rd);
        }
        // Not compiled yet: named by the event alone, so that it ranks as one feature.
        for key in [
            "ValidCard",
            "Destination",
            "ReplacementResult",
            "ReplaceWith",
        ] {
            rd.get(key);
        }
        rd.finish(&mut self.blockers);
        self.block(format!("repl:{event}"));
        None
    }

    // D-234, D-268. Restrict an identity condition on the damage
    // source or recipient to a single counter test.
    pub(super) fn damage_self_counters(&mut self, text: &str) -> Option<ObjFilter> {
        let filter = self.selector(&format!("Card.{}", text.strip_prefix("Card.Self+")?))?;
        if self.in_effect || !self.permanent() || !filter.only_counter_test() {
            self.block("filter:combat damage source condition");
            return None;
        }
        Some(ObjFilter::ThisMatching(filter))
    }

    /// CR 614.1a. Replace damage with counters on that permanent
    /// or milling that many cards for the player who would be hit.
    fn damage_conversion(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if self.in_effect || !self.replacement_zone(rd, "DamageDone") {
            self.block("repl:DamageDone conversion zone");
            return None;
        }
        let replaces = self.damage_replaces(rd)?;
        if rd.rec.get("ExecuteMode") == Some("PerTarget") {
            rd.get("ExecuteMode");
        }
        let w = rd.get("ReplaceWith").and_then(|n| self.sub(n))?;
        rd.finish(&mut self.blockers);
        if w.head() == Some(("DB", "Mill")) {
            let count = w.get("NumCards")?;
            require_fields(
                w,
                &[
                    ("DB", "Mill"),
                    ("Defined", "ReplacedTarget"),
                    ("NumCards", count),
                ],
            )?;
            if !matches!(
                replaces,
                Replaces::Damage {
                    to: DamageTo::Player(_),
                    ..
                }
            ) || rd.rec.get("ExecuteMode") != Some("PerTarget")
                || self.svar(count)? != "ReplaceCount$DamageAmount"
            {
                self.block("repl:DamageDone mill recipient or amount");
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces,
                with: ReplaceWith::DamageMill,
            });
        }
        let effect = Rd::new(w, "repl DamageDone PutCounter");
        if !matches!(
            (&replaces, effect.get("Defined")),
            (
                Replaces::Damage {
                    to: DamageTo::Permanent(ObjFilter::This),
                    ..
                },
                Some("Self")
            ) | (
                Replaces::Damage {
                    to: DamageTo::Permanent(_),
                    ..
                },
                Some("ReplacedTarget")
            )
        ) {
            self.block("repl:DamageDone counter recipient");
            return None;
        }
        let Some(x) = effect.get("CounterNum") else {
            self.block("repl:DamageDone missing counter amount");
            return None;
        };
        if self.face.svars.get(x).map_or(x, String::as_str) != "ReplaceCount$DamageAmount" {
            self.block("repl:DamageDone counter amount");
            return None;
        }
        let kind = self.counter_kind(effect.get("CounterType"))?;
        effect.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces,
            with: ReplaceWith::DamageCounters(kind),
        })
    }

    /// CR 614.9. Both the predicate and the replacement record
    /// must specify the same new recipient.
    fn damage_redirect(&mut self, rd: &Rd<'a>, target: &str) -> Option<AbilityDef> {
        use card_model::DamageRedirect as Redirect;
        let zone = match rd.get("ActiveZones") {
            Some("Battlefield") => !self.in_effect,
            None | Some("Command") => self.in_effect,
            _ => false,
        };
        if !zone {
            self.block("repl:DamageDone redirect zone");
            return None;
        }
        let (redirect, kind) = match target {
            "Self" if !self.in_effect => (Redirect::This, "Card"),
            "EffectSource" if self.in_effect => (Redirect::This, "Card"),
            "Remembered" if self.in_effect => (Redirect::Remembered, "Card"),
            "Equipped" if self.equipment && !self.in_effect => {
                if rd.rec.get("IsPresent") == Some("Card.equipping")
                    && rd.rec.get("PresentDefined") == Some("Self")
                {
                    rd.get("IsPresent");
                    rd.get("PresentDefined");
                }
                (Redirect::Host, "Card")
            }
            "Enchanted" if self.enchant.is_some() && !self.in_effect => (Redirect::Host, "Card"),
            "You" => (Redirect::You, "Player"),
            "ReplacedSourceController" => (Redirect::SourceController, "Player"),
            "ReplacedTargetController" => (Redirect::RecipientController, "Player"),
            _ => {
                self.block("repl:DamageDone redirect target");
                return None;
            }
        };
        let replaces = self.damage_replaces(rd);
        let Some(w) = rd.get("ReplaceWith").and_then(|n| self.sub(n)) else {
            self.block("repl:DamageDone redirect action");
            return None;
        };
        rd.finish(&mut self.blockers);
        if w.head() != Some(("DB", "ReplaceEffect")) {
            self.block(format!(
                "repl:DamageDone redirect:{}",
                w.head().map_or("?", |h| h.1)
            ));
            return None;
        }
        let effect = Rd::new(w, "repl DamageDone redirect");
        if effect.get("VarName") != Some("Affected")
            || effect.get("VarValue") != Some(target)
            || effect.get("VarType") != Some(kind)
        {
            self.block("repl:DamageDone redirect mismatch");
            return None;
        }
        effect.finish(&mut self.blockers);
        if redirect == Redirect::RecipientController
            && !matches!(
                replaces,
                Some(Replaces::Damage {
                    to: DamageTo::Permanent(_),
                    ..
                })
            )
        {
            self.block("repl:DamageDone redirect controller of player");
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: replaces?,
            with: ReplaceWith::Redirect(redirect),
        })
    }

    // D-1334. The return follows each application of this replacement,
    // not the spell resolving or the source remaining in its new zone.
    pub(super) fn temporary_death_return(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let name = rd.get("ReplacementEffects")?;
        require_fields(rd.rec, &[("SP", "Effect"), ("ReplacementEffects", name)])?;
        let rule = self.sub(name)?;
        let exile = rule.get("ReplaceWith")?;
        require_fields(
            rule,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Permanent.YouCtrl"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ReplaceWith", exile),
            ],
        )?;
        let action = self.sub(exile)?;
        let delay = action.get("SubAbility")?;
        require_fields(
            action,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ReplacedCard"),
                ("Origin", "All"),
                ("Destination", "Exile"),
                ("SubAbility", delay),
            ],
        )?;
        let when = self.sub(delay)?;
        let back = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("DB", "DelayedTrigger"),
                ("RememberObjects", "ReplacedCard"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", back),
            ],
        )?;
        require_fields(
            self.sub(back)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRemembered"),
                ("Destination", "Battlefield"),
            ],
        )?;
        let trigger = self.granted.len() as u16;
        self.granted.push(card_model::return_at_end_step());
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::Dies(Selector {
                controller: Who::You,
                ..Default::default()
            }),
            with: ReplaceWith::ExileUntilEndStep { trigger },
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

    /// D-1081. Both return instructions use the prevented amount
    /// for the same source and opposite creature type conditions.
    pub(super) fn return_prevented_damage(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let r = self.sub(rd.get("ReplacementEffects")?)?;
        let first = r.get("ReplaceWith")?;
        let dealers = "Card.YouDontCtrl,Emblem.YouDontCtrl";
        let recipients = "You,Planeswalker.YouCtrl";
        require_fields(
            r,
            &[
                ("Event", "DamageDone"),
                ("ValidSource", dealers),
                ("ValidTarget", recipients),
                ("PreventionEffect", "True"),
                ("ExecuteMode", "PerSource"),
                ("ReplaceWith", first),
            ],
        )?;
        let first = self.sub(first)?;
        let rest = first.get("SubAbility")?;
        let n = first.get("NumDmg")?;
        if self.svar(n)? != "ReplaceCount$DamageAmount" {
            return None;
        }
        let second = self.sub(rest)?;
        for (hit, target, kind) in [
            (first, "ReplacedSource", "Card.Creature"),
            (second, "ReplacedSourceController", "Card.nonCreature"),
        ] {
            let mut fields = vec![
                ("DB", "DealDamage"),
                ("Defined", target),
                ("DamageSource", "EffectSource"),
                ("NumDmg", n),
                ("ConditionDefined", "ReplacedSource"),
                ("ConditionPresent", kind),
                ("ConditionCompare", "GE1"),
            ];
            if target == "ReplacedSource" {
                fields.push(("SubAbility", rest));
            }
            require_fields(hit, &fields)?;
        }
        let by = self.damage_source(dealers)?;
        let to = self.damage_recipient(recipients)?;
        let abilities = self.give(vec![AbilityDef::Replacement {
            replaces: Replaces::Damage {
                by,
                by_zone: None,
                to,
                combat: None,
                untapped: false,
                unblocked: false,
                delirium: false,
                your_turn: None,
            },
            with: ReplaceWith::PreventThen {
                effect: card_model::AfterPrevention::ReturnDamage,
                per_source: true,
                always: false,
            },
        }]);
        Some(Effect::Lasting {
            abilities,
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// D-1079. EffectEffect puts the replacement in the command zone
    /// regardless of its nested battlefield label. Support ExileOnLost
    /// only where no recipient can remain after the player leaves.
    pub(super) fn temporary_color_prevention(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.get("ExileOnLost") != Some("True") || self.in_effect {
            return None;
        }
        let rule = self.sub(rd.get("ReplacementEffects")?)?;
        let sources = rule.get("ValidSource")?;
        let zone = rule.get("ActiveZones")?;
        require_fields(
            rule,
            &[
                ("Event", "DamageDone"),
                ("ActiveZones", zone),
                ("ValidSource", sources),
                ("ValidTarget", "Creature.YouCtrl"),
                ("Prevent", "True"),
            ],
        )?;
        if !matches!(zone, "Battlefield" | "Command")
            || !sources
                .split(',')
                .all(|s| s.strip_prefix("Card.").and_then(color).is_some())
        {
            return None;
        }
        let by = self.obj_filter_parts(sources, true)?;
        let to = self.obj_filter("Creature.YouCtrl")?;
        let abilities = self.give(vec![AbilityDef::Replacement {
            replaces: Replaces::Damage {
                by: Some(by),
                by_zone: None,
                to: DamageTo::Permanent(to),
                combat: None,
                untapped: false,
                unblocked: false,
                delirium: false,
                your_turn: None,
            },
            with: ReplaceWith::Prevent,
        }]);
        Some(Effect::Lasting {
            abilities,
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// D-981. An effect object, including an emblem (CR 114.4),
    /// can omit the command-zone default for prevention.
    fn prevention_zone(&self, rd: &Rd<'a>) -> bool {
        match rd.get("ActiveZones") {
            Some("Battlefield") => !self.in_effect,
            None | Some("Command") => self.in_effect,
            _ => false,
        }
    }

    /// CR 615.5. Prevent all the damage, then perform the further
    /// instruction. Forge's default combines sources at one recipient.
    fn prevent_then(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::AfterPrevention;
        rd.get("PreventionEffect");
        if !self.prevention_zone(rd) {
            self.block("repl:DamageDone follow-up zone");
            return None;
        }
        let per_source = match rd.get("ExecuteMode") {
            None | Some("PerTarget") => false,
            Some("PerSource") => true,
            _ => {
                self.block("repl:DamageDone execution mode");
                return None;
            }
        };
        // CR 615.12. The extra instruction may still apply in full.
        let always = rd.rec.get("AlwaysReplace") == Some("True");
        if always {
            rd.get("AlwaysReplace");
        }
        let replaces = self.damage_replaces(rd)?;
        let w = rd.get("ReplaceWith").and_then(|n| self.sub(n))?;
        rd.finish(&mut self.blockers);
        let effect = Rd::new(w, "repl DamageDone after prevention");
        let amount = |key| {
            effect
                .get(key)
                .map(|n| self.face.svars.get(n).map_or(n, String::as_str))
        };
        let action = match w.head() {
            // CR 615.5, 615.12. One counter per damage source on the
            // permanent that provided the prevention, even when no
            // damage could be prevented.
            Some(("DB", "PutCounter"))
                if always
                    && per_source
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && matches!(
                        &replaces,
                        Replaces::Damage {
                            to: DamageTo::Player(Who::You),
                            ..
                        }
                    )
                    && w.get("Defined") == Some("Self")
                    && amount("CounterNum") == Some("1") =>
            {
                effect.get("Defined");
                AfterPrevention::CounterOnThis(self.counter_kind(effect.get("CounterType"))?)
            }
            // D-1663. The choice belongs to the controller of the
            // damaged permanent, once per event and not per dealer.
            Some(("DB", "ChoosePlayer"))
                if always
                    && !per_source
                    && !self.in_effect
                    && self.granting == 0
                    && matches!(
                        replaces,
                        Replaces::Damage {
                            by: None,
                            to: DamageTo::Permanent(ObjFilter::This),
                            combat: None,
                            by_zone: None,
                            unblocked: false,
                            untapped: false,
                            delirium: false,
                            your_turn: None
                        }
                    )
                    && effect.get("Choices") == Some("Opponent") =>
            {
                effect.get("ChoiceTitle");
                let gain = self.sub(effect.get("SubAbility")?)?;
                let clear = gain.get("SubAbility")?;
                if require_fields(
                    gain,
                    &[
                        ("DB", "GainControl"),
                        ("NewController", "ChosenPlayer"),
                        ("SubAbility", clear),
                    ],
                )
                .is_none()
                    || require_fields(
                        self.sub(clear)?,
                        &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
                    )
                    .is_none()
                {
                    self.block("repl:DamageDone unsupported choice of controller");
                    return None;
                }
                AfterPrevention::GiveControl
            }
            Some(("DB", "ImmediateTrigger"))
                if !self.in_effect
                    && self.granting == 0
                    && !always
                    && !per_source
                    && amount("RememberSVarAmount") == Some("ReplaceCount$DamageAmount")
                    && matches!(
                        replaces,
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::This),
                            ..
                        }
                    ) =>
            {
                let damage = self.sub(effect.get("Execute")?)?;
                let n = damage.get("NumDmg")?;
                require_fields(
                    damage,
                    &[
                        ("DB", "DealDamage"),
                        ("NumDmg", n),
                        (
                            "ValidTgts",
                            "Creature.Other,Player,Planeswalker.Other,Battle.Other",
                        ),
                    ],
                )?;
                if self.svar(n)? != "Count$TriggerRememberAmount" {
                    self.block("repl:DamageDone reflexive amount");
                    return None;
                }
                let index = self.granted.len() as u16;
                self.granted.push(AbilityDef::Triggered {
                    when: Trigger::Reflexive,
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: vec![TargetFilter::AnyExceptSource],
                        groups: Vec::new(),
                        effect: Effect::DealDamage {
                            by: DamageBy::This,
                            to: TargetRef::Target(0),
                            amount: Amount::TriggeringAmount,
                        },
                    }),
                });
                AfterPrevention::ReflexiveDamage(index)
            }
            Some(("DB", "Dig"))
                if amount("DigNum") == Some("ReplaceCount$DamageAmount")
                    && effect.get("ChangeNum") == Some("All")
                    && effect.get("ChangeValid") == Some("Card")
                    && effect.get("DestinationZone") == Some("Exile")
                    && matches!(
                        replaces,
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::This),
                            ..
                        }
                    ) =>
            {
                AfterPrevention::ExileTop
            }
            Some(("DB", "Mill")) => {
                let opponents = match effect.get("Defined") {
                    Some("ReplacedTarget")
                        if matches!(
                            replaces,
                            Replaces::Damage {
                                to: DamageTo::Player(_),
                                ..
                            }
                        ) =>
                    {
                        false
                    }
                    Some("Opponent")
                        if per_source
                            && matches!(
                                replaces,
                                Replaces::Damage {
                                    to: DamageTo::Player(Who::Opponent),
                                    ..
                                }
                            ) =>
                    {
                        true
                    }
                    _ => {
                        self.block("repl:DamageDone mill players");
                        return None;
                    }
                };
                let twice = match amount("NumCards") {
                    Some("ReplaceCount$DamageAmount/Twice") => true,
                    Some("ReplaceCount$DamageAmount") => false,
                    _ => {
                        self.block("repl:DamageDone mill amount");
                        return None;
                    }
                };
                AfterPrevention::Mill { opponents, twice }
            }
            Some(("DB", "GainLife"))
                if effect.get("Defined") == Some("You")
                    && !per_source
                    && amount("LifeAmount") == Some("ReplaceCount$DamageAmount") =>
            {
                AfterPrevention::GainLife
            }
            Some(("DB", "Draw"))
                if per_source
                    && effect.get("Defined") == Some("ReplacedSourceController")
                    && amount("NumCards") == Some("ReplaceCount$DamageAmount") =>
            {
                AfterPrevention::DrawDealer
            }
            Some(("DB", "Token"))
                if amount("TokenAmount") == Some("ReplaceCount$DamageAmount")
                    && matches!(
                        replaces,
                        Replaces::Damage {
                            to: DamageTo::Player(Who::You),
                            ..
                        }
                    ) =>
            {
                let Some(token) = effect
                    .get("TokenScript")
                    .filter(|s| !s.is_empty() && !s.contains(',') && *s != "Chosen")
                else {
                    self.block("repl:DamageDone prevention token");
                    return None;
                };
                self.ordinary_token(token);
                AfterPrevention::Tokens(token.into())
            }
            Some(("DB", op @ ("PutCounter" | "RemoveCounter"))) => {
                let defined = effect.get("Defined");
                let then = effect.get("SubAbility");
                let ok = match (&replaces, defined) {
                    (
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::This),
                            ..
                        },
                        None,
                    ) if op == "RemoveCounter" && then.is_some() => true,
                    (
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::This | ObjFilter::ThisMatching(_)),
                            ..
                        },
                        Some("Self"),
                    )
                    | (
                        Replaces::Damage {
                            to: DamageTo::Permanent(_),
                            ..
                        },
                        Some("ReplacedTarget"),
                    ) => true,
                    (
                        Replaces::Damage {
                            to: DamageTo::Permanent(ObjFilter::Host),
                            ..
                        },
                        Some("Equipped"),
                    ) => self.equipment && !self.in_effect,
                    _ => false,
                };
                if !ok {
                    self.block("repl:DamageDone counter recipient");
                    return None;
                }
                let Some(x) = effect.get("CounterNum") else {
                    self.block("repl:DamageDone missing counter number");
                    return None;
                };
                let one = match self.face.svars.get(x).map_or(x, String::as_str) {
                    "1" | "Number$1" => true,
                    "ReplaceCount$DamageAmount" => false,
                    _ => {
                        self.block("repl:DamageDone counter amount");
                        return None;
                    }
                };
                let kind = self.counter_kind(effect.get("CounterType"))?;
                if let Some(name) = then {
                    let sub = self.sub(name)?;
                    if sub.head() == Some(("DB", "Radiation")) {
                        // D-1702. Radiation uses actual removals, which
                        // may differ from the damage amount (CR 609.3).
                        let exact = (|| {
                            let n = sub.get("Num")?;
                            let clear = sub.get("SubAbility")?;
                            require_fields(
                                sub,
                                &[
                                    ("DB", "Radiation"),
                                    ("Num", n),
                                    ("Defined", "Player"),
                                    ("SubAbility", clear),
                                ],
                            )?;
                            require_fields(
                                self.sub(clear)?,
                                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                            )?;
                            (self.svar(n)? == "Count$RememberedNumber").then_some(())
                        })();
                        if exact.is_none()
                            || !always
                            || per_source
                            || self.in_effect
                            || self.granting != 0
                            || op != "RemoveCounter"
                            || one
                            || defined != Some("ReplacedTarget")
                            || effect.get("RememberAmount") != Some("True")
                            || !crate::validation::links::counter_shield(&replaces, kind)
                        {
                            self.block("repl:DamageDone radiation after removal");
                            return None;
                        }
                        AfterPrevention::RemoveAndRadiate { kind }
                    } else {
                        if op != "RemoveCounter" || one || sub.head() != Some(("DB", "Token")) {
                            self.block("repl:DamageDone after counter change");
                            return None;
                        }
                        let create = Rd::new(sub, "repl DamageDone after removal");
                        let Some(token) = create
                            .get("TokenScript")
                            .filter(|t| !t.is_empty() && !t.contains(',') && *t != "Chosen")
                        else {
                            self.block("repl:DamageDone counter token");
                            return None;
                        };
                        if create.get("TokenAmount") != Some(x) {
                            self.block("repl:DamageDone unequal counter and token amounts");
                            return None;
                        }
                        create.finish(&mut self.blockers);
                        self.ordinary_token(token);
                        AfterPrevention::RemoveAndCreate {
                            kind,
                            token: token.into(),
                        }
                    }
                } else {
                    AfterPrevention::Counters {
                        kind,
                        remove: op == "RemoveCounter",
                        one,
                    }
                }
            }
            _ => {
                self.block("repl:DamageDone follow-up instruction");
                return None;
            }
        };
        effect.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces,
            with: ReplaceWith::PreventThen {
                effect: action,
                per_source,
                always,
            },
        })
    }

    /// CR 615.10. A static ability prevents this much each
    /// time. Temporary "next N" shields have a different lifetime.
    fn prevent_portion(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::PreventionAmount;
        rd.get("PreventionEffect");
        if !self.prevention_zone(rd) {
            self.block("repl:DamageDone prevention zone");
            return None;
        }
        let replaces = self.damage_replaces(rd);
        let Some(w) = rd.get("ReplaceWith").and_then(|n| self.sub(n)) else {
            self.block("repl:DamageDone prevention action");
            return None;
        };
        rd.finish(&mut self.blockers);
        if w.head() != Some(("DB", "ReplaceDamage")) {
            self.block(format!(
                "repl:DamageDone prevent:{}",
                w.head().map_or("?", |h| h.1)
            ));
            return None;
        }
        let effect = Rd::new(w, "repl DamageDone ReplaceDamage");
        let amount = effect.get("Amount");
        effect.finish(&mut self.blockers);
        let Some(text) = amount else {
            self.block("repl:DamageDone missing prevention amount");
            return None;
        };
        let expr = self.face.svars.get(text).map_or(text, String::as_str);
        let n = match expr {
            "ReplaceCount$DamageAmount/HalfUp" => PreventionAmount::HalfUp,
            s if s.starts_with("ReplaceCount$DamageAmount/Minus.") => {
                let Ok(v) = s["ReplaceCount$DamageAmount/Minus.".len()..].parse::<u32>() else {
                    self.block("repl:DamageDone prevention amount");
                    return None;
                };
                PreventionAmount::AllBut(v)
            }
            s if s.starts_with("Count$Valid ") => {
                PreventionAmount::Count(Box::new(self.selector(&s["Count$Valid ".len()..])?))
            }
            s => {
                let Ok(v) = s.strip_prefix("Number$").unwrap_or(s).parse::<u32>() else {
                    self.block("repl:DamageDone prevention amount");
                    return None;
                };
                PreventionAmount::Fixed(v)
            }
        };
        Some(AbilityDef::Replacement {
            replaces: replaces?,
            with: ReplaceWith::PreventAmount(n),
        })
    }

    /// `ValidSource$`, `ValidTarget$` and `IsCombat$` of a `DamageDone` replacement.
    fn damage_replaces(&mut self, rd: &Rd<'a>) -> Option<Replaces> {
        let mut by_zone = None;
        let mut unblocked = false;
        let by = match rd.get("ValidSource") {
            // CR 202.3e. Test the source, including X on the stack.
            Some("Card.YouCtrl+cmcM21") => Some(Some(ObjFilter::Matching(Selector {
                controller: Who::You,
                mana_test: Some(card_model::ManaTest::OddValue),
                ..Default::default()
            }))),
            Some("Creature.unblocked") if rd.rec.get("IsCombat") == Some("True") => {
                unblocked = true;
                self.damage_source("Creature")
            }
            // Only instant and sorcery spells have a spell
            // controller to which to redirect damage here.
            Some(f @ ("Instant,Sorcery" | "Instant.ChosenColor,Sorcery.ChosenColor"))
                if rd.rec.get("DamageTarget") == Some("ReplacedSourceController") =>
            {
                by_zone = Some(AffectZone::Stack);
                self.damage_source(f)
            }
            None => Some(None),
            Some("Spell") => {
                by_zone = Some(AffectZone::Stack);
                Some(None)
            }
            Some(f)
                if !f.contains(',')
                    && let Some(filter) = f.strip_suffix(".inZoneBattlefield").or_else(|| {
                        f.strip_suffix("+inZoneBattlefield")
                            .filter(|prefix| prefix.contains('.'))
                    }) =>
            {
                // CR 608.2h. Keep the controller or type check as
                // well as the battlefield requirement on the dealer.
                by_zone = Some(AffectZone::Battlefield);
                self.damage_source(filter)
            }
            Some(f)
                if rd.rec.get("IsCombat") == Some("True")
                    && f.starts_with("Card.Self+counters_") =>
            {
                self.damage_self_counters(f).map(Some)
            }
            Some(f) => self.damage_source(f),
        };
        let untapped = if !self.in_effect
            && (rd.rec.get("PreventionEffect") == Some("True")
                || rd.rec.get("DamageTarget").is_some())
            && rd.rec.get("IsPresent") == Some("Card.Self+untapped")
        {
            rd.get("IsPresent");
            true
        } else {
            false
        };
        let to = match rd.get("ValidTarget") {
            Some(f)
                if !self.in_effect
                    && rd.rec.get("PreventionEffect") == Some("True")
                    && f.starts_with("Card.Self+counters_") =>
            {
                self.damage_self_counters(f).map(DamageTo::Permanent)
            }
            // CR 303.4, 614.1a. Only a player Aura can read
            // its current attachment at the damage event.
            Some("Player.EnchantedBy")
                if !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && matches!(
                        self.enchant,
                        Some("Player" | "Opponent" | "Player.Opponent")
                    )
                    && rd.rec.get("ActiveZones") == Some("Battlefield")
                    && rd.rec.get("ReplaceWith").is_some()
                    && rd.rec.get("PreventionEffect").is_none()
                    && rd.rec.get("DamageTarget").is_none() =>
            {
                Some(DamageTo::EnchantedPlayer)
            }
            Some("Permanent.ChosenCtrl,Player.Chosen")
                if !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("ValidSource") == Some("Card,Emblem") =>
            {
                Some(DamageTo::ChosenPlayerOrPermanents)
            }
            Some("Player.IsRemembered,Permanent.ControlledBy Player.IsRemembered")
                if self.in_effect =>
            {
                Some(DamageTo::RememberedPlayerOrPermanents)
            }
            None => Some(DamageTo::Anything),
            Some(f) => self.damage_recipient(f),
        };
        let combat = match rd.get("IsCombat") {
            None => Some(None),
            Some("True") => Some(Some(true)),
            Some("False") => Some(Some(false)),
            Some(_) => {
                self.block("param:repl DamageDone.IsCombat value");
                None
            }
        };
        let your_turn = match rd.get("PlayerTurn") {
            None => None,
            Some("True") => Some(true),
            _ => {
                self.block("param:repl DamageDone.PlayerTurn");
                return None;
            }
        };
        Some(Replaces::Damage {
            unblocked,
            by_zone,
            untapped,
            your_turn,
            delirium: false,
            by: by?,
            to: to?,
            combat: combat?,
        })
    }

    /// A damage source can also be an emblem. Mirror the source
    /// selector only if it already includes the same emblems. An
    /// emblem has no subtypes and differs from the permanent that
    /// bears the ability (CR 114.3).
    fn damage_source(&mut self, f: &str) -> Option<Option<ObjFilter>> {
        // Forge spells a source's color "RedSource", etc. Keep
        // other restrictions on that alternative, even where an
        // overlapping alternative (e.g. an artifact) also matches.
        let mut normalized = Vec::new();
        let mut colored = false;
        for alt in f.split(',').map(str::trim) {
            let mut parts = alt.split('+');
            let first = parts.next().unwrap_or_default();
            if let Some(c) = first
                .strip_prefix("Card.")
                .and_then(|p| p.strip_suffix("Source"))
                && color(c).is_some()
            {
                colored = true;
                let mut branch = format!("Card.{c}");
                for rest in parts {
                    branch.push('+');
                    branch.push_str(rest);
                }
                normalized.push(branch);
            } else {
                normalized.push(alt.to_string());
            }
        }
        if colored {
            if normalized.iter().any(|s| s.starts_with("Emblem")) {
                self.block("repl:DamageDone mixed emblem source");
                return None;
            }
            return self.obj_filter_parts(&normalized.join(","), true).map(Some);
        }
        let alts: Vec<&str> = f.split(',').map(str::trim).collect();
        match alts.as_slice() {
            [
                "Card.Other+YouCtrl" | "Card.YouCtrl+Other",
                "Emblem.YouCtrl",
            ] if !self.in_effect && self.permanent() && self.granting == 0 => {
                return self.obj_filter(alts[0]).map(Some);
            }
            [a, "Emblem"]
                if a.strip_prefix("Card.non")
                    .is_some_and(card_model::is_creature_type) =>
            {
                return self.obj_filter(a).map(Some);
            }
            _ => {}
        }
        let mut cards = Vec::new();
        for a in &alts {
            match a.strip_prefix("Emblem") {
                Some(rest) => {
                    if !alts.contains(&format!("Card{rest}").as_str()) {
                        self.block(format!("repl:DamageDone source {}", shape(a)));
                        return None;
                    }
                }
                None => cards.push(*a),
            }
        }
        match cards.as_slice() {
            ["Card"] => Some(None),
            _ => self.obj_filter(&cards.join(",")).map(Some),
        }
    }

    /// Who or what is dealt the damage: players (`Player`, `You`, `Opponent`), permanents,
    /// or a player and permanents (`Permanent,Player`; `Opponent,Permanent.OppCtrl`).
    pub(super) fn damage_recipient(&mut self, f: &str) -> Option<DamageTo> {
        let mut player: Option<Who> = None;
        let mut permanents = Vec::new();
        for a in f.split(',').map(str::trim) {
            let w = match a {
                "Player" => Some(Who::Any),
                "You" | "Player.You" => Some(Who::You),
                "Opponent" | "Player.Opponent" => Some(Who::Opponent),
                _ => None,
            };
            match (w, player) {
                (Some(w), None) => player = Some(w),
                (Some(_), Some(_)) => {
                    self.block("repl:DamageDone two kinds of player");
                    return None;
                }
                (None, _) => permanents.push(a),
            }
        }
        match (player, permanents.as_slice()) {
            (Some(w), []) => Some(DamageTo::Player(w)),
            (Some(Who::Any), ["Permanent"]) => Some(DamageTo::Anything),
            (None, _) => self
                .obj_filter(&permanents.join(","))
                .map(DamageTo::Permanent),
            (Some(player), _) => self
                .obj_filter(&permanents.join(","))
                .map(|permanent| DamageTo::Either { player, permanent }),
        }
    }

    /// `R:Event$ DamageDone | ReplaceWith$ X` with `SVar:X:DB$ ReplaceEffect | VarName$
    /// DamageAmount | VarValue$ Y` and `Y = ReplaceCount$DamageAmount/<math>` (D-073):
    /// "it deals double that damage / that much damage plus 2 instead".
    fn damage_scaled(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        // CR 510.2. A combat damage dealer is necessarily a creature.
        // Outside combat, identity alone cannot enforce this type test.
        if self.in_effect
            && rd.rec.get("ValidSource") == Some("Creature.IsRemembered")
            && rd.rec.get("IsCombat") != Some("True")
        {
            self.block("repl:remembered creature multiplier needs combat damage");
            return None;
        }
        // D-1680. EffectEffect sets the replacement's active zone
        // when attaching it, even if the record omits ActiveZones.
        let zone = self.in_effect && rd.rec.get("ActiveZones").is_none()
            || self.replacement_zone(rd, "DamageDone");
        let mut replaces = self.damage_replaces(rd)?;
        let revolt = rd.get("Revolt");
        if let Some(flag) = rd.get("Delirium") {
            if flag != "True"
                || self.in_effect
                || self.granting != 0
                || !self.permanent()
                || rd.rec.get("ValidSource") != Some("Card.YouCtrl,Emblem.YouCtrl")
                || rd.rec.get("ValidTarget") != Some("Permanent,Player")
                || rd.rec.get("IsCombat") != Some("False")
                || rd.rec.get("PlayerTurn").is_some()
            {
                self.block("repl:unsupported delirium condition");
                return None;
            }
            let Replaces::Damage { delirium, .. } = &mut replaces else {
                return None;
            };
            *delirium = true;
        }
        rd.get("Secondary");
        let threshold = rd.get("DamageAmount");
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        let calc = with.and_then(|w| {
            if w.head() != Some(("DB", "ReplaceEffect")) {
                self.block(format!("repl:DamageDone:{}", w.head().map_or("?", |h| h.1)));
                return None;
            }
            let rd = Rd::new(w, "repl DamageDone ReplaceEffect");
            let name = rd.get("VarName");
            let value = rd.get("VarValue");
            rd.finish(&mut self.blockers);
            match (name, value) {
                (Some("DamageAmount"), Some(v)) => {
                    // D-830. Both the threshold and the replacement
                    // amount must be the power of this permanent.
                    if let Some(threshold) = threshold {
                        if !self.in_effect
                            && self.permanent()
                            && self.granting == 0
                            && threshold.strip_prefix("LT") == Some(v)
                            && !v.is_empty()
                            && v.bytes().all(|c| c.is_ascii_alphabetic())
                            && self.svar(v) == Some("Count$CardPower")
                        {
                            return Some(ReplaceWith::RaiseDamageToPower);
                        }
                        self.block("repl:DamageDone amount threshold");
                        return None;
                    }
                    // D-919. A variable in the addition has to refer
                    // directly to the replacing permanent's current value.
                    let expr = if v.contains('$') {
                        v
                    } else {
                        self.svar(v).unwrap_or("")
                    };
                    if !self.in_effect
                        && self.permanent()
                        && self.granting == 0
                        && let Some(name) = expr.strip_prefix("ReplaceCount$DamageAmount/Plus.")
                        && !name.is_empty()
                        && name.bytes().all(|c| c.is_ascii_alphabetic())
                        && let Some(value) = self.svar(name)
                    {
                        use card_model::DamageBonus;
                        if value == "Count$CardPower" {
                            return Some(ReplaceWith::DamagePlus(DamageBonus::Power));
                        }
                        if let Some(kind) = value.strip_prefix("Count$CardCounters.") {
                            return Some(ReplaceWith::DamagePlus(DamageBonus::Counters(
                                self.counter_kind(Some(kind))?,
                            )));
                        }
                    }
                    match v.strip_prefix("ReplaceCount$DamageAmount/") {
                        Some(math) => self.replace_math(math),
                        None => self.replace_count(v, "DamageAmount"),
                    }
                    .map(ReplaceWith::Scale)
                }
                _ => {
                    self.block("repl:DamageDone:ReplaceEffect shape");
                    None
                }
            }
        });
        if !zone {
            return None;
        }
        let mut with = calc?;
        if let Some(flag) = revolt {
            // CR 120.4b, 614.7a. A condition on a fixed addition,
            // checked when the damage would be dealt.
            let amount = match with {
                ReplaceWith::Scale(Calc::Plus(n)) => core::num::NonZeroU32::new(n),
                _ => None,
            };
            let Some(n) = amount.filter(|_| {
                flag == "True"
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent()
                    && rd.rec.get("Delirium").is_none()
                    && rd.rec.get("ValidSource") == Some("Card.YouCtrl,Emblem.YouCtrl")
                    && rd.rec.get("ValidTarget") == Some("Permanent.OppCtrl,Opponent")
                    && rd.rec.get("IsCombat") == Some("False")
                    && rd.rec.get("PlayerTurn").is_none()
            }) else {
                self.block("repl:unsupported revolt damage addition");
                return None;
            };
            with = ReplaceWith::DamagePlus(card_model::DamageBonus::Revolt(n));
        }
        Some(AbilityDef::Replacement { replaces, with })
    }

    /// D-650. Consume only the exact private look or two complementary
    /// reveal choices. A different destination or choice cannot be ignored.
    fn draw_action(
        &mut self,
        rec: &'a Record,
        optional: Option<&str>,
    ) -> Option<card_model::DrawAction> {
        use card_model::DrawAction;
        if optional.is_none()
            && rec.get("DestinationZone") == Some("Exile")
            && self.granting == 0
            && self.permanent()
        {
            // CR 121.6. Resolve each replacement in full, including
            // its own permission for the resulting objects.
            let num = rec.get("DigNum")?;
            let count = num.parse::<u32>().ok().filter(|n| *n > 0)?;
            let grant = rec.get("SubAbility")?;
            require_fields(
                rec,
                &[
                    ("DB", "Dig"),
                    ("Defined", "You"),
                    ("DigNum", num),
                    ("ChangeNum", "All"),
                    ("DestinationZone", "Exile"),
                    ("RememberChanged", "True"),
                    ("SubAbility", grant),
                ],
            )?;
            let rule = self.sub(grant)?;
            let play = rule.get("StaticAbilities")?;
            let cleanup = rule.get("SubAbility")?;
            require_fields(
                rule,
                &[
                    ("DB", "Effect"),
                    ("RememberObjects", "RememberedCard"),
                    ("StaticAbilities", play),
                    ("SubAbility", cleanup),
                    ("ForgetOnMoved", "Exile"),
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
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            let permission = self.granted.len() as u16;
            self.granted.push(card_model::play_exiled_cards());
            return Some(DrawAction::ExileForTurn { permission, count });
        }
        if optional.is_none() {
            require_fields(
                rec,
                &[
                    ("DB", "Dig"),
                    ("DigNum", "3"),
                    ("ChangeNum", "1"),
                    ("ChangeValid", "Card"),
                    ("DestinationZone2", "Graveyard"),
                    ("NoReveal", "True"),
                ],
            )?;
            return Some(DrawAction::KeepOneOfThree);
        }
        if optional != Some("True") {
            return None;
        }
        let names = rec.get("Choices")?;
        require_fields(
            rec,
            &[
                ("DB", "GenericChoice"),
                ("Choices", names),
                ("Defined", "You"),
            ],
        )?;
        let (land, nonland) = names.split_once(',')?;
        for (name, valid) in [(land, "Card.Land"), (nonland, "Card.nonLand")] {
            require_fields(
                self.sub(name)?,
                &[
                    ("DB", "DigUntil"),
                    ("Valid", valid),
                    ("FoundDestination", "Hand"),
                    ("RevealedDestination", "Library"),
                    ("RevealedLibraryPosition", "-1"),
                ],
            )?;
        }
        Some(DrawAction::ChooseLandOrNonland)
    }

    /// D-652. This is an untargeted mandatory return and a loss
    /// conditioned on the outcome of that return.
    fn draw_return_or_lose(&mut self, rec: &'a Record) -> Option<()> {
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Creature.YouOwn"),
                ("ChangeNum", "1"),
                ("Mandatory", "True"),
                ("Hidden", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let lose = self.sub(next)?;
        let end = lose.get("SubAbility")?;
        require_fields(
            lose,
            &[
                ("DB", "LosesGame"),
                ("Defined", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )
    }

    /// CR 121.6. A permanent replaces a single draw. Keep DrawCards
    /// (the instruction as a whole) and optional actions separate.
    fn replace_draw(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::DrawCondition as D;
        if self.in_effect || rd.get("ActiveZones") != Some("Battlefield") {
            self.block("repl:Draw zone");
            return None;
        }
        let condition = match (
            rd.get("ValidPlayer"),
            rd.get("IsPresent"),
            rd.get("PresentZone"),
            rd.get("PresentCompare"),
            rd.get("Hellbent"),
            rd.get("NotFirstCardInDrawStep"),
        ) {
            (Some("You"), Some("Card.YouOwn"), Some("Library"), Some("EQ0"), None, None) => {
                D::EmptyLibrary
            }
            (Some("You"), None, None, None, None, None) => {
                // CR 121.6. The granting ability already
                // displays the replacement text in Forge.
                if self.granting > 0 && rd.rec.get("Secondary") == Some("True") {
                    rd.get("Secondary");
                }
                D::Each
            }
            (Some("You"), None, None, None, Some("True"), None) => D::EmptyHand,
            (Some("You"), None, None, None, None, Some("True")) => D::Extra,
            (Some("Opponent" | "Player.Opponent"), None, None, None, None, Some("True")) => {
                D::OpponentExtra
            }
            _ => {
                self.block("repl:Draw condition");
                return None;
            }
        };
        let Some(rec) = rd.get("ReplaceWith").and_then(|name| self.sub(name)) else {
            self.block("repl:Draw effect");
            return None;
        };
        if condition == D::Each && matches!(rec.head(), Some(("DB", "GenericChoice" | "Dig"))) {
            let action = self.draw_action(rec, rd.get("Optional"));
            if action.is_none() {
                self.block("repl:unsupported draw selection");
            }
            return Some(AbilityDef::Replacement {
                replaces: Replaces::Draw(condition),
                with: ReplaceWith::DrawInstead(action?),
            });
        }
        if condition == D::Each
            && self.granting == 0
            && require_fields(
                rec,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "TopOfLibrary"),
                    ("Origin", "Library"),
                    ("Destination", "Exile"),
                    ("ExileFaceDown", "True"),
                ],
            )
            .is_some()
        {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::Draw(condition),
                with: ReplaceWith::DrawInstead(card_model::DrawAction::ExileHidden),
            });
        }
        if condition == D::EmptyLibrary && rec.head() == Some(("DB", "ChangeZone")) {
            if self.draw_return_or_lose(rec).is_none() {
                self.block("repl:unsupported graveyard return instead of draw");
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces: Replaces::Draw(condition),
                with: ReplaceWith::DrawInstead(card_model::DrawAction::ReturnCreatureOrLose),
            });
        }
        let sub = Rd::new(rec, "repl Draw action");
        let with = match (
            condition,
            rec.head(),
            sub.get("Defined"),
            sub.get("NumCards"),
        ) {
            (D::EmptyLibrary, Some(("DB", "WinsGame")), Some("You"), None) => ReplaceWith::WinGame,
            (
                D::Each | D::EmptyHand | D::Extra,
                Some(("DB", "Draw")),
                Some("You") | None,
                Some("2"),
            ) => ReplaceWith::DrawForYou(2),
            (D::OpponentExtra, Some(("DB", "Draw")), Some("You"), Some("1")) => {
                ReplaceWith::DrawForYou(1)
            }
            _ => {
                self.block("repl:Draw action");
                return None;
            }
        };
        sub.finish(&mut self.blockers);
        Some(AbilityDef::Replacement {
            replaces: Replaces::Draw(condition),
            with,
        })
    }

    /// Where a replacement effect of this kind works: a permanent's from the battlefield,
    /// an effect object's from the command zone (D-065). Anything else is a blocker.
    fn replacement_zone(&mut self, rd: &Rd<'a>, what: &str) -> bool {
        let ok = match rd.get("ActiveZones") {
            Some("Battlefield") => !self.in_effect,
            Some("Command") => self.in_effect,
            _ => false,
        };
        if !ok {
            self.block(format!("repl:{what} zone"));
        }
        ok
    }

    /// `ReplaceCount$<key>/<math>` (the SVar `name`): the event's number, changed —
    /// "twice that many", "that many plus one" (D-073).
    fn replace_count(&mut self, name: &str, key: &str) -> Option<Calc> {
        // Forge (AbilityUtils.calculateAmount): with a `$` in it, the text is the value
        // itself, not the name of a variable.
        let v = if name.contains('$') {
            name
        } else {
            self.svar(name).unwrap_or("")
        };
        let Some(math) = v
            .strip_prefix("ReplaceCount$")
            .and_then(|r| r.strip_prefix(key))
            .and_then(|r| r.strip_prefix('/'))
        else {
            self.block(format!("repl:amount {}", shape(v)));
            return None;
        };
        self.replace_math(math)
    }

    /// Forge's `doXMath` operations that make a number of tokens, counters, damage or life
    /// larger or smaller: `Twice`, `Thrice`, `Plus.N`, `Minus.N`, `HalfUp`, `HalfDown`.
    fn replace_math(&mut self, math: &str) -> Option<Calc> {
        let (op, n) = match math.split_once('.') {
            Some((op, n)) => (op, n.parse::<u32>().ok()),
            None => (math, None),
        };
        let calc = match (op, n) {
            ("Twice", None) => Some(Calc::Times(2)),
            ("Thrice", None) => Some(Calc::Times(3)),
            ("Times", Some(n)) if n >= 2 => Some(Calc::Times(n)),
            ("Plus", Some(n)) if n >= 1 => Some(Calc::Plus(n)),
            ("Minus", Some(n)) if n >= 1 => Some(Calc::Minus(n)),
            ("HalfUp", None) => Some(Calc::HalfUp),
            ("HalfDown", None) => Some(Calc::HalfDown),
            _ => None,
        };
        if calc.is_none() {
            self.block(format!("repl:amount math {}", shape(math)));
        }
        calc
    }

    /// `R:Event$ GainLife | ValidPlayer$ You | ReplaceWith$ X` with `DB$ ReplaceEffect |
    /// VarName$ LifeGained | VarValue$ Y`, `Y = ReplaceCount$LifeGained/<math>` (D-073):
    /// "if you would gain life, you gain twice that much life / that much plus 1 instead".
    fn replace_gain_life(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let zone = self.replacement_zone(rd, "GainLife");
        let who = match rd.get("ValidPlayer") {
            None | Some("Player") => Some(Who::Any),
            Some("You") => Some(Who::You),
            Some("Opponent" | "Player.Opponent") => Some(Who::Opponent),
            Some(p) => {
                self.block(format!("repl:GainLife.ValidPlayer {}", shape(p)));
                None
            }
        };
        let replaces = match rd.get("CheckSVar") {
            None => Replaces::GainLife(who?),
            Some(name)
                if who == Some(Who::You) && self.svar(name) == Some("Count$YourLifeTotal") =>
            {
                let Some(n) = rd
                    .get("SVarCompare")
                    .and_then(|s| s.strip_prefix("LE"))
                    .and_then(|n| n.parse::<i32>().ok())
                else {
                    self.block("repl:GainLife life comparison");
                    return None;
                };
                Replaces::GainLifeAtMost(n)
            }
            Some(_) => {
                self.block("repl:GainLife condition");
                return None;
            }
        };
        // (A hint for Forge's AI.)
        rd.get("AILogic");
        // D-1069, CR 119.10. A gain reduced to zero is no
        // longer eligible for other gain replacements.
        if let Some(flag) = rd.get("Prevent") {
            rd.finish(&mut self.blockers);
            if flag != "True" || self.in_effect || !self.permanent() || !zone {
                self.block("repl:GainLife.Prevent");
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces,
                with: ReplaceWith::Scale(Calc::Times(0)),
            });
        }
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        if let Some(w) = with
            && w.head() == Some(("DB", "LoseLife"))
        {
            // CR 119.10, 614.6. Convert the current gain, with no
            // additional recipient or subsequent instruction.
            let same_amount = w.get("LifeAmount").is_some_and(|amount| {
                require_fields(
                    w,
                    &[
                        ("DB", "LoseLife"),
                        ("Defined", "ReplacedPlayer"),
                        ("LifeAmount", amount),
                    ],
                )
                .is_some()
                    && self.svar(amount) == Some("ReplaceCount$LifeGained")
            });
            if !zone || self.in_effect || !self.permanent() || !same_amount {
                self.block("repl:GainLife:unsupported life loss");
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces,
                with: ReplaceWith::LoseLifeInstead,
            });
        }
        let calc = with.and_then(|w| {
            if w.head() != Some(("DB", "ReplaceEffect")) {
                self.block(format!("repl:GainLife:{}", w.head().map_or("?", |h| h.1)));
                return None;
            }
            let rd = Rd::new(w, "repl GainLife ReplaceEffect");
            let name = rd.get("VarName");
            let value = rd.get("VarValue");
            rd.finish(&mut self.blockers);
            match (name, value) {
                (Some("LifeGained"), Some(v)) => match v.strip_prefix("ReplaceCount$LifeGained/") {
                    Some(math) => self.replace_math(math),
                    None => self.replace_count(v, "LifeGained"),
                },
                _ => {
                    self.block("repl:GainLife:ReplaceEffect shape");
                    None
                }
            }
        });
        if !zone {
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces,
            with: ReplaceWith::Scale(calc?),
        })
    }

    /// D-1190. A prohibition on the spell itself checks X on the stack.
    pub(super) fn stack_x_threshold(&mut self, rd: &Rd<'a>) -> Option<u32> {
        if !self.in_effect
            && !self.permanent()
            && self.has_x_cost
            && rd.get("CheckSVar") == Some("X")
            && self.svar("X") == Some("Count$xPaid")
            && let Some((Cmp::AtLeast, n)) = rd.get("SVarCompare").and_then(|s| self.compare(s))
            && n > 0
        {
            Some(n)
        } else {
            self.block("spell:expected a positive lower bound on X");
            None
        }
    }

    /// `R:Event$ Counter | Layer$ CantHappen` (D-073): "this spell can't be countered"
    /// (`ValidCard$ Card.Self | ValidSA$ Spell`, no zone: it works on the stack) and
    /// "[creature] spells you control can't be countered" (`ActiveZones$ Battlefield` and
    /// `ValidSA$ Spell.<filter>` or `ValidCard$ <filter> | ValidSA$ Spell`).
    fn cant_be_countered(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let cant = rd.get("Layer") == Some("CantHappen");
        let zone = rd.get("ActiveZones");
        let card = rd.get("ValidCard");
        let sa = rd.get("ValidSA");
        rd.get("Secondary");
        if cant
            && zone.is_none()
            && card == Some("Card.Self")
            && sa == Some("Spell")
            && rd.rec.get("CheckSVar").is_some()
        {
            let threshold = self.stack_x_threshold(rd);
            rd.finish(&mut self.blockers);
            return threshold.map(AbilityDef::CantBeCounteredAtX);
        }
        rd.finish(&mut self.blockers);
        // D-936. A resolved effect protects actual casts by
        // this player, independent of the current controller.
        if self.in_effect
            && cant
            && zone.is_none()
            && card.is_none()
            && sa == Some("Spell.Creature+wasCastByYou")
            && self.oracle_says("creature spells you cast this turn can't be countered")
        {
            return Some(AbilityDef::CantBeCountered {
                spells: Some(Selector::spells_cast_by_you(vec![CardType::Creature])),
            });
        }
        if self.in_effect && cant && zone.is_none() && card.is_none() && sa == Some("Spell.YouCtrl")
        {
            return Some(AbilityDef::CantBeCountered {
                spells: Some(Selector {
                    controller: Who::You,
                    ..Selector::default()
                }),
            });
        }
        if !cant || self.in_effect {
            self.block("repl:Counter:shape");
            return None;
        }
        // CR 601.2a, 611.3. Retain the caster test even if the
        // spell subsequently changes controller. Accept only a
        // single comparison or a requirement for actual flash.
        if zone == Some("Battlefield") && self.granting == 0 && self.permanent() {
            if card.is_none()
                && sa == Some("Spell,Activated,Triggered")
                && self.oracle_says("spells and abilities can't be countered.")
            {
                return Some(AbilityDef::SpellsAndAbilitiesCantBeCountered);
            }
            let filter = match (card, sa) {
                (Some(f), Some("Spell")) => f.strip_prefix("Card."),
                (None, Some(f)) => f.strip_prefix("Spell."),
                _ => None,
            };
            if let Some(test) = filter.and_then(|s| s.strip_suffix("+wasCastByYou")) {
                let mut sel = Selector::spells_cast_by_you(Vec::new());
                if test == "hasKeywordFlash" {
                    sel.keywords.push(Keyword::Flash);
                } else if let Some(n) = test.strip_prefix("cmcGE").and_then(|n| n.parse().ok()) {
                    sel.mana_value_min = Some(n);
                } else {
                    self.block("repl:Counter:unsupported caster restriction");
                    return None;
                }
                return Some(AbilityDef::CantBeCountered { spells: Some(sel) });
            }
        }
        // `Spell.Creature+YouCtrl` → `Creature.YouCtrl`: a card type first is the head.
        let spell_filter = |f: &str| -> Option<String> {
            let mut alts = Vec::new();
            for alt in f.split(',').map(str::trim) {
                let props = match alt.split_once('.') {
                    Some(("Spell", p)) => p,
                    None if alt == "Spell" => "",
                    _ => return None,
                };
                let props: Vec<&str> = props.split('+').filter(|p| !p.is_empty()).collect();
                alts.push(match props.split_first() {
                    None => "Card".to_string(),
                    Some((first, rest)) if card_type(first).is_some() => {
                        if rest.is_empty() {
                            first.to_string()
                        } else {
                            format!("{first}.{}", rest.join("+"))
                        }
                    }
                    Some(_) => format!("Card.{}", props.join("+")),
                });
            }
            Some(alts.join(","))
        };
        match (zone, card, sa) {
            (None, Some("Card.Self"), Some("Spell")) => {
                Some(AbilityDef::CantBeCountered { spells: None })
            }
            (Some("Battlefield"), None, Some(f)) => match spell_filter(f) {
                Some(f) => self
                    .selector(&f)
                    .map(|s| AbilityDef::CantBeCountered { spells: Some(s) }),
                None => {
                    self.block(format!("repl:Counter:ValidSA {}", shape(f)));
                    None
                }
            },
            (Some("Battlefield"), Some(f), Some("Spell")) if f != "Card.Self" => self
                .selector(f)
                .map(|s| AbilityDef::CantBeCountered { spells: Some(s) }),
            _ => {
                self.block("repl:Counter:shape");
                None
            }
        }
    }

    /// D-1416, D-1606, D-1857. The first token creation this turn
    /// by the player, regardless of when the source entered.
    fn first_token_copies(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if self.granting != 0 || self.in_effect {
            return None;
        }
        let check = rec.get("CheckSVar")?;
        let name = rec.get("ReplaceWith")?;
        let mut fields = vec![
            ("Event", "CreateToken"),
            ("ActiveZones", "Battlefield"),
            ("CheckSVar", check),
            ("SVarCompare", "EQ0"),
            ("ValidPlayer", "You"),
            ("Optional", "True"),
            ("Layer", "Copy"),
            ("ReplaceWith", name),
        ];
        let (host, with) = match (self.equipment, self.enchant) {
            _ if rec.get("PlayerTurn") == Some("True") && self.permanent() => {
                fields.push(("PlayerTurn", "True"));
                ("Creature.Other", ReplaceWith::FirstTokensAsOtherCreature)
            }
            (true, None) => {
                fields.push(("IsPresent", "Card.Self+AttachedTo Creature"));
                ("Card.EquippedBy", ReplaceWith::FirstTokensAsEquipped)
            }
            (false, Some(_)) => ("Card.EnchantedBy", ReplaceWith::FirstTokensAsEnchanted),
            _ => return None,
        };
        require_fields(rec, &fields)?;
        if self.svar(check)? != "Count$ThisTurnEntered_Battlefield_Card.tokenCreated+YouOwn" {
            return None;
        }
        require_fields(
            self.sub(name)?,
            &[
                ("DB", "ReplaceToken"),
                ("Type", "ReplaceToken"),
                ("ValidChoices", host),
                ("TokenScript", "Chosen"),
            ],
        )?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::CreateTokens,
            with,
        })
    }

    // D-1340. One optional choice for all tokens the player is creating.
    fn optional_token_template(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if !self.permanent() || self.granting != 0 || self.in_effect {
            return None;
        }
        let name = rec.get("ReplaceWith")?;
        require_fields(
            rec,
            &[
                ("Event", "CreateToken"),
                ("ActiveZones", "Battlefield"),
                ("ValidPlayer", "You"),
                ("ReplaceWith", name),
                ("Optional", "True"),
            ],
        )?;
        let choice = self.sub(name)?;
        let options = choice.get("Choices")?;
        require_fields(choice, &[("DB", "GenericChoice"), ("Choices", options)])?;
        let mut choices = Vec::new();
        for option in options.split(',') {
            let branch = self.sub(option.trim())?;
            let ReplaceWith::ReplaceTokens(tokens) = self.replace_token_with(branch)? else {
                return None;
            };
            let [key] = tokens.as_slice() else {
                return None;
            };
            if choices.contains(key) {
                return None;
            }
            choices.push(key.clone());
        }
        if !(2..=255).contains(&choices.len()) {
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: Replaces::CreateTokens,
            with: ReplaceWith::ChooseTokensInstead(choices),
        })
    }

    /// `R:Event$ CreateToken` (D-073): "if an effect would create one or more [creature]
    /// tokens under your control, it creates twice that many / those tokens plus a Food /
    /// that many 4/4 Angels instead" — `DB$ ReplaceToken | Type$ Amount|AddToken|ReplaceToken`
    /// (docs/forge/triggers-statics-replacements-keywords.md §3.3).
    fn replace_create_token(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let zone = self.in_effect || self.replacement_zone(rd, "CreateToken");
        // `ValidPlayer$` is who creates them; in this engine that is who controls them
        // (CR 111.2), which `ValidToken$`'s "YouCtrl" also says.
        let mut token = match rd.get("ValidToken") {
            None => Some(Selector::default()),
            Some(f) => self.selector(f),
        };
        match rd.get("ValidPlayer") {
            None => {}
            Some("You") => {
                if let Some(t) = &mut token {
                    t.controller = Who::You;
                }
            }
            Some(p) => {
                self.block(format!("repl:CreateToken.ValidPlayer {}", shape(p)));
                token = None;
            }
        }
        let effect_only = match rd.get("EffectOnly") {
            None => Some(false),
            Some("True") => Some(true),
            Some(_) => None,
        };
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        let with = with.and_then(|w| self.replace_token_with(w));
        if !zone {
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: Replaces::Tokens {
                token: token?,
                effect_only: effect_only?,
            },
            with: with?,
        })
    }

    /// `DB$ ReplaceToken | Type$ Amount [| Amount$ <math>]`, `Type$ AddToken | TokenScript$
    /// <scripts> [| Amount$ N]`, `Type$ ReplaceToken | TokenScript$ <scripts>`.
    fn replace_token_with(&mut self, rec: &'a Record) -> Option<ReplaceWith> {
        if rec.head() != Some(("DB", "ReplaceToken")) {
            self.block(format!(
                "repl:CreateToken:{}",
                rec.head().map_or("?", |h| h.1)
            ));
            return None;
        }
        let rd = Rd::new(rec, "repl ReplaceToken");
        let kind = rd.get("Type");
        let scripts = |tx: &mut Self, rd: &Rd<'a>| -> Option<Vec<String>> {
            let Some(s) = rd.get("TokenScript") else {
                tx.block("repl:CreateToken:no TokenScript");
                return None;
            };
            let v: Vec<String> = s.split(',').map(|t| t.trim().to_string()).collect();
            if v.iter().any(|t| t.is_empty() || t == "Chosen") {
                tx.block("repl:CreateToken:chosen token");
                return None;
            }
            for t in &v {
                tx.ordinary_token(t);
            }
            Some(v)
        };
        let with = match kind {
            Some("Amount") => {
                let math = rd.get("Amount").unwrap_or("Twice");
                self.replace_math(math).map(ReplaceWith::Scale)
            }
            Some("AddToken") => {
                let n = match rd.get("Amount") {
                    None => Some(None),
                    Some(n) => match n.parse::<u32>() {
                        Ok(n) if n > 0 => Some(Some(n)),
                        _ => {
                            self.block(format!("repl:CreateToken:AddToken amount {}", shape(n)));
                            None
                        }
                    },
                };
                match (scripts(self, &rd), n) {
                    (Some(tokens), Some(n)) => Some(ReplaceWith::AddTokens { tokens, n }),
                    _ => None,
                }
            }
            Some("ReplaceToken") => scripts(self, &rd).map(ReplaceWith::ReplaceTokens),
            other => {
                self.block(format!("repl:CreateToken:Type {}", other.unwrap_or("?")));
                None
            }
        };
        rd.finish(&mut self.blockers);
        with
    }

    /// `R:Event$ AddCounter` (D-073): "if one or more [+1/+1] counters would be put on a
    /// [creature you control], twice that many / that many plus one are put on it instead"
    /// — `DB$ ReplaceCounter | Amount$ X` with `X = ReplaceCount$CounterNum/<math>`.
    fn replace_add_counter(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let zone = self.replacement_zone(rd, "AddCounter");
        // CR 614.1a, 122.1: "if you would get one or more {E}" — counters on players only
        // (Forge's `ValidPlayer$`; `ValidObject$` is permanents and players).
        if let Some(p) = rd.get("ValidPlayer") {
            let who = match p {
                "You" => Some(Who::You),
                "Opponent" | "Player.Opponent" => Some(Who::Opponent),
                "Player" => Some(Who::Any),
                other => {
                    self.block(format!("repl:AddCounter:player {}", shape(other)));
                    None
                }
            };
            if rd.rec.get("ValidCard").is_some() {
                self.block("repl:AddCounter:players and cards");
                return None;
            }
            let kind = match rd.get("ValidCounterType") {
                None => Some(None),
                Some(k) => match player_counter_kind(Some(k)) {
                    Some(k) => Some(Some(k)),
                    None => {
                        self.block(format!("repl:AddCounter:on players {}", shape(k)));
                        None
                    }
                },
            };
            let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
            rd.finish(&mut self.blockers);
            let calc = with.and_then(|w| self.replace_counter_with(w, kind.flatten(), None));
            if !zone {
                return None;
            }
            return Some(AbilityDef::Replacement {
                replaces: Replaces::PlayerCounters {
                    who: who?,
                    kind: kind?,
                },
                with: ReplaceWith::Scale(calc?),
            });
        }
        // CR 122.6a. The actor can be different from the permanent's
        // controller, or from the player receiving counters.
        let source = rd.get("ValidSource");
        let by = match source {
            None => None,
            Some("You") => Some(Who::You),
            Some("Opponent") => Some(Who::Opponent),
            Some(_) => {
                self.block("repl:AddCounter:source");
                return None;
            }
        };
        let (cards, players) = match (rd.get("ValidCard"), rd.get("ValidObject")) {
            (Some(cards), None) => (cards, None),
            (None, Some(objects)) if by.is_some() => match objects.rsplit_once(',') {
                Some((cards, "Player")) => (cards, Some(Who::Any)),
                Some((cards, "You")) => (cards, Some(Who::You)),
                Some((cards, "Opponent")) => (cards, Some(Who::Opponent)),
                _ => (objects, None),
            },
            _ => {
                self.block("repl:AddCounter:which");
                return None;
            }
        };
        if by.is_some()
            && cards.split(',').any(|branch| {
                !branch
                    .split_once('.')
                    .is_some_and(|(_, props)| props.split('+').any(|p| p == "inZoneBattlefield"))
            })
        {
            self.block("repl:AddCounter:recipient zone");
            return None;
        }
        let on = self.permanent_selector(&counter_recipient(cards));
        let kind = match rd.get("ValidCounterType") {
            None => Some(None),
            Some(k) => self.counter_kind(Some(k)).map(Some),
        };
        let effect_only = match rd.get("EffectOnly") {
            None => Some(false),
            Some("True") => Some(true),
            Some(_) => None,
        };
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        let calc = with.and_then(|w| self.replace_counter_with(w, kind.flatten(), source));
        if by.is_some() && (effect_only? || (players.is_some() && kind?.is_some())) {
            self.block("repl:AddCounter:source filters");
            return None;
        }
        if !zone {
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: Replaces::Counters {
                by,
                players,
                on: on?,
                kind: kind?,
                effect_only: effect_only?,
            },
            with: ReplaceWith::Scale(calc?),
        })
    }

    /// `DB$ ReplaceCounter | Amount$ X [| ValidCounterType$ <the same kind>] [| ChooseCounter$
    /// True]`. (`ChooseCounter`: when counters from several players' effects are put at
    /// once, the affected player picks which the "plus one" is for; an event here comes
    /// from one effect.)
    fn replace_counter_with(
        &mut self,
        rec: &'a Record,
        kind: Option<CounterKind>,
        source: Option<&str>,
    ) -> Option<Calc> {
        if rec.head() != Some(("DB", "ReplaceCounter")) {
            self.block(format!(
                "repl:AddCounter:{}",
                rec.head().map_or("?", |h| h.1)
            ));
            return None;
        }
        let rd = Rd::new(rec, "repl ReplaceCounter");
        let same_kind = match rd.get("ValidCounterType") {
            None => true,
            Some(k) => player_counter_kind(Some(k))
                .or_else(|| self.counter_kind(Some(k)))
                .is_some_and(|k| Some(k) == kind),
        };
        if rd.get("ValidSource").is_some_and(|s| Some(s) != source) {
            self.block("repl:AddCounter:source differs");
            return None;
        }
        if rd.get("ChooseCounter").is_some_and(|c| c != "True") {
            self.block("repl:AddCounter:choose counter");
            return None;
        }
        let amount = rd.get("Amount");
        rd.finish(&mut self.blockers);
        if !same_kind {
            self.block("repl:AddCounter:counter type differs");
            return None;
        }
        match amount {
            Some(x) => self.replace_count(x, "CounterNum"),
            None => {
                self.block("repl:AddCounter:no amount");
                None
            }
        }
    }

    /// D-653. ValidLKI tests the old zone, before copy or entry
    /// replacements. The source is already on the battlefield.
    fn entry_prohibition(&self, rec: &Record) -> Option<AbilityDef> {
        use card_model::EntryBan;
        if self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let valid = rec.get("ValidLKI")?;
        let origin = rec.get("Origin")?;
        require_fields(
            rec,
            &[
                ("Event", "Moved"),
                ("Layer", "CantHappen"),
                ("ActiveZones", "Battlefield"),
                ("Origin", origin),
                ("Destination", "Battlefield"),
                ("ValidLKI", valid),
                ("Prevent", "True"),
            ],
        )?;
        let libraries = match origin {
            "Graveyard" => false,
            "Graveyard,Library" => true,
            _ => return None,
        };
        let cards = match valid {
            "Creature.Other" => EntryBan::Creature,
            "Permanent" => EntryBan::Permanent,
            "Permanent.nonLand" => EntryBan::NonlandPermanent,
            _ => return None,
        };
        Some(AbilityDef::CantEnterFrom { cards, libraries })
    }

    /// `R:Event$ Moved | Destination$ Battlefield | ReplacementResult$ Updated` — how a
    /// permanent enters (CR 614.1c–d, 614.12): "this permanent enters tapped [unless …]",
    /// "as this enters, you may pay 2 life / reveal … If you don't, it enters tapped",
    /// "[permanents] your opponents control enter tapped", "… enters with counters".
    /// Text: docs/rules-notes/614.12-enters-tapped-unless.md.
    // D-1290. This is an entry replacement, not a second move or a
    // control effect on an object that already entered.
    fn enter_under_opponent(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 {
            return None;
        }
        let ability = rec.get("ReplaceWith")?;
        require_fields(
            rec,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Card.Self"),
                ("Destination", "Battlefield"),
                ("ReplaceWith", ability),
                ("Layer", "Control"),
            ],
        )?;
        let choice = self.sub(ability)?;
        let next = choice.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChoosePlayer"),
            ("Defined", "You"),
            ("Choices", "Player.Opponent"),
            ("SubAbility", next),
        ];
        if let Some(title) = choice.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(choice, &fields)?;
        let mv = self.sub(next)?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Hidden", "True"),
            ("Origin", "All"),
            ("Destination", "Battlefield"),
            ("Defined", "ReplacedCard"),
            ("GainControl", "ChosenPlayer"),
        ];
        if let Some(end) = mv.get("SubAbility") {
            fields.push(("SubAbility", end));
            require_fields(
                self.sub(end)?,
                &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
            )?;
        }
        require_fields(mv, &fields)?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersUnderOpponent,
        })
    }

    // CR 613.2a. An entry replacement setting the object's own
    // characteristics. Both operands have to be the entering card.
    fn enters_as_creature(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 {
            return None;
        }
        let valid = rec.get("ValidCard")?;
        let name = rec.get("ReplaceWith")?;
        require_fields(
            rec,
            &[
                ("Event", "Moved"),
                ("ValidCard", valid),
                ("ActiveZones", "Battlefield"),
                ("Destination", "Battlefield"),
                ("ReplaceWith", name),
                ("Layer", "Copy"),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        let w = self.sub(name)?;
        let power = w.get("SetPower")?;
        let toughness = w.get("SetToughness")?;
        let types = w.get("AddTypes")?;
        require_fields(
            w,
            &[
                ("DB", "Clone"),
                ("Defined", "ReplacedCard"),
                ("CloneTarget", "ReplacedCard"),
                ("SetPower", power),
                ("SetToughness", toughness),
                ("AddTypes", types),
            ],
        )?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::OtherEnters(self.permanent_selector(valid)?),
            with: ReplaceWith::EntersAsCreature(card_model::EntryCreature {
                power: power.parse().ok()?,
                toughness: toughness.parse().ok()?,
                subtype: card_model::CreatureType::named(types.strip_prefix("Creature & ")?)?,
            }),
        })
    }

    /// CR 614.12. The preview of the permanent after any copy
    /// choices supplies its token status, types and actual cast.
    fn exile_uncast_entry(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 {
            return None;
        }
        let exile = rec.get("ReplaceWith")?;
        require_fields(
            rec,
            &[
                ("Event", "Moved"),
                ("Destination", "Battlefield"),
                ("ActiveZones", "Battlefield"),
                ("ValidCard", "Creature.!token+!wasCast"),
                ("ReplaceWith", exile),
            ],
        )?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZone"),
                ("Hidden", "True"),
                ("Origin", "All"),
                ("Destination", "Exile"),
                ("Defined", "ReplacedCard"),
            ],
        )?;
        Some(AbilityDef::Replacement {
            replaces: Replaces::OtherEnters(Selector::uncast_nontoken_creature()),
            with: ReplaceWith::Exile,
        })
    }

    fn moved_enters(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if rd.rec.get("ValidCard") == Some("Creature.!token+!wasCast") {
            let replacement = self.exile_uncast_entry(rd.rec);
            if replacement.is_none() {
                self.block("repl:unsupported uncast creature entry")
            }
            return replacement;
        }
        if rd.rec.get("Layer") == Some("Copy") {
            let entry = self.enters_as_creature(rd.rec);
            if entry.is_none() {
                self.block("repl:unsupported entry characteristics");
            }
            return entry;
        }
        if rd.rec.get("Layer") == Some("Control") {
            let entry = self.enter_under_opponent(rd.rec);
            if entry.is_none() {
                self.block("repl:unsupported entry controller");
            }
            return entry;
        }
        rd.get("Destination");
        let this = match rd.get("ValidCard") {
            Some("Card.Self") => None,
            Some(f) => Some(self.permanent_selector(f)),
            None => {
                self.block("repl:Moved enters:any card");
                Some(None)
            }
        };
        // Its own ability works wherever the card is (Forge: no `ActiveZones`); another
        // permanent's, from the battlefield (CR 614.12).
        let zones_ok = matches!(
            (rd.get("ActiveZones"), &this),
            (None, None) | (Some("Battlefield"), Some(_))
        );
        if !zones_ok {
            self.block("repl:Moved enters:zones");
        }
        // Without `Updated` the move is cancelled and the ability does something else
        // instead ("if this would enter, … instead").
        let updated = rd.get("ReplacementResult") == Some("Updated");
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        let time = rd.get("DayTime");
        rd.finish(&mut self.blockers);
        if let Some(time) = time {
            // CR 614.1c, 732.1. This is an as-enters replacement,
            // never an effect after a permanent has entered.
            if time == "Neither"
                && updated
                && zones_ok
                && this.is_none()
                && with.is_some_and(|rec| {
                    require_fields(rec, &[("DB", "DayTime"), ("Value", "Day")]).is_some()
                })
                && self.oracle_says("if it's neither day nor night, it becomes day as ")
            {
                return Some(AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::StartDay,
                });
            }
            self.block("repl:unsupported day or night entry");
            return None;
        }
        if !updated {
            if this.is_none()
                && zones_ok
                && let Some(w) = with
                && (w.head() == Some(("DB", "Discard"))
                    || w.head() == Some(("DB", "Sacrifice"))
                        && rd.rec.get("ReplacementResult").is_none())
            {
                let payment = if w.head() == Some(("DB", "Sacrifice")) {
                    let payment = self.entry_sacrifice(w);
                    if payment.is_none() {
                        self.block("repl:Moved enters instead:unsupported sacrifice");
                    }
                    payment
                } else {
                    self.enters_instead(w)
                };
                return payment.map(|with| AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with,
                });
            }
            self.block("repl:Moved enters instead");
            return None;
        }
        let with = with.and_then(|w| self.enters_with_record(w, this.is_none()));
        if !zones_ok || !updated {
            return None;
        }
        let replaces = match this {
            None => Replaces::ThisEnters,
            Some(sel) => Replaces::OtherEnters(sel?),
        };
        Some(AbilityDef::Replacement {
            replaces,
            with: with?,
        })
    }

    /// `R:Event$ Moved | Destination$ Graveyard` whose ability moves the card elsewhere
    /// instead (no `ReplacementResult$`): "if this creature would die, exile it instead",
    /// "if a creature an opponent controls would die, exile it instead" (CR 700.4), "if
    /// this card would be put into a graveyard from anywhere, [reveal it and] shuffle it
    /// into its owner's library instead".
    fn moved_to_graveyard(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Destination");
        let from_battlefield = match rd.get("Origin") {
            None => false,
            Some("Battlefield") => true,
            Some(_) => {
                self.block("repl:Moved to graveyard:origin");
                return None;
            }
        };
        // `ValidLKI$` judges the card as it last existed in its old zone; for one leaving
        // the battlefield that is what `ValidCard$` sees as the event is modified, too.
        let valid = match (rd.get("ValidCard"), rd.get("ValidLKI")) {
            (Some(v), None) | (None, Some(v)) => v,
            _ => {
                self.block("repl:Moved to graveyard:which card");
                return None;
            }
        };
        let zones = rd.get("ActiveZones");
        let replaced = rd.get("ReplacementResult").is_none();
        let with = rd.get("ReplaceWith").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        // CR 614.6, 500.7. Both results are instructions of the
        // replacement itself. This is not a delayed or death trigger.
        if valid == "Card.Self"
            && rd.rec.get("ValidCard").is_some()
            && from_battlefield
            && matches!(zones, None | Some("Battlefield"))
            && replaced
            && self.permanent()
            && self.granting == 0
            && !self.in_effect
            && let Some(change) = with
            && let Some(name) = change.get("SubAbility")
            && require_fields(
                change,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "ReplacedCard"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("SubAbility", name),
                ],
            )
            .is_some()
            && let Some(turn) = self.sub(name)
            && require_fields(
                turn,
                &[
                    ("DB", "AddTurn"),
                    ("Defined", "ReplacedCardLKIController"),
                    ("NumTurns", "1"),
                ],
            )
            .is_some()
        {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisDies,
                with: ReplaceWith::ExileAndTakeExtraTurn,
            });
        }
        let replaces = match (valid, from_battlefield, zones) {
            ("Card.Self", true, Some("Battlefield")) => Some(Replaces::ThisDies),
            // Its own: no zone stated, it works from every zone (Forge: no `ActiveZones`).
            ("Card.Self", false, None) => Some(Replaces::ThisToGraveyard),
            ("Card.!token+YouDontCtrl+OppOwn", false, Some("Battlefield"))
                if rd.rec.get("ValidLKI").is_some()
                    && self.face.statics.iter().any(|s| {
                        s.get("Affected") == Some("Card.ExiledWithSource")
                            && s.get("MayPlayAltManaCost") == Some("PayLife<ConvertedManaCost>")
                    }) =>
            {
                Some(Replaces::UncontrolledOpponentCardToGraveyard)
            }
            ("Card.!token+OppOwn", false, Some("Battlefield")) => {
                Some(Replaces::OpponentCardToGraveyard)
            }
            // D-1531. The permanent or spell is tested in the zone
            // it leaves. These alternatives cover cards everywhere else.
            (filter, false, Some("Battlefield"))
                if rd.rec.get("ValidLKI").is_some()
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && filter.contains(',') =>
            {
                let pair = filter.split_once(',').and_then(|(a, b)| {
                    let first = color(a.strip_prefix("Card.")?)?;
                    let second = color(b.strip_prefix("Card.")?)?;
                    (first != second).then_some([first, second])
                });
                let Some(colors) = pair else {
                    self.block("repl:Moved to graveyard:colors");
                    return None;
                };
                Some(Replaces::ToGraveyard {
                    owner: Who::Any,
                    what: card_model::GraveyardObject::EitherColor(colors),
                })
            }
            (filter, false, Some(zone))
                if rd.rec.get("ValidCard").is_some()
                    && match zone {
                        "Battlefield" => self.permanent() && self.granting == 0 && !self.in_effect,
                        "Command" => self.in_effect && self.granting == 1,
                        _ => false,
                    } =>
            {
                use card_model::GraveyardObject::*;
                let (owner, what) = match filter {
                    "Card" => (Who::Any, CardOrToken),
                    "Card.YouOwn" => (Who::You, CardOrToken),
                    "Card.!token+YouOwn" => (Who::You, Card),
                    "Instant,Sorcery" => (Who::Any, InstantOrSorceryCard),
                    "Card.Creature+!token+OppOwn" => (Who::Opponent, CreatureCard),
                    _ => {
                        self.block("repl:Moved to graveyard:shape");
                        return None;
                    }
                };
                Some(Replaces::ToGraveyard { owner, what })
            }
            (f, true, Some("Battlefield")) if f != "Card.Self" => {
                self.selector(f).map(Replaces::Dies)
            }
            _ => {
                self.block("repl:Moved to graveyard:shape");
                None
            }
        };
        let with = with.and_then(|w| self.graveyard_instead(w, from_battlefield));
        let with = match (&replaces, with) {
            (Some(Replaces::UncontrolledOpponentCardToGraveyard), Some(ReplaceWith::Exile)) => {
                Some(ReplaceWith::LinkedExile)
            }
            (_, with) => with,
        };
        if matches!(replaces, Some(Replaces::ToGraveyard { .. }))
            && with != Some(ReplaceWith::Exile)
        {
            self.block("repl:Moved to graveyard:expected simple exile");
            return None;
        }
        if matches!(with, Some(ReplaceWith::ExileWithCounter(_)))
            && !matches!(
                replaces,
                Some(Replaces::OpponentCardToGraveyard | Replaces::Dies(_))
            )
        {
            self.block("repl:Moved to graveyard:unsupported counter filter");
            return None;
        }
        if !replaced {
            self.block("repl:Moved to graveyard:result");
            return None;
        }
        Some(AbilityDef::Replacement {
            replaces: replaces?,
            with: with?,
        })
    }

    /// CR 603.12, 118.12. The optional payment belongs to the
    /// reflexive trigger's resolution, after the exile is complete.
    fn reflexive_exile_token(&mut self, create: &Record) -> Option<Effect> {
        let token = create.get("TokenScript")?;
        let (root, cost) = match create.head()? {
            ("DB", "Token") => ("DB", None),
            ("AB", "Token") => ("AB", Some(create.get("Cost")?)),
            _ => return None,
        };
        let mut fields = vec![
            (root, "Token"),
            ("TokenScript", token),
            ("TokenOwner", "You"),
        ];
        if let Some(price) = cost {
            fields.push(("Cost", price));
        }
        require_fields(create, &fields)?;
        let make = Effect::CreateToken {
            token: token.into(),
            count: Amount::Fixed(1),
            who: PlayerRef::You,
        };
        let effect = if let Some(price) = cost {
            let mana = super::mana_cost(price).ok()??;
            if !matches!(
                mana.symbols.as_slice(),
                [card_model::ManaSymbol::Generic(1..)]
            ) {
                return None;
            }
            Effect::Pay {
                who: PlayerRef::You,
                cost: card_model::Cost {
                    mana: Some(mana),
                    ..Default::default()
                },
                paid: Box::new(make),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            }
        } else {
            make
        };
        self.ordinary_token(token);
        Some(effect)
    }

    /// `DB$ ChangeZone | Defined$ ReplacedCard | Destination$ Exile` or `… Library |
    /// Shuffle$ True [| Reveal$ True]` (`Origin$ All`, or `Battlefield` for a card leaving
    /// it; `Hidden$ True` changes nothing for a defined card).
    fn graveyard_instead(
        &mut self,
        rec: &'a Record,
        from_battlefield: bool,
    ) -> Option<ReplaceWith> {
        if rec.head() != Some(("DB", "ChangeZone")) {
            self.block(format!(
                "repl:Moved to graveyard:{}",
                rec.head().map_or("?", |h| h.1)
            ));
            return None;
        }
        let rd = Rd::new(rec, "repl Moved ChangeZone");
        let origin = matches!(
            (rd.get("Origin"), from_battlefield),
            (Some("All"), _) | (Some("Battlefield"), true)
        );
        let defined = rd.get("Defined") == Some("ReplacedCard");
        let hidden = matches!(rd.get("Hidden"), None | Some("True"));
        let with = match (rd.get("Destination"), rd.get("Shuffle"), rd.get("Reveal")) {
            (Some("Exile"), None, None) => match rd.get("WithCountersType") {
                None => Some(ReplaceWith::Exile),
                Some("VOID") if !from_battlefield => {
                    Some(ReplaceWith::ExileWithCounter(CounterKind::VOID))
                }
                _ => None,
            },
            (Some("Library"), Some("True"), None) => Some(ReplaceWith::ShuffleIntoLibrary),
            (Some("Library"), Some("True"), Some("True")) => {
                Some(ReplaceWith::RevealShuffleIntoLibrary)
            }
            _ => None,
        };
        let with = if let Some(name) = rd.get("SubAbility") {
            if from_battlefield
                && with == Some(ReplaceWith::Exile)
                && rec.get("Origin") == Some("Battlefield")
                && rec.get("RememberChanged") == Some("True")
                && self.permanent()
                && self.granting == 0
                && !self.in_effect
            {
                // D-1887. Bind the marker only to the card actually
                // exiled by this replacement and discard the reference.
                rd.get("RememberChanged");
                let supported = (|| {
                    let put = self.sub(name)?;
                    let kind = put.get("CounterType")?;
                    let end = put.get("SubAbility")?;
                    require_fields(
                        put,
                        &[
                            ("DB", "PutCounter"),
                            ("Defined", "Remembered"),
                            ("CounterType", kind),
                            ("SubAbility", end),
                        ],
                    )?;
                    require_fields(
                        self.sub(end)?,
                        &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                    )?;
                    let kind = self.counter_kind(Some(kind))?;
                    Some(ReplaceWith::ExileWithCounter(kind))
                })();
                if supported.is_none() {
                    self.block("repl:unsupported counter after exiling a dying permanent");
                }
                supported
            } else if from_battlefield
                && with == Some(ReplaceWith::Exile)
                && let Some(gain) = self.sub(name)
                && let Some(n) = gain.get("LifeAmount")
                && require_fields(gain, &[("DB", "GainLife"), ("LifeAmount", n)]).is_some()
                && let Ok(amount @ 1..) = n.parse::<u32>()
            {
                Some(ReplaceWith::LinkedExileGainLife(amount))
            } else if from_battlefield
                && with == Some(ReplaceWith::Exile)
                && self.permanent()
                && self.granting == 0
                && !self.in_effect
                && let Some(create) = self.sub(name)
                && let Some(token) = create.get("TokenScript")
                && require_fields(
                    create,
                    &[
                        ("DB", "Token"),
                        ("TokenScript", token),
                        ("TokenOwner", "You"),
                    ],
                )
                .is_some()
            {
                self.ordinary_token(token);
                Some(ReplaceWith::ExileAndCreateToken(token.into()))
            } else if from_battlefield
                && with == Some(ReplaceWith::Exile)
                && self.permanent()
                && self.granting == 0
                && !self.in_effect
                && let Some(next) = self.sub(name)
                && let Some(execute) = next.get("Execute")
                && require_fields(next, &[("DB", "ImmediateTrigger"), ("Execute", execute)])
                    .is_some()
                && let Some(create) = self.sub(execute)
                && let Some(effect) = self.reflexive_exile_token(create)
            {
                let trigger = u16::try_from(self.granted.len()).ok()?;
                self.granted.push(AbilityDef::Triggered {
                    when: Trigger::Reflexive,
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect,
                    }),
                });
                Some(ReplaceWith::ExileThenTrigger { trigger })
            } else {
                self.block("repl:Moved to graveyard:ChangeZone+SubAbility");
                None
            }
        } else {
            with
        };
        rd.finish(&mut self.blockers);
        if !origin || !defined || !hidden || with.is_none() {
            self.block("repl:Moved to graveyard:ChangeZone shape");
            return None;
        }
        with
    }

    /// "If this would enter, you may discard a [land] card instead. If you do, put it onto
    /// the battlefield. If you don't, put it into its owner's graveyard." Forge writes it as
    /// one fixed chain: discard (optional, remembered), then move the card to the graveyard
    /// if nothing was remembered, or to the battlefield if one was, then forget.
    fn enters_instead(&mut self, rec: &'a Record) -> Option<ReplaceWith> {
        let rd = Rd::new(rec, "repl Moved instead Discard");
        let valid = rd.get("DiscardValid");
        let shape = rd.get("Mode") == Some("TgtChoose")
            && rd.get("RememberDiscarded") == Some("True")
            && rd.get("Optional") == Some("True");
        rd.get("AILogic");
        let to_graveyard = rd.get("SubAbility").and_then(|n| self.sub(n));
        rd.finish(&mut self.blockers);
        let tail = to_graveyard.is_some_and(|r| self.instead_tail(r, 1));
        if !shape || !tail {
            self.block("repl:Moved enters instead:shape");
            return None;
        }
        let sel = self.card_selector(valid?)?;
        Some(ReplaceWith::EntersOnlyIfYou(AsEnters::Discard(sel)))
    }

    /// CR 614.13a. A mandatory sacrifice. For a group, Forge
    /// must require enough choices to pay the full amount.
    fn entry_sacrifice(&mut self, rec: &'a Record) -> Option<ReplaceWith> {
        let valid = rec.get("SacValid")?;
        let next = rec.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Sacrifice"),
            ("SacValid", valid),
            ("Defined", "You"),
            ("RememberSacrificed", "True"),
            ("SubAbility", next),
        ];
        let count = if let Some(amount) = rec.get("Amount") {
            fields.extend([("Amount", amount), ("StrictAmount", "True")]);
            amount.parse::<u32>().ok().filter(|n| *n > 1)?
        } else {
            1
        };
        require_fields(rec, &fields)?;
        let name = valid.strip_suffix(".untapped").unwrap_or(valid);
        let subtype = if name == "Land" {
            None
        } else {
            Some(BasicLandType::named(name)?)
        };
        let tail = self.sub(next)?;
        if !self.instead_tail(tail, count) {
            return None;
        }
        Some(ReplaceWith::EntersOnlyIfYou(AsEnters::SacrificeLands {
            subtype,
            untapped: name != valid,
            count,
        }))
    }

    /// Both branches must consult the same payment record.
    fn instead_tail(&mut self, to_graveyard: &'a Record, count: u32) -> bool {
        let (Some(x), Some(next)) = (
            to_graveyard.get("ConditionCheckSVar"),
            to_graveyard.get("SubAbility"),
        ) else {
            return false;
        };
        let moved = |dest: &str, cmp: &str| -> Vec<(String, String)> {
            [
                ("DB", "ChangeZone"),
                ("Origin", "All"),
                ("Destination", dest),
                ("Defined", "ReplacedCard"),
                ("ConditionCheckSVar", x),
                ("ConditionSVarCompare", cmp),
            ]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
        };
        let same = |rec: &Record, mut want: Vec<(String, String)>| {
            let mut have = rec.params.clone();
            have.sort();
            want.sort();
            have == want
        };
        let (fail, paid) = if count == 1 {
            ("EQ0".into(), "EQ1".into())
        } else {
            (format!("LT{count}"), format!("GE{count}"))
        };
        let mut want = moved("Graveyard", &fail);
        want.push(("SubAbility".into(), next.to_string()));
        if !same(to_graveyard, want) {
            return false;
        }
        let Some(to_battlefield) = self.sub(next) else {
            return false;
        };
        let mut want = moved("Battlefield", &paid);
        if let Some(cleanup) = to_battlefield.get("SubAbility") {
            want.push(("SubAbility".into(), cleanup.to_string()));
            let Some(c) = self.sub(cleanup) else {
                return false;
            };
            if !same(
                c,
                vec![
                    ("DB".into(), "Cleanup".into()),
                    ("ClearRemembered".into(), "True".into()),
                ],
            ) {
                return false;
            }
        }
        same(to_battlefield, want) && self.svar(x) == Some("Remembered$Amount")
    }

    /// D-1047. Both tests must use the same subtype. Forge adds
    /// the number of reveals and existing permanents before testing zero.
    fn reveal_or_control(&mut self, rec: &'a Record) -> Option<ReplaceWith> {
        let name = rec.get("RevealValid")?;
        let kind = card_model::CreatureType::named(name)?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "Reveal"),
                ("RevealValid", name),
                ("Optional", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let tap = self.sub(next)?;
        let check = tap.get("ConditionCheckSVar")?;
        let end = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[
                ("DB", "Tap"),
                ("ETB", "True"),
                ("Defined", "Self"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "EQ0"),
                ("SubAbility", end),
            ],
        )?;
        let control = self
            .svar(check)?
            .strip_prefix("Count$RememberedSize/Plus.")?;
        if self.svar(control)? != format!("Count$Valid {name}.inZoneBattlefield+YouCtrl") {
            return None;
        }
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(ReplaceWith::EntersTappedUnlessYou(
            AsEnters::RevealOrControl(kind),
        ))
    }

    /// The `ReplaceWith$` ability of an "enters" replacement: `DB$ Tap | ETB$ True` (with
    /// a condition or an "unless" cost) or `DB$ PutCounter | ETB$ True`, on `Self` (its own
    /// entering, `own`) or `ReplacedCard` (another permanent's).
    pub(super) fn enters_with_record(&mut self, rec: &'a Record, own: bool) -> Option<ReplaceWith> {
        let api = rec.head().map(|h| h.1).unwrap_or("?");
        if own
            && rec.head() == Some(("DB", "AlterAttribute"))
            && rec.get("Attributes") == Some("Prepared")
        {
            let rd = Rd::new(rec, "repl Moved AlterAttribute");
            rd.get("Attributes");
            rd.finish(&mut self.blockers);
            return Some(ReplaceWith::EntersPrepared);
        }
        if own && rec.head() == Some(("DB", "Reveal")) {
            let with = self.reveal_or_control(rec);
            if with.is_none() {
                self.block("repl:Moved enters:unsupported reveal condition");
            }
            return with;
        }
        if own && rec.head() == Some(("DB", "ChooseType")) {
            let rd = Rd::new(rec, "repl Moved ChooseType");
            let choice = self.choice(&rd, api)?;
            let sub = rd.get("SubAbility").and_then(|name| self.sub(name));
            if choice == ChoiceOf::BasicLand
                && rd.get("ETB") == Some("True")
                && let Some(sub) = sub
                && sub.head() == Some(("DB", "Tap"))
                && let Some(ReplaceWith::EntersTappedUnlessYou(AsEnters::PayLife(n))) =
                    self.enters_with_record(sub, true)
            {
                rd.finish(&mut self.blockers);
                return Some(ReplaceWith::ChooseLandThenPayLife(n));
            }
            rd.finish(&mut self.blockers);
            if choice == ChoiceOf::CreatureType
                && let Some(sub) = sub
                && sub.head() == Some(("DB", "PutCounter"))
                && let Some(ReplaceWith::EntersWithCounted {
                    kind,
                    amount: Amount::Count(count),
                }) = self.enters_with_record(sub, true)
                && count.chosen == Some(OfChosen::Type)
            {
                return Some(ReplaceWith::ChooseTypeWithCounters { kind, count });
            }
            self.block("repl:Moved enters:ChooseType counters");
            return None;
        }
        if !own && rec.head() == Some(("DB", "Untap")) {
            let rd = Rd::new(rec, "repl Moved Untap");
            let valid = rd.get("ETB") == Some("True") && rd.get("Defined") == Some("ReplacedCard");
            rd.finish(&mut self.blockers);
            if valid {
                return Some(ReplaceWith::EntersUntapped);
            }
            self.block("repl:Moved enters:Untap not on the entrant");
            return None;
        }
        if !matches!(rec.head(), Some(("DB", "Tap" | "PutCounter"))) {
            self.block(format!("repl:Moved enters:{api}"));
            return None;
        }
        let rd = Rd::new(rec, format!("repl Moved {api}"));
        let etb = rd.get("ETB") == Some("True");
        let whose = match rd.get("Defined") {
            None | Some("Self") => own,
            // D-1008. A shared PutCounter body can serve a granted
            // ability on the entrant and one on another permanent.
            Some("ReplacedCard") => !own || (self.granting > 0 && api == "PutCounter"),
            _ => false,
        };
        let sub = rd.get("SubAbility");
        let with = if api == "Tap" {
            self.enters_tapped(&rd, own)
        } else {
            let kind = self.counter_kind(rd.get("CounterType"));
            let number = rd.get("CounterNum").unwrap_or("1");
            if !own && let Some(source) = self.entry_mana_source(number) {
                Some(ReplaceWith::EntersWithSourceMana {
                    kind: kind?,
                    source,
                })
            } else {
                let amount = self.counted(number, own);
                match (kind, amount) {
                    (Some(kind), Some(amount)) => Some(Self::enters_with(kind, amount)),
                    _ => None,
                }
            }
        };
        rd.finish(&mut self.blockers);
        if !etb || !whose {
            self.block(format!("repl:Moved enters:{api} not on the entering card"));
            return None;
        }
        // CR 614.1c. Both changes belong to the same entry
        // replacement. Do not split them into separate choices.
        if let Some(name) = sub {
            if own
                && with == Some(ReplaceWith::EntersTapped)
                && let Some(next) = self.sub(name)
                && next.head() == Some(("DB", "PutCounter"))
                && let Some(ReplaceWith::EntersWithCounters { kind, n: n @ 1.. }) =
                    self.enters_with_record(next, true)
            {
                return Some(ReplaceWith::EntersTappedWithCounters { kind, n });
            }
            self.block(format!("repl:Moved enters:{api}+SubAbility"));
            return None;
        }
        with
    }

    /// "Enters tapped", "… unless [condition]" (`ConditionPresent$`/`ConditionCompare$`,
    /// `ConditionCheckSVar$`/`ConditionSVarCompare$`: when it is tapped), "… unless you
    /// [pay N life / reveal a … card]" (`UnlessCost$`). Only a permanent's own entering
    /// may have a condition or a choice ("you" is whoever it enters under the control of).
    fn enters_tapped(&mut self, rd: &Rd<'a>, own: bool) -> Option<ReplaceWith> {
        // D-457. On your turn compare your actual turn count.
        // Otherwise the inactive branch must always cause tapping.
        if own
            && let Some(name) = rd.rec.get("ConditionCheckSVar")
            && let Some((active, branches)) = self
                .face
                .svars
                .get(name)
                .and_then(|s| s.strip_prefix("Count$Compare "))
                .and_then(|s| s.split_once(" GE1."))
            && self.face.svars.get(active).map(String::as_str)
                == Some("PlayerCountPropertyYou$HasPropertyActive")
        {
            rd.get("ConditionCheckSVar");
            self.svar(name)?;
            self.svar(active)?;
            let (turns, inactive) = branches.split_once('.').unwrap_or_default();
            let threshold = self.compare(rd.get("ConditionSVarCompare").unwrap_or("GE1"))?;
            if let (Cmp::AtLeast, tap_from @ 2..) = threshold
                && self.svar(turns) == Some("Count$YourTurns")
                && inactive.parse::<u32>().is_ok_and(|n| n >= tap_from)
            {
                return Some(ReplaceWith::EntersTappedUnless(
                    Condition::PlayerComparison(card_model::PlayerComparison::YourFirstTurns(
                        tap_from - 1,
                    )),
                ));
            }
            self.block("repl:Moved enters:active player turn count");
            return None;
        }
        // When the tapping happens: an amount compared with a number.
        let tap_if = match (rd.get("ConditionPresent"), rd.get("ConditionCheckSVar")) {
            (None, None) => None,
            (Some(filter), None) => {
                let cmp = self.compare(rd.get("ConditionCompare").unwrap_or("GE1"));
                let sel = self.selector(filter);
                Some((Amount::Count(sel?), cmp?))
            }
            (None, Some(name)) => {
                let cmp = self.compare(rd.get("ConditionSVarCompare").unwrap_or("GE1"));
                let amount = match name.parse::<u32>() {
                    Ok(n) => Some(Amount::Fixed(n)),
                    Err(_) => self.expr(name),
                };
                let (amount, cmp) = (amount?, cmp?);
                if !amount.stands_alone() {
                    self.block("condition:amount needs the ability");
                    return None;
                }
                Some((amount, cmp))
            }
            (Some(_), Some(_)) => {
                self.block("condition:two");
                return None;
            }
        };
        let unless = match (rd.get("UnlessCost"), rd.get("UnlessPayer")) {
            (None, None) => None,
            (Some(cost), Some("You")) => Some(self.as_enters_cost(cost)?),
            _ => {
                self.block("repl:Moved enters:unless payer");
                return None;
            }
        };
        if let Some(turn) = self.link_turn(rd)? {
            if !own || turn == Condition::OpponentsTurn || tap_if.is_some() || unless.is_some() {
                self.block("repl:Moved enters:turn restriction with other test");
                return None;
            }
            return Some(ReplaceWith::EntersTappedUnless(
                if turn == Condition::YourTurn {
                    Condition::NotYourTurn
                } else {
                    Condition::YourTurn
                },
            ));
        }
        if !own && (tap_if.is_some() || unless.is_some()) {
            self.block("repl:Moved enters:others unless");
            return None;
        }
        match (tap_if, unless) {
            (None, None) => Some(ReplaceWith::EntersTapped),
            (None, Some(act)) => Some(ReplaceWith::EntersTappedUnlessYou(act)),
            (Some((amount, (cmp, n))), None) => {
                // Tapped if [amount cmp n]: untapped exactly when the opposite holds.
                let Some((cmp, n)) = negate(cmp, n) else {
                    self.block("condition:never or always");
                    return None;
                };
                Some(ReplaceWith::EntersTappedUnless(match (amount, cmp, n) {
                    (Amount::Count(what), Cmp::AtLeast, n) => {
                        Condition::Control { what, at_least: n }
                    }
                    // "Not none" is "at least one".
                    (Amount::Count(what), Cmp::Not, 0) => Condition::Control { what, at_least: 1 },
                    (Amount::Count(what), Cmp::AtMost, _)
                    | (Amount::Count(what), Cmp::Exactly, 0) => {
                        Condition::ControlAtMost { what, at_most: n }
                    }
                    (amount, cmp, n) => Condition::Compare { amount, cmp, n },
                }))
            }
            (Some(_), Some(_)) => {
                self.block("repl:Moved enters:condition and unless");
                None
            }
        }
    }

    /// `PayLife<N>` or `Reveal<1/<types>[/<text>]>` (card types or subtypes separated by
    /// `;`, any one of them).
    fn as_enters_cost(&mut self, cost: &str) -> Option<AsEnters> {
        if let Some(n) = cost
            .strip_prefix("PayLife<")
            .and_then(|r| r.strip_suffix('>'))
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| *n > 0)
        {
            return Some(AsEnters::PayLife(n));
        }
        let reveal = cost
            .strip_prefix("Reveal<1/")
            .and_then(|r| r.strip_suffix('>'))
            .map(|r| r.split('/').next().unwrap_or(""));
        if let Some(types) = reveal
            && !types.is_empty()
            && !types.contains(',')
            // Pseudo-types: the whole hand, cards sharing a color, the card itself.
            && !matches!(types, "Hand" | "SameColor" | "CARDNAME" | "NICKNAME")
        {
            let filter = types.split(';').collect::<Vec<_>>().join(",");
            return self.card_selector(&filter).map(AsEnters::Reveal);
        }
        self.block(format!("repl:Moved enters:unless {}", shape(cost)));
        None
    }
}
