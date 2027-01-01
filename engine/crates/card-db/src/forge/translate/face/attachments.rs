//! Enchant, reconfigure and equip.

use super::super::{Alt, Tx, merge_bare, reconfigure_prices};
use super::PrintedFace;
use card_model::{AbilityDef, Amount, AttachmentFilter, CardType, Selector, TargetFilter, Who};

impl PrintedFace {
    pub(super) fn attachment_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        // `Enchant:<what>[:<description>]` (CR 702.5): what the Aura targets as a spell and
        // may be attached to. It is printed first.
        if let Some(rest) = k.strip_prefix("Enchant:") {
            let what = rest.split(':').next().unwrap_or(rest).trim();
            let filter = match what {
                _ if tx.enchant.is_some() => None,
                "Creature" => Some(TargetFilter::Creature),
                "Creature.EnchantedBy Aura.Other" => {
                    Some(TargetFilter::Permanent(vec![Selector {
                        types: vec![CardType::Creature],
                        attachment: Some(AttachmentFilter::EnchantedBy {
                            other: true,
                            controller: Who::Any,
                        }),
                        ..Selector::default()
                    }]))
                }
                "Creature.inZoneGraveyard" => Some(TargetFilter::graveyard_creature()),
                "Player" => Some(TargetFilter::Player),
                "Opponent" | "Player.Opponent" => Some(TargetFilter::Opponent),
                // "Enchant land", "enchant creature you control", "enchant permanent".
                _ => {
                    let saved = tx.blockers.clone();
                    let sels: Option<Vec<Selector>> = tx.alts(what).and_then(|alts| {
                        alts.into_iter()
                            .map(|a| match a {
                                Alt::Sel(s) => Some(s),
                                Alt::This | Alt::ThisWith(_) => None,
                            })
                            .collect()
                    });
                    // The filter's own blockers say less than "this Aura's enchant".
                    tx.blockers = saved;
                    sels.map(|s| TargetFilter::Permanent(merge_bare(s)))
                }
            };
            match filter {
                Some(f) => {
                    tx.enchant = Some(what);
                    self.abilities.push((0, AbilityDef::Enchant(f)));
                }
                None => {
                    tx.block(format!("enchant:{what}"));
                    tx.enchant.get_or_insert(what);
                }
            }
            return true;
        }
        // CR 702.151a. Extra cost fields name a second way to pay.
        if let Some(rest) = k.strip_prefix("Reconfigure:") {
            if tx.equipment
                && tx.permanent()
                && let Some(pair) = reconfigure_prices(rest, face.oracle.as_deref())
            {
                self.equips.extend(pair);
            } else {
                tx.block("kw:Reconfigure needs Equipment and matching fixed mana or alternative energy costs");
            }
            return true;
        }
        // `Equip:<cost>[:<valid>:<description>[:<extra>[:<extra text>]]][:Flavor <word>]`
        // (Forge's `CardFactoryUtil`). CR 702.6a: "[cost]: Attach this permanent to target
        // creature you control. Activate only as a sorcery." CR 702.6c: "equip [quality]
        // creature" targets only a creature you control with the quality. Each
        // equip ability is one of these (702.6d). A discount applies only to the
        // equip ability that specifies it.
        if let Some(rest) = k.strip_prefix("Equip:") {
            // CR 207.2d: a flavor word has no rules meaning.
            let rest = rest.split_once(":Flavor ").map_or(rest, |(r, _)| r);
            let mut fields = rest.split(':');
            let cost_text = fields.next().unwrap_or_default();
            let valid = fields.next().filter(|v| !v.is_empty());
            let _description = fields.next();
            let extra = fields.next().filter(|v| !v.is_empty());
            let extra_description = fields.next();
            if fields.next().is_some() || (extra.is_none() && extra_description.is_some()) {
                tx.block("kw:Equip extra fields");
                return true;
            }
            let modifier = match extra {
                None => None,
                Some(field)
                    if let Some(key) = field.strip_prefix("ReduceCost$ ")
                        && tx.face.svars.contains_key(key) =>
                {
                    // CR 602.2b. Like an ordinary activation, but the
                    // targeted creature is known before fixing this price.
                    use card_model::ActivationCut;
                    let cut = match tx.svar(key) {
                        Some("Targeted$CardNumColors") => Some(ActivationCut::EquipTargetColors),
                        Some("Targeted$CardPower") => Some(ActivationCut::EquipTargetPower),
                        Some(s)
                            if let Some(k) = s.strip_prefix("Targeted$CardCounters.")
                                && !k.is_empty() =>
                        {
                            tx.counter_kind(Some(k))
                                .map(ActivationCut::EquipTargetCounters)
                        }
                        Some(s) if s.starts_with("Count$") => tx
                            .expr(key)
                            .filter(Amount::stands_alone)
                            .map(|a| ActivationCut::Count(Box::new(a))),
                        _ => None,
                    };
                    if cut.is_none() {
                        tx.block("kw:Equip ReduceCost");
                        return true;
                    }
                    cut
                }
                Some(field)
                    if let Some(text) = field.strip_prefix("AlternateCost$ ")
                        && extra_description.is_none()
                        && !text.is_empty()
                        && !text.contains('|') =>
                {
                    let Some(other) = tx.cost(text) else {
                        return true;
                    };
                    Some(card_model::ActivationCut::EquipAlternative(Box::new(other)))
                }
                Some(field) => {
                    let key = field.split('$').next().unwrap_or(field).trim();
                    tx.block(format!("kw:Equip {key}"));
                    return true;
                }
            };
            if let Some(mut equip) = tx.equip_ability(cost_text, valid) {
                if let AbilityDef::Activated { reduce, .. } = &mut equip {
                    *reduce = modifier;
                }
                self.equips.push(equip);
            }
            return true;
        }
        false
    }
}
