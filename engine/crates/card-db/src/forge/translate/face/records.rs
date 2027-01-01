//! Spell, activation, trigger, static and replacement records in printed order.

use super::super::{OptionalPath, Rd, Tx, require_fields};
use super::PrintedFace;
use card_model::{AbilityDef, CardType, Color, Cost, PlayerRule, TriggerCause, Who};

impl PrintedFace {
    pub(super) fn actions<'a>(
        &mut self,
        tx: &mut Tx<'a>,
        paths: Option<&'a (OptionalPath, OptionalPath)>,
    ) -> bool {
        let face = tx.face;
        let named_cast_branch = if paths.is_none() {
            tx.named_cast_branch()
        } else {
            None
        };
        for (i, rec) in face.abilities.iter().enumerate() {
            if let Some(spell) = &named_cast_branch {
                self.abilities
                    .push((self.order.abilities[i], spell.clone()));
                continue;
            }
            let before = tx.blockers.len();
            // CR 608.3 (D-130). A permanent already resolves by entering the
            // battlefield. The explicit SP line can supply an additional cost
            // but no other instructions. Check the head against this very face.
            if let Some(("SP", api @ ("PermanentCreature" | "PermanentNoncreature"))) = rec.head() {
                if self.def.has_type(CardType::Creature)
                    && let Some(discount) = tx.nonland_sacrifice_discount(rec)
                {
                    self.abilities.push((self.order.abilities[i], discount));
                    continue;
                }
                let rd = Rd::new(rec, api);
                let text = rd.get("Cost");
                rd.finish(&mut tx.blockers);
                if !tx.permanent()
                    || self.def.has_type(CardType::Land)
                    || self.def.has_type(CardType::Creature) != (api == "PermanentCreature")
                    || face
                        .abilities
                        .iter()
                        .filter(|r| r.get("SP").is_some())
                        .count()
                        != 1
                {
                    tx.block("spell:permanent face");
                } else if let Some(cost) = text.and_then(|t| tx.additional_cost(t)) {
                    if cost != Cost::default() {
                        self.abilities
                            .push((self.order.abilities[i], AbilityDef::AdditionalCost(cost)));
                    }
                } else if text.is_none() {
                    tx.block("spell:permanent cost missing");
                } else {
                    tx.explained(before, "permanent spell cost");
                }
                continue;
            }
            let ability = match paths {
                Some((normal, promised)) => tx.optional_spell(normal, promised),
                None => tx.ability(rec),
            };
            match ability {
                Some(a) => {
                    // "As an additional cost…" is printed before what the spell does.
                    for extra in tx.additional.drain(..) {
                        self.abilities.push((self.order.abilities[i], extra));
                    }
                    self.abilities.push((self.order.abilities[i], a))
                }
                None => tx.explained(before, "ability"),
            }
        }

        named_cast_branch.is_some()
    }

    pub(super) fn other_records(&mut self, tx: &mut Tx<'_>, named_cast: bool) {
        let face = tx.face;
        // Merged ("Secondary") triggers stay at their first line's place.
        let combat_link = tx.linked_combat_exile();
        let bonus = tx.play_benefit();
        let shared = tx.shared_exile();
        let linked = tx
            .linked_creature_finality(&mut self.abilities)
            .or_else(|| tx.linked_counter_permission(&mut self.abilities));
        let play = tx.linked_play();
        let has_shared = shared.is_some() || linked.is_some() || play.is_some();
        if let Some((line, trigger, rule)) = &combat_link {
            self.abilities
                .push((self.order.triggers[0], trigger.clone()));
            self.abilities
                .push((self.order.statics[*line], rule.clone()));
        } else if let Some([entry, permission]) = play {
            self.abilities.push((self.order.triggers[0], entry));
            self.abilities.push((self.order.statics[0], permission));
        } else if let Some(permission) = linked {
            self.abilities.push((self.order.statics[0], permission));
        } else if let Some([first, permission, refill]) = shared {
            self.abilities.push((self.order.triggers[0], first));
            self.abilities.push((self.order.statics[0], permission));
            self.abilities.push((self.order.triggers[2], refill));
        } else if !self.pair_choice && !named_cast && bonus.is_none() {
            for (line, a) in tx.triggers() {
                self.abilities.push((self.order.triggers[line], a));
            }
        }
        // D-872. Both static lines were checked together and are
        // represented by the spell's one additional payment.
        let combined = self.abilities.iter().any(|(_, a)| {
            matches!(
                a,
                AbilityDef::ExileDiscount { .. } | AbilityDef::SacrificeNonlandDiscount
            )
        });
        // CR 903.8, 119.4. One mandatory substitution. Neither half
        // on its own represents a discount or a generic increase.
        let life_tax = if let [reduce, raise] = face.statics.as_slice() {
            require_fields(
                reduce,
                &[
                    ("Mode", "ReduceCost"),
                    ("ValidCard", "Card.Self+wasCastFromCommand"),
                    ("Type", "Spell"),
                    ("Amount", "X"),
                    ("EffectZone", "Stack"),
                ],
            )
            .is_some()
                && require_fields(
                    raise,
                    &[
                        ("Mode", "RaiseCost"),
                        ("ValidCard", "Card.Self+wasCastFromCommand"),
                        ("Type", "Spell"),
                        ("Cost", "PayLife<X>"),
                        ("EffectZone", "Stack"),
                        ("Secondary", "True"),
                    ],
                )
                .is_some()
                && tx.svar("X") == Some("Count$CommanderCastFromCommandZone/Times.2")
                && tx.oracle_says("pay 2 life that many times")
        } else {
            false
        };
        if life_tax {
            self.abilities
                .push((self.order.statics[0], AbilityDef::CommanderLifeTax));
        }
        for (i, rec) in face.statics.iter().enumerate() {
            if self.pair_choice && i < 3 {
                continue;
            }
            if combat_link.as_ref().is_some_and(|(line, _, _)| *line == i) {
                continue;
            }
            if combined || has_shared || life_tax {
                break;
            }
            if let Some((line, rule)) = &bonus
                && i == *line
            {
                self.abilities.push((self.order.statics[i], rule.clone()));
                continue;
            }
            // CR 702.170f. The grant supplies one plot cost. The
            // independent zone permission also covers printed plot.
            if rec.get("AddKeyword") == Some("Plot:CardManaCost")
                || rec.get("Mode") == Some("PlotZone")
            {
                let grant: &[(&str, &str)] = &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.TopLibrary+YouCtrl"),
                    ("AffectedZone", "Library"),
                    ("AddKeyword", "Plot:CardManaCost"),
                ];
                let permission: &[(&str, &str)] = &[
                    ("Mode", "PlotZone"),
                    ("ValidCard", "Card.TopLibrary+YouCtrl+nonLand"),
                ];
                let zone = rec.get("Mode") == Some("PlotZone");
                let (here, paired) = if zone {
                    (permission, grant)
                } else {
                    (grant, permission)
                };
                if !tx.permanent()
                    || require_fields(rec, here).is_none()
                    || !face
                        .statics
                        .iter()
                        .any(|other| require_fields(other, paired).is_some())
                {
                    tx.block("static:unsupported plot grant or zone permission");
                } else if zone {
                    self.abilities.push((
                        self.order.statics[i],
                        AbilityDef::PlayerRule {
                            who: Who::You,
                            rule: PlayerRule::PlotTop,
                            only_if: None,
                        },
                    ));
                }
                continue;
            }
            // D-2417. Explicit Oracle exception to CR 903.4. The card is
            // still all colors outside deck construction.
            if rec.get("CharacteristicDefining") == Some("False")
                && rec.get("SetColor") == Some("All")
            {
                if !tx.oracle_says("this ability doesn't affect its color identity")
                    || self.def.colors.is_some()
                    || require_fields(
                        rec,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", "Card.Self"),
                            ("EffectZone", "All"),
                            ("CharacteristicDefining", "False"),
                            ("SetColor", "All"),
                        ],
                    )
                    .is_none()
                {
                    tx.block("static:unsupported all-colors identity exception");
                } else {
                    self.def.colors = Some(Color::ALL.to_vec());
                    self.abilities.push((
                        self.order.statics[i],
                        AbilityDef::Commander(card_model::CommanderRule::ExemptAllColors),
                    ));
                }
                continue;
            }
            // CR 604.3a, 613.3, 707.9d. As with devoid, this printed
            // definition applies in every zone, before other color changes.
            // Copies that set their colors already replace these values.
            if rec.get("CharacteristicDefining") == Some("True")
                && rec.get("SetColor") == Some("All")
            {
                if require_fields(
                    rec,
                    &[
                        ("Mode", "Continuous"),
                        ("Affected", "Card.Self"),
                        ("CharacteristicDefining", "True"),
                        ("SetColor", "All"),
                    ],
                )
                .is_none()
                    || self.def.colors.is_some()
                {
                    tx.block("static:unsupported all-colors definition");
                } else {
                    self.def.colors = Some(Color::ALL.to_vec());
                }
                continue;
            }
            let before = tx.blockers.len();
            match tx.static_ability(rec, false) {
                Some(a) => {
                    // D-921. A paired departure line must have the same
                    // source and cause as the preceding entry line.
                    if let AbilityDef::AdditionalTrigger {
                        sources,
                        cause:
                            Some(TriggerCause::Leaves {
                                what,
                                also_enters: true,
                            }),
                        include_spells: false,
                        requires_story: false,
                        include_emblems: false,
                    } = &a
                    {
                        if let Some((_, previous)) = self.abilities.last_mut()
                            && matches!(&*previous, AbilityDef::AdditionalTrigger {
                            sources: first, cause: Some(TriggerCause::Enters(entered)), include_spells: false, include_emblems: false, requires_story: false
                        } if first == sources && entered == what)
                        {
                            *previous = a;
                        } else {
                            tx.block("static:Panharmonicon unmatched departure");
                        }
                        continue;
                    }
                    self.abilities.push((self.order.statics[i], a));
                    for extra in tx.additional.drain(..) {
                        self.abilities.push((self.order.statics[i], extra));
                    }
                }
                None if std::mem::take(&mut tx.nothing) && tx.blockers.len() == before => {}
                None => tx.explained(before, "static"),
            }
        }
        for (i, rec) in face.replacements.iter().enumerate() {
            let before = tx.blockers.len();
            match tx.replacement(rec) {
                Some(a) => self.abilities.push((self.order.replacements[i], a)),
                None => tx.explained(before, "replacement"),
            }
        }
    }
}
