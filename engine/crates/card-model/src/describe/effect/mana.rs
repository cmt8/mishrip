//! Mana, spending restrictions and energy.

use super::super::{amount, each_of, join, num, player, spell_kind, target, verb};
use super::effect;
use crate::{Amount, EnergyUse, ManaType, Mode, PersistentMana, PlayerRef, TargetRef};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn add_mana(mode: &Mode, who: &PlayerRef, mana: &ManaType, a: &Amount) -> String {
    match a {
        Amount::Fixed(n) => format!(
            "{} {}",
            verb(&player(mode, *who), "add", "adds"),
            mana.symbol().repeat(*n as usize)
        ),
        Amount::X => format!(
            "{} X mana of type {}",
            verb(&player(mode, *who), "add", "adds"),
            mana.symbol()
        ),
        Amount::Count(s) => format!(
            "{} {} for each {}",
            verb(&player(mode, *who), "add", "adds"),
            mana.symbol(),
            each_of(s)
        ),
        a => format!(
            "{} X mana of type {}, where X is {}",
            verb(&player(mode, *who), "add", "adds"),
            mana.symbol(),
            amount(a)
        ),
    }
}

pub(super) fn restricted_mana(mode: &Mode, m: &PersistentMana) -> String {
    let use_for = match &m.spend {
        Some(r) if !r.sources.is_empty() => "activate abilities".into(),
        Some(r) if let Some(min) = r.spells.first().and_then(|s| s.mana_value_min) => {
            format!("cast spells with mana value {min} or greater")
        }
        Some(r) => format!(
            "cast {} spells",
            join(r.spells.iter().map(spell_kind).collect(), "or")
        ),
        None => return effect(mode, &m.add),
    };
    format!(
        "{}. Spend this mana only to {use_for}",
        effect(mode, &m.add).trim_end_matches('.')
    )
}

pub(super) fn retained_mana(mode: &Mode, m: &PersistentMana) -> String {
    let restriction = match &m.spend {
        None => "",
        Some(s) if s.cant_cast_nonartifact => {
            " This mana can't be spent to cast nonartifact spells."
        }
        Some(_) => " Spend this mana only to cast spells.",
    };
    let boundary = if m.until_combat_end { "combat" } else { "turn" };
    format!(
        "{}.{restriction} Until end of {boundary}, you don't lose this mana as steps and phases end",
        effect(mode, &m.add).trim_end_matches('.')
    )
}

pub(super) fn add_mana_combination(
    mode: &Mode,
    who: &PlayerRef,
    of: &[ManaType],
    a: &Amount,
) -> String {
    let kind = if of.len() == 5 && !of.contains(&crate::ManaType::Colorless) {
        "colors".to_string()
    } else {
        join(
            of.iter().map(|t| t.symbol().to_string()).collect(),
            "and/or",
        )
    };
    let add = verb(&player(mode, *who), "add", "adds");
    match a {
        Amount::Fixed(n) => format!("{add} {} mana in any combination of {kind}", num(*n)),
        Amount::X => format!("{add} X mana in any combination of {kind}"),
        other => format!(
            "{add} X mana in any combination of {kind}, where X is {}",
            amount(other)
        ),
    }
}

pub(super) fn add_mana_of(mode: &Mode, who: &PlayerRef, of: &[ManaType], a: &Amount) -> String {
    let kind = if of.len() == 5 {
        "any one color".to_string()
    } else {
        join(of.iter().map(|t| t.symbol().to_string()).collect(), "or")
    };
    let add = verb(&player(mode, *who), "add", "adds");
    match a {
        Amount::Fixed(1) if of.len() == 5 => format!("{add} one mana of any color"),
        Amount::Fixed(1) => format!("{add} {kind}"),
        Amount::Fixed(n) => format!("{add} {n} mana of {kind}"),
        Amount::X => format!("{add} X mana of {kind}"),
        a => format!("{add} X mana of {kind}, where X is {}", amount(a)),
    }
}

pub(super) fn spend_energy(mode: &Mode, action: &EnergyUse) -> String {
    use crate::EnergyUse::*;
    let paid = "you may pay any amount of {E}";
    match action {
        DamageCreature | DamageCreatureOrPlaneswalker => format!(
            "{paid}. This spell deals that much damage to {}",
            target(mode, TargetRef::Target(0))
        ),
        Weaken => format!(
            "{paid}. Target creature gets -X/-X until end of turn, where X is the amount of {{E}} paid this way"
        ),
        Grow => {
            "you may pay one or more {E}. If you do, put that many +1/+1 counters on this creature"
                .into()
        }
        DestroyThroughManaValue => format!(
            "{paid}. Destroy each artifact, creature, and enchantment with mana value less than or equal to the amount of {{E}} paid this way"
        ),
        CounterUnlessPaid => format!(
            "{paid}. Counter target spell unless its controller pays {{1}} for each {{E}} paid this way"
        ),
    }
}
