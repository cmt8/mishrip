//! Draw or mill cards and resolve changes to life with the same recipient rules.

use super::super::{Chain, Named, Rd, Tx, card_type};
use super::Link;
use card_model::{
    AffectZone, Amount, Calc, CardZone, EachPlayerAction, Effect, Measure, PlayerRef, Selector,
    TargetFilter, Who,
};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn draw_together(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("Defined");
        let who = PlayerRef::Target(self.shared_opponent(rd, chain)?);
        let amount = self.amount(rd.get("NumCards").unwrap_or("1"), chain)?;
        Some(Effect::Together(vec![
            Effect::Draw {
                who: PlayerRef::You,
                amount: amount.clone(),
            },
            Effect::Draw { who, amount },
        ]))
    }

    pub(super) fn everyone_draws(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("Defined");
        let text = rd.get("NumCards").unwrap_or("1");
        Some(if let Ok(n) = text.parse::<u32>() {
            Effect::EachPlayer(EachPlayerAction::Draw(n))
        } else {
            Effect::Draw {
                who: PlayerRef::Each,
                amount: self.amount(text, chain)?,
            }
        })
    }

    pub(super) fn draw_mill_or_life(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        link: Link<'_>,
    ) -> Option<ControlFlow<Effect, Effect>> {
        let Link {
            kind,
            triggered,
            root,
        } = link;
        let key = match api {
            "Draw" | "Mill" => "NumCards",
            _ => "LifeAmount",
        };
        // CR 608.2h. Untargeted recipients determined on
        // resolution, after all players may have responded.
        if api == "LoseLife"
            && !triggered
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && rd.rec.get("Defined") == Some("Player.Opponent+HasCardsInHand_Card_EQ0")
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::LoseLife {
                who: PlayerRef::EmptyHandOpponents,
                amount,
            }));
        }
        if api == "Draw"
            && !triggered
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && rd.rec.get("Defined") == Some("CardOwner")
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::Draw {
                who: PlayerRef::SourceOwner,
                amount,
            }));
        }
        // CR 508.5, 608.2h. The same defending player loses
        // life and supplies the graveyard at resolution.
        if api == "LoseLife"
            && triggered
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.trig.it_is_this
            && self.trig.it.contains(&"TriggeredAttacker")
            && self.trig.is_player("TriggeredDefendingPlayer")
            && rd.rec.get("Defined") == Some("TriggeredDefendingPlayer")
            && rd.rec.get("ValidTgts").is_none()
            && let Some(name) = rd.rec.get(key)
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|s| s == "Count$ValidGraveyard Card.DefenderCtrl")
        {
            rd.get("Defined");
            rd.get(key);
            self.svar(name)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::LoseLife {
                who: PlayerRef::DefendingPlayer,
                amount: Amount::PerPlayer(Box::new(Amount::CardsIn {
                    zone: CardZone::Graveyard,
                    cards: vec![Selector {
                        controller: Who::You,
                        ..Default::default()
                    }],
                })),
            }));
        }
        // CR 508.5, 608.2h. The defending player is fixed
        // on triggering. Count that player's cards now.
        if api == "LoseLife"
            && triggered
            && !self.in_effect
            && !self.in_delayed
            && self.trig.is_player("TriggeredDefendingPlayer")
            && rd.rec.get("Defined") == Some("TriggeredDefendingPlayer")
            && rd.rec.get("ValidTgts").is_none()
            && let Some(name) = rd.rec.get(key)
            && let Some(mark) = self.face.svars.get(name).and_then(|s| {
                s.strip_prefix("TriggeredDefendingPlayer$ValidExile Card.YouOwn+counters_GE1_")
            })
            && !mark.is_empty()
            && mark.chars().all(|c| c.is_ascii_uppercase() || c == '_')
        {
            rd.get("Defined");
            rd.get(key);
            self.svar(name)?;
            let kind = self.counter_kind(Some(mark))?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::LoseLife {
                who: PlayerRef::TriggeringPlayer,
                amount: Amount::PerPlayer(Box::new(Amount::OwnedExileWithCounter(kind))),
            }));
        }
        // D-1097. The Aura's current host supplies both
        // the player milling and the owner in the history.
        if api == "Mill"
            && triggered
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && matches!(
                self.enchant,
                Some("Player" | "Opponent" | "Player.Opponent")
            )
            && rd.rec.get("Defined") == Some("Player.EnchantedBy")
            && rd.rec.get("ValidTgts").is_none()
        {
            rd.get("Defined");
            let number = rd.get(key).unwrap_or("1");
            let amount = if self.face.svars.get(number).is_some_and(|v| {
                v == "Count$ThisTurnEntered_Graveyard_Card.EnchantedPlayerOwn+!token"
            }) {
                self.svar(number)?;
                Amount::PerPlayer(Box::new(Amount::EnteredThisTurn {
                    to: AffectZone::Graveyard,
                    from: None,
                    what: vec![Selector {
                        owner: Who::You,
                        token: Some(false),
                        ..Selector::default()
                    }],
                }))
            } else {
                self.amount(number, chain)?
            };
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::Mill {
                who: PlayerRef::AuraPlayer,
                amount,
            }));
        }
        // D-876. Ownership is independent of who controls
        // the entrant or this ability at resolution.
        if api == "LoseLife"
            && triggered
            && self.trig.entered
            && matches!(self.trig.named("TriggeredCard"), Some(Named::It))
            && rd.rec.get("Defined") == Some("TriggeredCardOwner")
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::LoseLife {
                who: PlayerRef::EnteringOwner,
                amount,
            }));
        }
        // D-1794. This is the owner at death, independent
        // of control and of the new graveyard object.
        if api == "LoseLife"
            && triggered
            && self.trig.died
            && self.trig.named("TriggeredCard") == Some(Named::It)
            && rd.rec.get("Defined") == Some("TriggeredCardOwner")
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::LoseLife {
                who: PlayerRef::DepartedOwner,
                amount,
            }));
        }
        // CR 119.3, 608.2i. A single batch for both
        // players using this event's damage amount.
        if api == "GainLife"
            && triggered
            && self.trig.combat_source
            && self.trig.is_player("TriggeredTarget")
            && !self.trig.player_is_you
            && self.trig.named("TriggeredSource").is_some()
            && rd.rec.get("Defined") == Some("You & TriggeredTarget")
        {
            rd.get("Defined");
            let amount = rd.get(key).and_then(|n| self.amount(n, chain));
            rd.finish(&mut self.blockers);
            return amount
                .map(|amount| Effect::GainLife {
                    who: PlayerRef::YouAndTriggeringPlayer,
                    amount,
                })
                .map(Break);
        }
        // CR 108.3, 603.10a. The owner of the departed
        // object need not be this ability's controller.
        if triggered
            && self.trig.died_self
            && matches!(
                (api, rd.rec.get("Defined")),
                ("Draw", Some("TriggeredCardOwner")) | ("LoseLife", Some("NonTriggeredCardOwner"))
            )
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key)?, chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(if api == "Draw" {
                Effect::Draw {
                    who: PlayerRef::DepartedOwner,
                    amount,
                }
            } else {
                Effect::LoseLife {
                    who: PlayerRef::ExceptDepartedOwner,
                    amount,
                }
            }));
        }
        // CR 603.10a, 608.2h. Use the controller of this
        // death's subject, even for a stolen creature.
        if triggered
            && self.trig.died
            && self.trig.named("TriggeredCard") == Some(Named::It)
            && matches!(api, "Draw" | "GainLife" | "LoseLife")
            && rd.rec.get("Defined") == Some("Player.OpponentOf TriggeredCardController")
        {
            rd.get("Defined");
            let amount = rd
                .get(key)
                .unwrap_or("1")
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0);
            rd.finish(&mut self.blockers);
            let Some(n) = amount else {
                self.block("departed controller's opponents require a fixed count");
                return None;
            };
            let who = PlayerRef::OpponentsOfDepartedController;
            let amount = Amount::Fixed(n);
            return Some(Break(match api {
                "Draw" => Effect::Draw { who, amount },
                "GainLife" => Effect::GainLife { who, amount },
                _ => Effect::LoseLife { who, amount },
            }));
        }
        // D-1149. Each opponent of the caster chooses independently.
        if api == "Draw"
            && triggered
            && self.trig.spell
            && rd.rec.get("Defined") == Some("TriggeredCardOpponent")
            && rd.rec.get("OptionalDecider") == Some("True")
            && rd.rec.get(key) == Some("1")
        {
            rd.get("Defined");
            rd.get("OptionalDecider");
            rd.get(key);
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::EachMayDrawExceptCaster));
        }
        // CR 601.2i. The player who cast the triggering spell
        // is excluded even if the spell has since left the stack.
        if api == "Draw"
            && triggered
            && self.trig.spell
            && rd.rec.get("Defined") == Some("NonTriggeredCardController")
        {
            rd.get("Defined");
            let count = rd
                .get(key)
                .unwrap_or("1")
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0);
            rd.finish(&mut self.blockers);
            let Some(n) = count else {
                self.block("Draw:each other player needs a fixed count");
                return None;
            };
            return Some(Break(Effect::Draw {
                who: PlayerRef::ExceptCaster,
                amount: Amount::Fixed(n),
            }));
        }
        // D-1102. The active player was recorded at the
        // start of the step, before this Aura could leave.
        if api == "Draw"
            && triggered
            && self.trig.is_player("TriggeredPlayer")
            && self.trig.phase == Some(card_model::PhaseBoundary::FirstEnd)
            && !self.trig.player_is_you
            && rd.rec.get("Defined") == Some("TriggeredPlayer & You")
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain)?;
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::Draw {
                who: PlayerRef::YouAndTriggeringPlayer,
                amount,
            }));
        }
        // CR 608.2h. Read the controllers of the group on
        // resolution, independently of the players damaged.
        if api == "Draw"
            && root
            && triggered
            && self.trig.players == ["TriggeredSourcesController"]
            && rd.rec.get("Defined") == Some("TriggeredSourcesController & You")
        {
            rd.get("Defined");
            let Some(count @ 1..) = rd.get(key).unwrap_or("1").parse::<u32>().ok() else {
                self.block("Draw:expected a fixed joint draw count");
                return None;
            };
            rd.finish(&mut self.blockers);
            return Some(Break(Effect::DrawWithDamageControllers(count)));
        }
        // D-195. A joint draw by you and the player dealt
        // combat damage. As below, count once and draw in APNAP order.
        if api == "Draw"
            && rd.rec.get("Defined") == Some("You & TriggeredTarget")
            && triggered
            && self.trig.combat_source
            && self.trig.is_player("TriggeredTarget")
            && matches!(self.trig.named("TriggeredSource"), Some(Named::This))
            && !self.trig.player_is_you
        {
            rd.get("Defined");
            let amount = self.amount(rd.get(key).unwrap_or("1"), chain);
            rd.finish(&mut self.blockers);
            return amount
                .map(|amount| Effect::Draw {
                    who: PlayerRef::YouAndTriggeringPlayer,
                    amount,
                })
                .map(Break);
        }
        // D-1164. Read the recipient of this combat damage
        // again, using the same threshold as the condition.
        let (who, amount) = if api == "LoseLife"
            && let Some(n) = self.trig.recipient_life_limit
            && self.trig.is_player("TriggeredTarget")
            && rd.rec.get("Defined") == Some("TriggeredTarget")
        {
            rd.get("Defined");
            let (base, limit) = self
                .svar(rd.get(key)?)?
                .strip_prefix("SVar$")?
                .split_once("/NMinus.")?;
            if self.svar(base) != Some("TriggeredTarget$LifeLostThisTurn")
                || limit.parse::<u32>() != Ok(n)
            {
                self.block("life loss requires the same recipient and threshold");
                return None;
            }
            (
                PlayerRef::TriggeringPlayer,
                Amount::TriggeringPlayerLifeShortfall(n),
            )
        // D-1163. The player supplies the history. Defined You
        // can independently make this ability's controller draw.
        } else if let Some(name) = rd.rec.get(key)
            && let Some(
                history @ ("TargetedPlayer$DamageThisTurn"
                | "TargetedPlayer$LifeLostThisTurn"
                | "TargetedPlayer$CardsDiscardedThisTurn"),
            ) = self.face.svars.get(name).map(String::as_str)
            && ((api == "Draw"
                && rd.rec.get("Defined") == Some("You")
                && matches!(
                    history,
                    "TargetedPlayer$DamageThisTurn" | "TargetedPlayer$CardsDiscardedThisTurn"
                ))
                || (api == "LoseLife" && rd.rec.get("Defined").is_none()))
            && chain.targets.is_empty()
            && matches!(
                rd.rec.get("ValidTgts"),
                Some("Player" | "Opponent" | "Player.Opponent")
            )
            && rd.rec.get("TargetMin").unwrap_or("1") == "1"
            && rd.rec.get("TargetMax").unwrap_or("1") == "1"
            && rd.rec.get("Upto").is_none()
        {
            let amount = match history {
                "TargetedPlayer$DamageThisTurn" => Amount::TargetPlayerDamage,
                "TargetedPlayer$CardsDiscardedThisTurn" => Amount::TargetPlayerDiscards,
                _ => Amount::TargetPlayerLifeLost,
            };
            self.svar(rd.get(key)?)?;
            let slot = self.target_slots(rd, chain, false)?;
            chain.refers_to_targets.set(true);
            if api == "Draw" {
                rd.get("Defined");
                (PlayerRef::You, amount)
            } else {
                (PlayerRef::Target(slot), amount)
            }
        } else if matches!(api, "Draw" | "LoseLife")
            && triggered
            && self.trig.direct_attack == Some(Who::Opponent)
            && rd.rec.get("Defined") == Some("TriggeredAttackingPlayer & You")
            && rd.rec.get("Upto").is_none()
            && rd.rec.get("OptionalDecider").is_none()
        {
            rd.get("Defined");
            let n = rd
                .get(key)
                .unwrap_or("1")
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)?;
            (PlayerRef::YouAndTriggeringPlayer, Amount::Fixed(n))
        } else if api == "Draw"
            && triggered
            && self.trig.died
            && self.trig.it_is_this
            && rd.rec.get("Defined") == Some("TriggeredCardController")
            && rd.rec.get("ValidTgts") == Some("Player")
            && rd
                .rec
                .get(key)
                .and_then(|n| self.face.svars.get(n))
                .is_some_and(|s| s.starts_with("TargetedPlayer$ValidGraveyard "))
        {
            // The controller of this dying permanent draws.
            // The player target supplies the graveyard only.
            rd.get("Defined");
            self.target_slots(rd, chain, false)?;
            let count = self.amount(rd.get(key)?, chain)?;
            (PlayerRef::You, count)
        } else if matches!(api, "Draw" | "GainLife")
            && rd.rec.get("Defined") == Some("You")
            && rd.rec.get("ValidTgts").is_some()
        {
            (PlayerRef::You, self.count_for_controller(rd, chain, key)?)
        } else {
            let slot = self.target(rd, chain, false);
            let who = match slot {
                Some(i) => Some(PlayerRef::Target(i)),
                None => self.player(rd, chain, triggered),
            };
            let number = rd.get(key).unwrap_or("1");
            // D-1405. Preserve the exponent through resolution.
            let amount = if api == "Draw"
                && root
                && kind == "SP"
                && self.has_x_cost
                && !triggered
                && !self.in_effect
                && rd.rec.get("Upto").is_none()
                && rd.rec.get("SubAbility").is_none()
                && rd.rec.get("OptionalDecider").is_none()
                && self
                    .face
                    .svars
                    .get(number)
                    .is_some_and(|n| n == "Number$2/Pow.X")
                && self.svar("X") == Some("Count$xPaid")
            {
                self.svar(number)?;
                Some(Amount::Calc(Box::new(Amount::X), Calc::TwoToPower))
            } else if api == "Draw"
                && triggered
                && self.trig.entered
                && self.trig.it_is_this
                && self.granting == 0
                && !self.in_effect
                && !self.in_delayed
                && who == Some(PlayerRef::You)
                && rd.rec.get("Upto").is_none()
                && matches!(
                    self.enchant,
                    Some("Creature" | "Creature.YouCtrl" | "Creature.OppCtrl")
                )
                && let Some(kind) = self
                    .face
                    .svars
                    .get(number)
                    .and_then(|v| v.strip_prefix("Count$Valid "))
                    .and_then(|v| v.strip_suffix(".tapped+ControlledBy Player.EnchantedController"))
                    .and_then(card_type)
            {
                self.svar(number)?;
                Some(Amount::TappedByHostController(kind))
            // D-805. CR 608.2c,h. Count at this draw, after
            // earlier instructions and independent of X.
            } else if api == "Draw"
                && triggered
                && who == Some(PlayerRef::You)
                && let Some((limit, hand)) = self
                    .face
                    .svars
                    .get(number)
                    .and_then(|v| v.strip_prefix("Number$"))
                    .and_then(|v| v.split_once("/Minus."))
                && let Ok(n) = limit.parse::<u32>()
                && matches!(
                    self.face.svars.get(hand).map(String::as_str),
                    Some("Count$ValidHand Card.YouOwn" | "Count$CardsInYourHand")
                )
            {
                self.svar(number)?;
                self.svar(hand)?;
                Some(Amount::Calc(
                    Box::new(Amount::HandOf(PlayerRef::You)),
                    Calc::From(n),
                ))
            } else if api == "GainLife"
                && who == Some(PlayerRef::Target(0))
                && self.face.svars.get(number).is_some_and(|v| {
                    v == "Count$Valid Creature.TargetedPlayerCtrl$GreatestCardPower"
                })
            {
                self.svar(number)?;
                chain.refers_to_targets.set(true);
                Some(Amount::ForTargetedPlayer(Box::new(Amount::Greatest {
                    of: self.selector("Creature.YouCtrl")?,
                    what: Measure::Power,
                })))
            } else {
                self.amount(number, chain)
            };
            (who?, amount?)
        };
        // D-630, D-2493. DrawEffect uses both descriptions only
        // to format the stack. The count comes from NumCards.
        if api == "Draw" {
            rd.get("IfDesc");
            rd.get("NumCardsDesc");
        }
        // "May draw up to N cards": the drawer chooses how many.
        let upto = api == "Draw" && rd.get("Upto").is_some();
        if upto && matches!(who, PlayerRef::Each | PlayerRef::EachOpponent) {
            self.block("param:Draw.Upto for several players");
            return None;
        }
        let e = match api {
            "Draw" if upto => Effect::DrawUpTo { who, amount },
            "Draw" => Effect::Draw { who, amount },
            "Mill" => {
                let mill = Effect::Mill { who, amount };
                match rd.get("Optional") {
                    None => mill,
                    // One instruction only. Further sub-abilities
                    // remain independent unless explicitly gated.
                    Some("True") if who == PlayerRef::You => Effect::May(Box::new(mill)),
                    Some(_) => {
                        self.block("param:Mill.Optional expects you and True");
                        return None;
                    }
                }
            }
            "GainLife" => Effect::GainLife { who, amount },
            _ => Effect::LoseLife { who, amount },
        };
        // "[They] may draw": Forge's draw asks the player who would draw, whatever
        // `OptionalDecider$` names. Compiled where it names that one player.
        Some(Continue(match (api, rd.get("OptionalDecider")) {
            (_, None) => e,
            // D-455. The single targeted opponent is the
            // drawer and decides only as this instruction resolves.
            ("Draw", Some("Opponent"))
                if let PlayerRef::Target(i) = who
                    && !upto
                    && rd.rec.get("ValidTgts") == Some("Opponent")
                    && chain.targets.get(i as usize) == Some(&TargetFilter::Opponent)
                    && chain.groups.is_empty()
                    && self.oracle_says("target opponent may draw") =>
            {
                Effect::PlayerMay {
                    who,
                    effect: Box::new(e),
                }
            }
            ("Draw", Some(name)) => {
                // Forge only asks whether the key is there.
                let decider = if name == "True" {
                    who
                } else {
                    self.one_player(name, chain, triggered, "param:Draw.OptionalDecider=")?
                };
                match who {
                    PlayerRef::You if decider == who => Effect::May(Box::new(e)),
                    PlayerRef::ControllerOf(_)
                    | PlayerRef::OwnerOf(_)
                    | PlayerRef::TriggeringController
                    | PlayerRef::TriggeringPlayer
                        if decider == who =>
                    {
                        Effect::PlayerMay {
                            who,
                            effect: Box::new(e),
                        }
                    }
                    _ => {
                        self.block("param:Draw.OptionalDecider not the drawer");
                        return None;
                    }
                }
            }
            (api, Some(_)) => {
                self.block(format!("param:{api}.OptionalDecider"));
                return None;
            }
        }))
    }
}
