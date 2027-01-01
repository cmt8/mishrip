//! Which creatures may block an attacker.

use super::super::{Alt, Rd, Tx, color, player_counter_kind, require_fields};
use card_model::{AbilityDef, Affected, CombatRule, Condition, Selector};

impl<'a> Tx<'a> {
    pub(super) fn block_restriction(&mut self, rd: &Rd<'a>, animated: bool) -> Option<AbilityDef> {
        let rec = rd.rec;

        let (attacker, blocker) = (rd.get("ValidAttacker"), rd.get("ValidBlocker"));
        let is_self = |f: &str| matches!(f, "Card.Self" | "Creature.Self");
        let source = |f: &str| {
            matches!(
                f,
                "Card.EffectSource" | "Creature.EffectSource" | "Permanent.EffectSource"
            )
        };
        match (attacker, blocker) {
            (Some(a), None)
                if is_self(a)
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && !animated
                    && self.permanent()
                    && let Some(defender) = rec.get("ValidDefender")
                    && let Some(kind) = player_counter_kind(
                        defender.strip_prefix("Player.Condition Counters."),
                    ) =>
            {
                require_fields(
                    rec,
                    &[
                        ("Mode", "CantBlockBy"),
                        ("ValidAttacker", a),
                        ("ValidDefender", defender),
                    ],
                )?;
                rd.get("ValidDefender");
                Some(AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule: CombatRule::CantBeBlockedIfDefenderHasCounter(kind),
                })
            }
            // D-1878. The prospective blocker already
            // identifies one attacker. No other attacker
            // means exactly one creature is attacking now.
            (
                Some(a @ ("Creature.EnchantedBy+attacking" | "Creature.EquippedBy+attacking")),
                by,
            ) if !self.in_effect && self.granting == 0 => {
                let except = match a {
                    "Creature.EnchantedBy+attacking" if self.enchant == Some("Creature") => {
                        "Creature.attacking+!EnchantedBy"
                    }
                    "Creature.EquippedBy+attacking" if self.equipment => {
                        "Creature.attacking+!EquippedBy"
                    }
                    _ => return None,
                };
                if rd.get("IsPresent") != Some(except) || rd.get("PresentCompare") != Some("EQ0") {
                    self.block("static:expected no other attacking creature");
                    return None;
                }
                Some(AbilityDef::CombatRule {
                    affected: Affected::Enchanted,
                    rule: CombatRule::CantBeBlockedIf {
                        by: match by {
                            None => None,
                            Some(filter) => Some(self.permanent_selector(filter)?),
                        },
                        test: Box::new(Condition::one_attacking_creature()),
                    },
                })
            }
            // D-784, CR 509.1b. No qualification of the
            // attacker, only the creature declared as blocker.
            (Some("Creature"), Some("Creature.OppCtrl+cmcEven")) if !self.in_effect => {
                let mut blockers = self.permanent_selector("Creature.OppCtrl")?;
                blockers.mana_test = Some(card_model::ManaTest::EvenValue);
                Some(AbilityDef::CombatRule {
                    affected: Affected::All(blockers),
                    rule: CombatRule::CantBlock,
                })
            }
            // CR 509.1a–b. Only the defending player's
            // creatures can block, so a creature blocking
            // one you control is necessarily not yours.
            (
                Some(a),
                Some(
                    b @ ("Creature.powerLTX" | "Creature.powerGTX" | "Creature.powerLTY"
                    | "Creature.powerGTY"),
                ),
            ) if is_self(a) && self.power_is_source(if b.ends_with('Y') { "Y" } else { "X" }) => {
                Some(AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule: CombatRule::CantBeBlockedByPower {
                        greater: b.starts_with("Creature.powerGT"),
                    },
                })
            }
            (Some("Creature.YouCtrl"), Some("Creature.YouDontCtrl+powerLTX"))
                if self.power_is_source("X") =>
            {
                Some(AbilityDef::CombatRule {
                    affected: self.affected("Creature.YouCtrl")?,
                    rule: CombatRule::CantBeBlockedByPower { greater: false },
                })
            }
            (Some("Creature.powerGTX"), Some(b)) if is_self(b) && self.power_is_source("X") => {
                Some(AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule: CombatRule::CantBlockStronger,
                })
            }
            // "[Those] can't block this creature" — in an effect object, whose
            // source "this creature" is.
            (Some(a), Some(b)) if self.in_effect && source(a) => {
                let affected = self.affected(b);
                Some(AbilityDef::CombatRule {
                    affected: affected?,
                    rule: CombatRule::CantBlockSource,
                })
            }
            // "This can't block [those attackers]."
            (Some(a), Some(b)) if is_self(b) && !is_self(a) => {
                let sel = self.selector(a)?;
                Some(AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule: CombatRule::CantBlockAttackers(sel),
                })
            }
            // CR 509.1b. This rule is tested only when
            // considering a blocker of the attacking creature.
            (Some(a), by)
                if !self.in_effect
                    && !a.contains(',')
                    && let Some(props) = a.strip_prefix("Card.Self+") =>
            {
                let test = if props == "attacking" {
                    self.static_condition(rd)?
                } else {
                    let what = self.selector(&format!("Card.{props}"))?;
                    if what == Selector::default()
                        || what.other
                        || what.noted.is_some()
                        || (what.attacking == Some(true) && what.blocking == Some(true))
                    {
                        self.block("static:CantBlockBy-Self");
                        return None;
                    }
                    Some(Condition::SourceMatches {
                        what,
                        or_control: None,
                    })
                };
                let by = match by {
                    None => None,
                    Some(b) => Some(self.permanent_selector(b)?),
                };
                if !matches!(rd.get("Secondary"), None | Some("True" | "False")) {
                    self.block("static:CantBlockBy-Secondary");
                    return None;
                }
                Some(AbilityDef::CombatRule {
                    affected: Affected::This,
                    rule: match test {
                        Some(c) => CombatRule::CantBeBlockedIf {
                            by,
                            test: Box::new(c),
                        },
                        None => CombatRule::CantBeBlocked { by },
                    },
                })
            }
            // "[It] can't be blocked [by those]."
            (Some(a), by) => {
                // D-1105, D-1858. Check the current host and
                // its characteristics when declaring blockers.
                let aura = self.enchant == Some("Creature")
                    && a.strip_prefix("Creature.EnchantedBy+")
                        .and_then(color)
                        .is_some();
                let equipment = self.equipment
                    && a.strip_prefix("Creature.EquippedBy+powerLE")
                        .is_some_and(|n| n.parse::<i32>().is_ok());
                let affected = if aura || equipment {
                    let Alt::Sel(host) = self.attachment_alt(a)? else {
                        return None;
                    };
                    Affected::All(host)
                } else {
                    self.affected(a)?
                };
                let by = match by {
                    None => None,
                    Some(b) => Some(self.permanent_selector(b)?),
                };
                let rule = if let Some(filter) = rd.rec.get("IsPresent")
                    && filter.contains("DefenderCtrl")
                    && !self.in_effect
                {
                    self.defender_controls(rd, filter, by)?
                } else {
                    match self.combat_condition(rd)? {
                        Some(test) => CombatRule::CantBeBlockedIf {
                            by,
                            test: Box::new(test),
                        },
                        None => CombatRule::CantBeBlocked { by },
                    }
                };
                Some(AbilityDef::CombatRule { affected, rule })
            }
            (None, _) => {
                self.block("static:CantBlockBy-who");
                None
            }
        }
    }
}
