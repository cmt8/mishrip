//! Read mana produced while an effect resolves, including restrictions and riders.

use super::super::{Chain, Rd, Tx};
use card_model::{Amount, Calc, Color, Effect, ManaType, PlayerRef};

impl<'a> Tx<'a> {
    pub(super) fn mana_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let letter = |w: &str| match w {
            "W" => Some(ManaType::White),
            "U" => Some(ManaType::Blue),
            "B" => Some(ManaType::Black),
            "R" => Some(ManaType::Red),
            "G" => Some(ManaType::Green),
            "C" => Some(ManaType::Colorless),
            _ => None,
        };
        let words: Vec<&str> = rd
            .get("Produced")
            .unwrap_or("")
            .split_whitespace()
            .collect();
        let (who, amount) =
            if rd.rec.get("Defined") == Some("You") && rd.rec.get("ValidTgts").is_some() {
                (
                    PlayerRef::You,
                    self.count_for_controller(rd, chain, "Amount")?,
                )
            } else {
                let amount_text = rd.get("Amount").unwrap_or("1");
                let who = if (rd.rec.get("Defined") == Some("Targeted")
                    || (kind == "AB" && rd.rec.get("Defined").is_none()))
                    && rd.rec.get("ValidTgts").is_some()
                {
                    if !chain.targets.is_empty()
                        || rd.rec.get("TargetMin").unwrap_or("1") != "1"
                        || rd.rec.get("TargetMax").unwrap_or("1") != "1"
                        || !matches!(
                            rd.rec.get("ValidTgts"),
                            Some("Player" | "Opponent" | "Player.Opponent")
                        )
                    {
                        self.block("Mana:Targeted needs one player");
                        return None;
                    }
                    rd.get("Defined");
                    chain.refers_to_targets.set(true);
                    self.target_slots(rd, chain, false).map(PlayerRef::Target)
                } else {
                    self.player(rd, chain, triggered)
                };
                let amount = self.amount(amount_text, chain);
                (who?, amount?)
            };
        let colors: Vec<ManaType> = Color::ALL.into_iter().map(ManaType::from_color).collect();
        let add = match words.as_slice() {
            ["Any"]
                if matches!(who, PlayerRef::Target(_)) && rd.rec.get("Chooser") == Some("You") =>
            {
                rd.get("Chooser");
                Effect::ChooseManaFor { who, amount }
            }
            ["Any"] => Effect::AddManaOf {
                who,
                of: colors,
                amount,
            },
            ["Combo", rest @ ..] if !rest.is_empty() => {
                let of: Option<Vec<ManaType>> = match rest {
                    ["Any"] => Some(colors),
                    _ => rest.iter().map(|w| letter(w)).collect(),
                };
                match of {
                    Some(of) if of.len() > 1 && amount == Amount::Fixed(1) => {
                        Effect::AddManaOf { who, of, amount }
                    }
                    Some(of) if of.len() > 1 => Effect::AddManaCombination { who, of, amount },
                    _ => {
                        self.block("Mana:produced");
                        return None;
                    }
                }
            }
            [_, ..] => match words.iter().map(|w| letter(w)).collect::<Option<Vec<_>>>() {
                Some(all) => {
                    // Each type once, as many times as it is listed.
                    let mut parts: Vec<Effect> = Vec::new();
                    for t in ManaType::ALL {
                        let n = all.iter().filter(|x| **x == t).count() as u32;
                        if n == 0 {
                            continue;
                        }
                        let amount = match (&amount, n) {
                            (a, 1) => a.clone(),
                            (Amount::Fixed(k), n) => Amount::Fixed(k * n),
                            (a, n) => Amount::Calc(Box::new(a.clone()), Calc::Times(n)),
                        };
                        parts.push(Effect::AddMana {
                            who,
                            mana: t,
                            amount,
                        });
                    }
                    if parts.len() == 1 {
                        parts.remove(0)
                    } else {
                        Effect::Seq(parts)
                    }
                }
                None => {
                    self.block("Mana:produced");
                    return None;
                }
            },
            [] => {
                self.block("Mana:produced");
                return None;
            }
        };
        // CR 605.1a, 608.2d. An already targeted activation uses
        // the stack. Only this mana instruction is optional, inside
        // any resolution condition and after earlier instructions.
        if kind == "DB"
            && !triggered
            && !self.in_spell
            && !chain.targets.is_empty()
            && rd.rec.get("ValidTgts").is_none()
            && rd.rec.get("Optional") == Some("True")
            && matches!(
                add,
                Effect::AddMana {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1..),
                    ..
                }
            )
        {
            rd.get("Optional");
            return Some(Effect::May(Box::new(add)));
        }
        Some(match rd.get("PersistentMana") {
            None if triggered
                && self.trig.amount == Some("TriggerObjectsAttackers$Amount")
                && self.trig.direct_attack.is_none()
                && rec.head() == Some(("DB", "Mana"))
                && matches!(
                    add,
                    Effect::AddMana {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1..),
                        ..
                    }
                )
                && rd.rec.get("CombatMana") == Some("True") =>
            {
                rd.get("CombatMana");
                Effect::PersistentMana(Box::new(card_model::PersistentMana {
                    add,
                    spend: None,
                    empties_normally: false,
                    until_combat_end: true,
                }))
            }
            // CR 106.6. Retention and restrictions are independent.
            None if who == PlayerRef::You
                && matches!(rec.head(), Some(("AB" | "SP" | "DB", "Mana")))
                && let Some(text) = rd.rec.get("RestrictValid")
                && (text == "Activated"
                    || text.split(',').all(|part| {
                        part.trim()
                            .strip_prefix("Spell.")
                            .is_some_and(|kind| !kind.is_empty() && !kind.contains(['+', '.']))
                    })) =>
            {
                let spend = Some(self.mana_restriction(rd.get("RestrictValid")?)?);
                Effect::PersistentMana(Box::new(card_model::PersistentMana {
                    add,
                    spend,
                    empties_normally: true,
                    until_combat_end: false,
                }))
            }
            None => add,
            Some("True")
                if who == PlayerRef::You
                    && (triggered
                        || (self.in_spell
                            && (rec.head() == Some(("SP", "Mana"))
                                || (rec.head() == Some(("DB", "Mana"))
                                    && matches!(
                                        &add,
                                        Effect::AddMana {
                                            amount: Amount::CastSnowMana,
                                            ..
                                        }
                                    )))
                            && rd.rec.get("RestrictValid").is_none())) =>
            {
                let spend = match rd.get("RestrictValid") {
                    None => None,
                    Some(t @ ("Spell" | "CantCastNonArtifactSpells")) => {
                        Some(self.mana_restriction(t)?)
                    }
                    Some(_) => {
                        self.block("Mana:persistent mana spending restriction");
                        return None;
                    }
                };
                Effect::PersistentMana(Box::new(card_model::PersistentMana {
                    add,
                    spend,
                    empties_normally: false,
                    until_combat_end: false,
                }))
            }
            Some(_) => {
                self.block("Mana:persistent mana requires a controller trigger or spell");
                return None;
            }
        })
    }
}
