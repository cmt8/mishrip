//! D-1482. A single energy payment after a grant. Follow all
//! links and check the identity of the number used by the payoff.
use super::{Chain, CounterKind, Effect, PlayerRef, Record, Tx, require_fields};
use card_model::EnergyUse;

impl<'a> Tx<'a> {
    pub(super) fn tap_then_spend_energy(&mut self, first: &Record) -> Option<card_model::Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "TapAll"),
                ("ValidCards", "Creature"),
                ("ValidTgts", "Player"),
                ("RememberTapped", "True"),
                ("SubAbility", next),
            ],
        )?;
        let choose = self.sub(next)?;
        let max = choose.get("Max")?;
        let payment = choose.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseNumber"),
            ("Max", max),
            ("SubAbility", payment),
        ];
        if let Some(title) = choose.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        require_fields(choose, &fields)?;
        let stun = self.sub(payment)?;
        let n = stun.get("ChoiceAmount")?;
        if self.svar(max)? != "Count$YourCountersEnergy" || self.svar(n)? != "Count$ChosenNumber" {
            return None;
        }
        let price = format!("PayEnergy<{n}>");
        let mut fields = vec![
            ("DB", "PutCounter"),
            ("UnlessCost", price.as_str()),
            ("UnlessPayer", "You"),
            ("UnlessSwitched", "True"),
            ("Choices", "Creature.IsRemembered"),
            ("ChoiceAmount", n),
            ("MinChoiceAmount", "0"),
            ("CounterType", "STUN"),
        ];
        if let Some(title) = stun.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(stun, &fields)?;
        Some(card_model::Mode {
            targets: vec![card_model::TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::TapThenPayEnergyToStun,
        })
    }

    pub(super) fn spend_energy(&mut self, choose: &'a Record, chain: &Chain) -> Option<EnergyUse> {
        if !chain.targets.is_empty()
            || !chain.groups.is_empty()
            || !matches!(
                chain.effects.as_slice(),
                [Effect::PlayerCounters {
                    who: PlayerRef::You,
                    kind: CounterKind::ENERGY,
                    ..
                }]
            )
        {
            return None;
        }
        let next = choose.get("SubAbility")?;
        let max = choose.get("Max")?;
        let mut fields = vec![("DB", "ChooseNumber"), ("Max", max), ("SubAbility", next)];
        if let Some(title) = choose.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        require_fields(choose, &fields)?;
        let action = self.sub(next)?;
        let api = action.get("DB")?;
        let price = action.get("UnlessCost")?;
        let mandatory = price.starts_with("Mandatory ");
        let n = price
            .strip_prefix("Mandatory ")
            .unwrap_or(price)
            .strip_prefix("PayEnergy<")?
            .strip_suffix('>')?;
        if self.svar(n)? != "Count$ChosenNumber" {
            return None;
        }
        let mut parts = vec![
            ("DB", api),
            ("UnlessCost", price),
            ("UnlessPayer", "You"),
            ("UnlessSwitched", "True"),
        ];
        let negative = format!("-{n}");
        let sweep = format!("Artifact.cmcLE{n},Creature.cmcLE{n},Enchantment.cmcLE{n}");
        let effect = match (api, mandatory) {
            ("DealDamage", false) if self.in_spell => {
                let valid = action.get("ValidTgts")?;
                parts.extend([("ValidTgts", valid), ("NumDmg", n)]);
                match valid {
                    "Creature" => EnergyUse::DamageCreature,
                    "Creature,Planeswalker" => EnergyUse::DamageCreatureOrPlaneswalker,
                    _ => return None,
                }
            }
            ("DestroyAll", false) if self.in_spell => {
                parts.push(("ValidCards", &sweep));
                EnergyUse::DestroyThroughManaValue
            }
            ("Pump", false) if self.in_spell => {
                parts.push(("ValidTgts", "Creature"));
                parts.push(("NumAtt", &negative));
                parts.push(("NumDef", &negative));
                EnergyUse::Weaken
            }
            ("Pump", true) if self.in_spell => {
                let sub = action.get("SubAbility")?;
                parts.push(("SubAbility", sub));
                require_fields(
                    self.sub(sub)?,
                    &[
                        ("DB", "Counter"),
                        ("TargetType", "Spell"),
                        ("TgtZone", "Stack"),
                        ("ValidTgts", "Card"),
                        ("UnlessCost", n),
                    ],
                )?;
                EnergyUse::CounterUnlessPaid
            }
            ("PutCounter", false) if self.in_trigger && self.permanent() => {
                parts.extend([
                    ("Defined", "Self"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", n),
                ]);
                EnergyUse::Grow
            }
            _ => return None,
        };
        require_fields(action, &parts)?;
        Some(effect)
    }
}
