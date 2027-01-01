//! Chapters, counters, static rules and crew.

use super::super::{Tx, hidden_ability, hidden_rules, shape};
use super::PrintedFace;
use card_model::{
    AbilityDef, Affected, Amount, Body, CardType, CounterKind, Effect, Keyword, Mode, ObjFilter,
    ObjRef, ReplaceWith, Replaces, Selector, TargetFilter, Trigger,
};

impl PrintedFace {
    pub(super) fn counter_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        if k == "Read ahead" {
            if !face.types.iter().any(|t| t == "Saga") {
                tx.block("kw:Read ahead requires a Saga");
            }
            return true;
        }
        if let Some(rest) = k.strip_prefix("Chapter:") {
            let before = tx.blockers.len();
            match tx.chapters(rest) {
                Some(v) => self.abilities.extend(v.into_iter().map(|a| (0, a))),
                None => tx.explained(before, "keyword"),
            }
            return true;
        }
        // CR 702.58. Lands and creatures can both have graft.
        if let Some(text) = k.strip_prefix("Graft:") {
            if tx.permanent()
                && let Ok(n @ 1..) = text.parse::<u32>()
            {
                self.abilities
                    .extend(card_model::graft(n).into_iter().map(|a| (0, a)));
            } else {
                tx.block("kw:Graft requires a permanent and a fixed positive amount");
            }
            return true;
        }
        // CR 702.156a. One replacement and one intervening-if
        // trigger, both bound to this creature spell's X.
        if k == "Ravenous" {
            if !tx.has_x_cost
                || !self.def.has_type(CardType::Creature)
                || self.def.has_type(CardType::Land)
            {
                tx.block("kw:Ravenous requires an X creature spell");
            } else {
                if face.svars.contains_key("X") {
                    tx.used_svars.insert("X".into());
                }
                self.abilities
                    .extend(card_model::ravenous().into_iter().map(|a| (0, a)));
            }
            return true;
        }
        // CR 702.43. Each instance adds its own entry replacement
        // and a separate trigger for the full last-known counter total.
        if let Some(text) = k.strip_prefix("Modular:") {
            let Ok(n) = text.parse::<u32>() else {
                tx.block("kw:Modular amount");
                return true;
            };
            let kind = CounterKind::PlusOne;
            self.abilities.push((
                0,
                AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::EntersWithCounters { kind, n },
                },
            ));
            self.abilities.push((
                0,
                AbilityDef::Triggered {
                    when: Trigger::Dies(ObjFilter::This),
                    intervening_if: None,
                    body: Body::Effect(Mode {
                        targets: vec![TargetFilter::Permanent(vec![Selector {
                            types: vec![CardType::Creature],
                            all_types: vec![CardType::Artifact],
                            ..Selector::default()
                        }])],
                        groups: Vec::new(),
                        effect: Effect::May(Box::new(Effect::PutCounters {
                            what: ObjRef::Target(0),
                            kind,
                            count: Amount::DepartedCounters(Some(kind)),
                        })),
                    }),
                    once_each_turn: false,
                },
            ));
            return true;
        }
        if k.starts_with("etbCounter:") || k.starts_with("ETBReplacement:") {
            let before = tx.blockers.len();
            let a = if k.starts_with("etbCounter:") {
                tx.etb_counter(k)
            } else {
                tx.etb_replacement(k)
            };
            match a {
                Some(a) => self.abilities.push((0, a)),
                None => tx.explained(before, "keyword"),
            }
            return true;
        }
        // "This creature can't block.", "Prevent all damage that would be dealt to this
        // creature.": rules about the card, written as keywords.
        if let Some(rules) = hidden_rules(k) {
            for rule in rules {
                if let Some(a) = hidden_ability(rule, &Affected::This) {
                    self.abilities.push((0, a));
                }
            }
            return true;
        }
        // CR 702.73a: changeling, a characteristic-defining ability — printed only (one
        // given by another effect would not be a CDA, CR 604.3a, so `keyword` doesn't know it).
        if k == "Changeling" {
            self.def.keywords.push(Keyword::Changeling);
            return true;
        }
        // CR 702.51, 702.66, 702.126: printed on the spell. Do not
        // also enable arbitrary grants of these payment abilities.
        if let Some(payment) = match k {
            "Convoke" => Some(Keyword::Convoke),
            "Improvise" => Some(Keyword::Improvise),
            "Delve" => Some(Keyword::Delve),
            _ => None,
        } {
            self.def.keywords.push(payment);
            return true;
        }
        // CR 702.184, 722.4: the ability remains available after
        // the last threshold and does not require a minimum power.
        if let Some(n) = k.strip_prefix("Station:") {
            match n.parse::<u32>() {
                Ok(n) if n > 0 && self.station.is_none() => {
                    self.station = Some(n);
                    self.abilities.push((0, AbilityDef::station(n)));
                }
                _ => tx.block("kw:Station threshold"),
            }
            return true;
        }
        if let Some(n) = k.strip_prefix("Crew:") {
            tx.block(format!("kw:Crew {}", shape(n)));
            return true;
        }
        false
    }
}
