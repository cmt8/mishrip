//! Alternative and additional costs with their printed conditions.

use super::super::{Tx, greatest_commander_in_play_or_command, mana_cost, printed_keyword_cost};
use super::PrintedFace;
use card_model::{AbilityDef, AltCost, AltKind, Cost, CostChoice, ManaCost, TargetFilter};

impl PrintedFace {
    pub(super) fn price_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        // A single mandatory additional cost, chosen on announcement.
        // Do not drop an unrecognized alternative, even if the rest work.
        if let Some(text) = k.strip_prefix("AlternateAdditionalCost:") {
            let before = tx.blockers.len();
            let options = text
                .split(':')
                .map(|t| {
                    if let Some(filter) = t
                        .strip_prefix("Reveal<1/")
                        .and_then(|s| s.strip_suffix('>'))
                    {
                        // D-1785. A trailing noun describes the choice, as
                        // in Reveal<1/Elf/Elf>. Don't treat a pseudo-type
                        // (the whole hand, this card) as a real selector.
                        let mut parts = filter.split('/');
                        let what = parts.next()?;
                        if what.is_empty()
                            || parts.next().is_some_and(str::is_empty)
                            || parts.next().is_some()
                            || !tx.oracle_reveals()
                            || matches!(what, "Hand" | "SameColor" | "CARDNAME" | "NICKNAME")
                        {
                            return None;
                        }
                        Some(Cost {
                            reveal_from_hand: Some(Box::new(CostChoice {
                                count: 1,
                                what: vec![tx.card_selector(what)?],
                            })),
                            ..Cost::default()
                        })
                    } else if t == "Forage" {
                        Some(Cost {
                            forage: true,
                            ..Default::default()
                        })
                    } else {
                        tx.cost(t)
                    }
                })
                .collect::<Option<Vec<_>>>();
            if let Some(options) = options {
                self.abilities
                    .push((0, AbilityDef::AdditionalCostChoice(options)));
            } else {
                tx.explained(before, "kw:AlternateAdditionalCost");
            }
            return true;
        }
        // CR 702.188a, 702.190a. A mana price and a return
        // are a single alternative cost, with no zone permission.
        if let Some((name @ ("Web-slinging" | "Sneak"), price)) = k.split_once(':') {
            if !price.contains(':')
                && !face.types.iter().any(|t| t == "Land")
                && let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && (name != "Sneak"
                    || printed_keyword_cost(face.oracle.as_deref(), name).as_ref() == Some(&mana))
            {
                let (kind, payment) = if name == "Sneak" {
                    (AltKind::Sneak, Cost::return_unblocked_creature())
                } else {
                    (AltKind::WebSlinging, Cost::return_tapped_creature())
                };
                self.equips.push(AbilityDef::AlternativeCost(AltCost {
                    kind,
                    cost: Cost {
                        mana: Some(mana),
                        return_to_hand: Some(payment),
                        ..Cost::default()
                    },
                    only_if: None,
                    own_mana: false,
                }));
            } else {
                tx.block(format!("kw:{name} requires a fixed mana price"));
            }
            return true;
        }
        // Alternative costs written as keywords, printed last (CR 702.34a flashback, 702.74a
        // evoke, 702.96a overload, 702.109a dash): `K:<name>:<cost>`.
        if let Some((name, text)) = k.split_once(':')
            && matches!(
                name,
                "Flashback"
                    | "Mayhem"
                    | "Evoke"
                    | "Overload"
                    | "Dash"
                    | "Blitz"
                    | "Warp"
                    | "Madness"
                    | "Miracle"
                    | "Harmonize"
                    | "Spectacle"
                    | "Freerunning"
                    | "Prowl"
                    | "Mutate"
                    | "Bestow"
            )
        {
            let before = tx.blockers.len();
            // D-2020. The final field is reminder text. Verify the
            // price and its scoped reduction independently from it.
            if name == "Flashback"
                && let Some((price, parameters)) = text.split_once(':')
                && let Some((variable, description)) = parameters
                    .strip_prefix("ReduceCost$ ")
                    .and_then(|rest| rest.split_once(':'))
                && !description.contains([':', '$', '|'])
                && !tx.has_x_cost
                && face
                    .types
                    .iter()
                    .any(|t| matches!(t.as_str(), "Instant" | "Sorcery"))
                && tx
                    .svar(variable)
                    .is_some_and(greatest_commander_in_play_or_command)
                && let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
            {
                self.equips.push(AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::CommanderReducedFlashback,
                    cost: Cost {
                        mana: Some(mana),
                        ..Cost::default()
                    },
                    only_if: None,
                    own_mana: false,
                }));
                return true;
            }
            if text.contains(':') {
                tx.block(format!("kw:{name} with parameters"));
                return true;
            }
            let cost = if matches!(
                name,
                "Harmonize" | "Bestow" | "Miracle" | "Mayhem" | "Blitz" | "Prowl" | "Mutate"
            ) || (name == "Freerunning" && !text.starts_with("Return<"))
                || (name == "Warp"
                    && tx.has_x_cost
                    && text.split_whitespace().any(|symbol| symbol == "X"))
            {
                // CR 107.3, 702.180a, 702.185a. The keyword gives
                // a mana price, including the spell's announced X.
                match mana_cost(text) {
                    Ok(Some(mana)) if !mana.symbols.is_empty() => Some(Cost {
                        mana: Some(mana),
                        ..Default::default()
                    }),
                    _ => {
                        tx.block(format!("kw:{name} mana cost"));
                        return true;
                    }
                }
            } else if name == "Flashback" && tx.has_x_cost && text.contains("ExileFromGrave<X/") {
                // CR 107.3b. This alternative price includes X.
                tx.spell_cost = true;
                let cost = tx.alt_cost_of(text);
                tx.spell_cost = false;
                cost
            } else {
                tx.alt_cost_of(text)
            };
            let kind = match name {
                "Flashback" => Some(AltKind::Flashback),
                "Mayhem" => {
                    if face.types.iter().any(|t| t == "Land") {
                        tx.block("kw:Mayhem price on land");
                        return true;
                    }
                    Some(AltKind::Mayhem)
                }
                "Harmonize" => Some(AltKind::Harmonize),
                "Spectacle" => Some(AltKind::Spectacle),
                "Freerunning" => Some(AltKind::Freerunning),
                "Prowl" => {
                    if !face.types.iter().any(|t| t == "Creature" || t == "Kindred")
                        || cost
                            .as_ref()
                            .and_then(|c| c.mana.as_ref())
                            .is_none_or(ManaCost::has_x)
                    {
                        tx.block(
                            "kw:Prowl requires a creature or kindred spell and fixed mana price",
                        );
                        return true;
                    }
                    Some(AltKind::Prowl(None))
                }
                "Mutate" => {
                    if !face.types.iter().any(|t| t == "Creature")
                        || cost
                            .as_ref()
                            .and_then(|c| c.mana.as_ref())
                            .is_none_or(ManaCost::has_x)
                    {
                        tx.block("kw:Mutate requires a creature spell and fixed mana price");
                        return true;
                    }
                    Some(AltKind::Mutate)
                }
                "Bestow" => {
                    if tx.enchant.replace("Creature").is_some() {
                        tx.block("kw:Bestow with another enchant restriction");
                        return true;
                    }
                    let enchant = tx.granted.len() as u16;
                    tx.granted.push(AbilityDef::Enchant(TargetFilter::Creature));
                    Some(AltKind::Bestow { enchant })
                }
                "Evoke" => Some(AltKind::Evoke),
                "Dash" => Some(AltKind::Dash {
                    end_step: tx.granted.len() as u16,
                }),
                "Blitz" => {
                    if !face.types.iter().any(|t| t == "Creature")
                        || face.types.iter().any(|t| t == "Land")
                        || cost
                            .as_ref()
                            .and_then(|c| c.mana.as_ref())
                            .is_none_or(ManaCost::has_x)
                    {
                        tx.block("kw:Blitz requires a creature and a fixed mana cost");
                        return true;
                    }
                    let dies = tx.granted.len() as u16;
                    tx.granted.push(card_model::draw_on_death());
                    let end_step = tx.granted.len() as u16;
                    tx.granted.push(card_model::sacrifice_at_end_step());
                    self.equips.push(card_model::blitz_grant(dies));
                    Some(AltKind::Blitz { end_step, dies })
                }
                "Miracle" => {
                    if face.types.iter().any(|t| t == "Land") {
                        tx.block("kw:Miracle on land");
                        return true;
                    }
                    let trigger = tx.granted.len() as u16;
                    tx.granted.push(card_model::miracle_trigger());
                    Some(AltKind::Miracle { trigger })
                }
                "Madness" => {
                    if face.types.iter().any(|t| t == "Land")
                        || text.trim().is_empty()
                        || text == "no cost"
                    {
                        tx.block("kw:Madness");
                        return true;
                    }
                    let trigger = tx.granted.len() as u16;
                    tx.granted.push(card_model::madness_trigger());
                    Some(AltKind::Madness { trigger })
                }
                "Warp" => {
                    if !tx.permanent()
                        || face.types.iter().any(|t| t == "Land")
                        || text.trim().is_empty()
                        || text == "no cost"
                    {
                        tx.block("kw:Warp");
                        return true;
                    }
                    let permission = tx.granted.len() as u16;
                    tx.granted.push(card_model::warp_permission());
                    let end = tx.granted.len() as u16;
                    tx.granted.push(card_model::warp_end(permission));
                    Some(AltKind::Warp { end, permission })
                }
                _ => tx.overloaded().map(AltKind::Overload),
            };
            match (cost, kind) {
                (Some(cost), Some(kind)) => {
                    if matches!(kind, AltKind::Dash { .. }) {
                        if cost.mana.as_ref().is_some_and(ManaCost::has_x) {
                            tx.block("kw:Dash variable cost");
                            return true;
                        }
                        tx.granted.push(card_model::dash_return());
                        self.equips.push(card_model::dash_haste());
                    }
                    // "When this permanent enters, if its evoke cost was paid, its
                    // controller sacrifices it."
                    if matches!(kind, AltKind::Evoke) {
                        self.equips.push(card_model::evoke_trigger());
                    }
                    self.equips.push(AbilityDef::AlternativeCost(AltCost {
                        kind,
                        cost,
                        only_if: None,
                        own_mana: false,
                    }));
                }
                _ => tx.explained(before, "keyword"),
            }
            return true;
        }
        false
    }
}
