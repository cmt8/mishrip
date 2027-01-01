//! Compile a Forge card script into a [`CardDef`] (decisions.md D-046).
//!
//! The rule is strict: a card compiles only if **every** line, parameter, filter property
//! and expression of its script is understood. Anything else is reported as a *blocker* (a
//! short feature name such as `api:RollDice` or `param:Pump.Duration`), never dropped or
//! guessed. `harness forge-coverage` counts blockers over all cards to decide what to build
//! next.
//!
//! What each script feature means is documented in docs/forge/ (written from Forge's
//! sources); what it compiles to here must have a test in this crate or in the engine.
//!
//! ## Finding a reader
//!
//! `face::compile_face` creates the translation context (`Tx`). The face builder
//! collects the printed abilities. The shared record reader (`Rd`) tracks which
//! fields a translation consumed and reports any others as blockers.
//!
//! For spells and abilities, start in `bodies`. The `modes` reader checks for
//! instructions that need to be recognized together. Otherwise `chains` follows
//! the sub-abilities and calls `effects` for each record. Those readers share a
//! `Chain` so references to earlier targets and remembered objects stay in scope.
//!
//! For triggers, `linked_triggers` groups related records, `trigger_events`
//! identifies the event and `triggered_abilities` translates its actions.
//! Continuous abilities and replacement effects start in `static_abilities`
//! and `replacements` respectively.

mod activated_abilities;
mod amounts;
mod attachments;
mod bodies;
mod branches;
mod card_choices;
mod cast_sequences;
mod chains;
mod classes;
mod combat_rules;
mod conditions;
mod control_changes;
mod copies;
mod costs;
mod counters;
mod damage_effects;
mod delayed;
mod division;
mod draw_effects;
mod effects;
mod energy;
mod entry;
mod exile_casting;
mod face;
mod grants;
mod graveyard_casting;
mod group_choices;
mod library_effects;
mod linked_triggers;
mod links;
mod mana;
mod modes;
mod modifiers;
mod opening;
mod payments;
mod piles;
mod play_effect;
mod player_rules;
mod random_outcomes;
mod references;
mod repetition;
mod replacements;
mod sacrifices;
mod searches;
mod selectors;
mod stack_effects;
mod static_abilities;
mod stickers;
mod suspend;
mod target_sequences;
mod targets;
mod token_effects;
mod token_sequences;
mod trigger_events;
mod triggered_abilities;
mod turns;
mod vote;
mod zone_effects;
mod zone_returns;

use super::parse::{Face, Record, Script};
use crate::rules::{Rules, Walk};
use card_model::{
    AbilityDef, ActivationZone, AffectZone, Affected, AltCost, AltKind, Amount, AttachmentFilter,
    AttackCheck, BasicLandType, Body, CardDef, CardDest, CardType, CardZone, ChoiceOf, Cmp, Color,
    CombatRule, Condition, ContinuousEffect, CopyWhat, Cost, CounterKind, DamagePer, DamageTo,
    DelayWindow, EachPlayerAction, Effect, HandShown, Keyword, Layout, ManaCost, ManaType, Mode,
    ObjFilter, ObjRef, OfChosen, Picker, PlayerRef, Quality, ReplaceWith, Replaces, Selector,
    Signed, Supertype, Take, TargetFilter, TargetGroup, TargetRef, Timing, Trigger, TriggerStep,
    Who,
};
use face::compile_face;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Why a script doesn't compile: the features it needs that aren't supported yet.
pub type Blockers = BTreeSet<String>;

/// A compiled card, and the token scripts its effects create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compiled {
    pub def: CardDef,
    pub tokens: BTreeSet<String>,
}

/// Parameters that never affect the rules: descriptions shown to players, prompts, and
/// hints for Forge's AI. (docs/forge/script-format.md, "keys a translator can ignore".)
const TEXT_ONLY: &[&str] = &[
    // The largest X Forge's AI would announce: never read by forge-game.
    "AIXMax",
    // Additional play preferences for Forge's AI, never read by
    // forge-game (docs/forge/script-format.md, "AI only").
    "AILifeThreshold",
    "AICheckSVar",
    "AISVarCompare",
    "AIExpectAmount",
    "AIActivateLast",
    "AIMinTgts",
    "AIBidMax",
    // A hint for Forge's AI (respond to its own activation): never read by forge-game.
    "AIRespondsToOwnAbility",
    // How the cost reads in the ability's description (`SpellAbility.getDescription`):
    // the cost itself is `Cost$`.
    "CostDesc",
    "ValidTgtsDesc",
    "UnlessAI",
    "ChangeTypeDesc",
    "ChangeNumDesc",
    "DefinedDesc",
    "SelectPrompt",
    "OptionalPrompt",
    "SpellDescription",
    "TriggerDescription",
    "StackDescription",
    "Description",
    "ValidDescription",
    "TgtPrompt",
    "AILogic",
    // A mana preference only for Forge's AI (docs/forge/script-format.md).
    "AIManaPref",
    "AIPhyrexianPayment",
    "AINoRecursiveCheck",
    "IsCurse",
    "PrecostDesc",
    // Which targets Forge's AI prefers ("destroy target permanent", aimed at expensive
    // ones): never read by Forge's rules code (docs/forge/script-format.md, "AI only").
    "AITgts",
    "AITgtsStrict",
    "AITgtOwnCards",
];

const ENTERING_NAME_CHECK: &str = "TriggeredCard$Valid Card.doesNotShareNameWith YourGraveyard+doesNotShareNameWith OtherYourBattlefield";

/// A record being read: remembers which parameters were looked at, so that any that
/// weren't can be reported.
struct Rd<'a> {
    rec: &'a Record,
    what: String,
    seen: RefCell<BTreeSet<&'a str>>,
    /// D-556. A target whose additional qualification was
    /// translated into a condition of this instruction.
    filtered_target: Option<u8>,
}

impl<'a> Rd<'a> {
    fn new(rec: &'a Record, what: impl Into<String>) -> Rd<'a> {
        Rd {
            rec,
            what: what.into(),
            seen: RefCell::new(BTreeSet::new()),
            filtered_target: None,
        }
    }

    fn get(&self, key: &'a str) -> Option<&'a str> {
        self.seen.borrow_mut().insert(key);
        self.rec.get(key)
    }

    /// Report every parameter that wasn't read.
    fn finish(&self, blockers: &mut Raised) {
        let seen = self.seen.borrow();
        for (i, (k, _)) in self.rec.params.iter().enumerate() {
            let k = k.as_str();
            // Forge takes the last of two parameters with the same key; rather than rely
            // on that, a record that repeats a key isn't compiled.
            if self.rec.params[..i].iter().any(|(other, _)| other == k) {
                blockers.insert(format!("param:{}.{k} (twice)", self.what));
            }
            if seen.contains(k)
                || TEXT_ONLY.contains(&k)
                || matches!(k, "SP" | "AB" | "DB" | "ST" | "Mode" | "Event")
            {
                continue;
            }
            blockers.insert(format!("param:{}.{k}", self.what));
        }
    }
}

/// D-1004. All ability alternatives in one group must impose
/// the same controller condition. A qualified spell is an independent
/// branch, not a condition on the source of the ability.
fn stack_alternatives(kinds: &[&str]) -> Option<TargetFilter> {
    use card_model::StackSpellKind::*;
    let opposing = kinds.iter().any(|s| s.ends_with(".YouDontCtrl"));
    let mut activated = false;
    let mut triggered = false;
    let mut spell = Vec::new();
    for &s in kinds {
        match s.strip_suffix(".YouDontCtrl").unwrap_or(s) {
            "Activated" if !activated && opposing == s.ends_with(".YouDontCtrl") => {
                activated = true
            }
            "Triggered" if !triggered && opposing == s.ends_with(".YouDontCtrl") => {
                triggered = true
            }
            _ => spell.push(s),
        }
    }
    if !activated && !triggered {
        return None;
    }
    let spells = match spell.as_slice() {
        [] if opposing => None,
        ["Spell.Legendary"] => Some(Legendary),
        ["Spell.nonCreature"] => Some(NonCreature),
        ["Spell.Colorless"] => Some(Colorless),
        ["Spell.Instant" | "Instant", "Spell.Sorcery" | "Sorcery"]
        | ["Spell.Sorcery" | "Sorcery", "Spell.Instant" | "Instant"] => Some(InstantOrSorcery),
        _ => return None,
    };
    Some(TargetFilter::StackAlternatives {
        spells,
        activated,
        triggered,
        opposing,
    })
}

/// One alternative of a filter ("Zombie.Other+YouCtrl").
// Short-lived values while one filter is read: the size difference costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
enum Alt {
    /// `Card.Self`
    This,
    Sel(Selector),
    /// `Card.Self+untapped`, `Card.Self+wasCastByYou`: this card, if it also matches (only
    /// where `Tx::self_props` allows it, D-111).
    ThisWith(Selector),
}

/// When a condition on this permanent must be checked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceCheck {
    Static,
    Activation,
    Trigger,
}

/// Forge's `wasCast…` card properties (`CardProperty.java`), as far as they are read: `wasCast`
/// ("if it was cast"), `wasCastByYou`, `wasCastFromYour<Zone>` and `…ByYou` (cast from that
/// zone of the ability's controller), each with `!` for "if … didn't". `wasCastFromTheir…`
/// and a zone of no particular player are not read.
fn cast_test(p: &str) -> Option<card_model::CastTest> {
    let (negated, p) = match p.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, p),
    };
    let rest = p.strip_prefix("wasCast")?;
    let (rest, by) = match rest.strip_suffix("ByYou") {
        Some(r) => (r, Who::You),
        None => (rest, Who::Any),
    };
    let from = match rest {
        "" => None,
        z => Some(match z.strip_prefix("FromYour")? {
            "Hand" => AffectZone::Hand,
            "Graveyard" => AffectZone::Graveyard,
            "Exile" => AffectZone::Exile,
            "Library" => AffectZone::Library,
            "Command" => AffectZone::Command,
            _ => return None,
        }),
    };
    Some(card_model::CastTest {
        first_spell: false,
        first_from: None,
        artifact_mana: false,
        first_treasure: false,
        first_exile: false,
        by,
        from,
        negated,
        any_owner: false,
        caster_zone: false,
        card_only: false,
    })
}

/// D-175. "From a graveyard" on a spell also admits a cast from a
/// graveyard belonging to another player. Keep the pre-existing entry
/// vocabulary separate. "Their" would refer to the spell's controller.
fn spell_cast_test(p: &str) -> Option<card_model::CastTest> {
    if let Some(test) = cast_test(p) {
        return Some(test);
    }
    let (prefix, text) = p.strip_prefix('!').map_or(("", p), |t| ("!", t));
    let zone = text.strip_prefix("wasCastFrom")?;
    let mut test = cast_test(&format!("{prefix}wasCastFromYour{zone}"))?;
    test.any_owner = true;
    Some(test)
}

/// D-386. On the cast event itself, "their" refers to the
/// caster. A card played from exile excludes a cast of a copy.
fn spell_event_origin(p: &str) -> Option<card_model::CastTest> {
    if let Some(origin) = p.strip_suffix("+!token") {
        let mut test = spell_cast_test(origin)?;
        if test.negated || test.from != Some(AffectZone::Exile) {
            return None;
        }
        test.card_only = true;
        return Some(test);
    }
    let (prefix, text) = p.strip_prefix('!').map_or(("", p), |t| ("!", t));
    if let Some(zone @ ("Hand" | "Graveyard" | "Library")) = text.strip_prefix("wasCastFromTheir") {
        let mut test = cast_test(&format!("{prefix}wasCastFromYour{zone}"))?;
        test.caster_zone = true;
        return Some(test);
    }
    spell_cast_test(p)
}

/// Is this alternative of a Forge filter "this card" (`Card.Self`, `Creature.Self+…`,
/// `Card.wasCastByYou+Self`)?
fn self_alt(alt: &str) -> bool {
    alt.trim()
        .split('.')
        .skip(1)
        .flat_map(|p| p.split('+'))
        .any(|p| p == "Self")
}

/// Is this alternative "what this card is attached to" (`Card.EquippedBy`,
/// `Creature.EnchantedBy`, `Permanent.AttachedBy`)?
fn host_alt(alt: &str) -> bool {
    matches!(
        alt.trim().split_once('.'),
        Some((
            "Card" | "Creature" | "Permanent",
            "EquippedBy" | "EnchantedBy" | "AttachedBy"
        ))
    )
}

/// D-183, CR 110.5: the trigger tests the tapped status of its own
/// source. A condition on the battlefield's permanents generally
/// (even one with only one match) is a different test.
fn trigger_source_status(rec: &Record) -> Option<bool> {
    let entry = rec.get("Mode") == Some("ChangesZone")
        && rec.get("Destination") == Some("Battlefield")
        && rec.get("TriggerZones") == Some("Battlefield")
        && rec.get("PresentDefined") == Some("Self");
    if !entry && rec.get("Mode") != Some("Phase") {
        return None;
    }
    let property = match rec.get("PresentDefined") {
        Some("Self") => rec.get("IsPresent")?.strip_prefix("Card.")?,
        None => rec.get("IsPresent")?.strip_prefix("Card.Self+")?,
        _ => return None,
    };
    match property {
        "tapped" => Some(true),
        "untapped" => Some(false),
        _ => None,
    }
}

/// D-111: the zone a trigger without `TriggerZones$` works from, where the event says it (CR
/// 113.6): `Ok(())` for the battlefield; otherwise which kind of trigger it is, for the
/// blocker's name. (Forge runs such a trigger from every zone; the printed card's zone is
/// never guessed.) `permanent`: the card is a permanent card.
fn unstated_zone(rec: &Record, permanent: bool) -> Result<(), &'static str> {
    let valid = |k: &str| rec.get(k).unwrap_or("");
    let about_this = |k: &str| valid(k).split(',').any(self_alt);
    // Every alternative is this permanent or what it is attached to.
    let this_or_host = |k: &str| {
        let v = valid(k);
        !v.is_empty() && v.split(',').all(|a| self_alt(a) || host_alt(a))
    };
    let mode = rec.get("Mode").unwrap_or("");
    let origin = rec.get("Origin");
    match mode {
        // CR 303.4, 603.10f. Enchanting a player requires an
        // attached Aura on the battlefield before the loss.
        "LosesGame" if permanent && valid("ValidPlayer") == "Player.EnchantedBy" => Ok(()),
        "ChangesZone" => {
            // Class A, "this card enters" (CR 603.6a, 603.10: the permanent as it is just
            // after the event — on the battlefield, wherever it came from: also "enters from
            // your graveyard", whose origin the event compiler reads or blocks); and leaving
            // the battlefield (CR 603.6c, 603.10a: it looks back to the battlefield), as
            // Forge's `correctZones` decides both for no or `Any` origin.
            if permanent && about_this("ValidCard") && rec.get("Destination") == Some("Battlefield")
            {
                return Ok(());
            }
            if origin.is_some_and(|o| o.split(',').any(|z| z == "Battlefield")) {
                return Ok(());
            }
            let exiled = ["IsImprinted", "IsRemembered", "ExiledWithSource"]
                .iter()
                .any(|w| valid("ValidCard").contains(w));
            if origin.is_some_and(|o| o.split(',').any(|z| z == "Exile")) && exiled {
                return Err("a card it exiled leaving exile");
            }
            if about_this("ValidCard") {
                return Err("this card moving between other zones");
            }
            Err("other")
        }
        // CR 701.27a. Transforming or converting a permanent can
        // only happen on the battlefield.
        "Transformed" if permanent && this_or_host("ValidCard") => Ok(()),
        // D-580, CR 106.12. Only a permanent may be tapped for mana.
        "TapsForMana" if permanent && rec.get("ValidCard") == Some("Card.Self") => Ok(()),
        // This particular permanent's cast trigger works
        // only on the battlefield (CR 113.6).
        "SpellCast"
            if permanent
                && rec.get("ValidSA") == Some("Spell.ManaFromCard.StrictlySelf")
                && rec.get("ValidActivatingPlayer") == Some("You") =>
        {
            Ok(())
        }
        // Class B: combat and damage of this permanent or of what it is attached to. Only
        // creatures attack and block (CR 508.1a, 509.1a), on the battlefield; an Equipment or
        // an Aura is attached only there (CR 301.5, 303.4). An instant's or sorcery's "this
        // deals damage" is about the spell on the stack.
        "Attacks" | "AttackerUnblocked" if this_or_host("ValidCard") => {
            if permanent {
                Ok(())
            } else {
                Err("an instant or sorcery")
            }
        }
        "Blocks" | "AttackerBlocked" | "AttackerBlockedByCreature"
            if ["ValidCard", "ValidBlocker", "ValidBlocked"]
                .iter()
                .any(|k| this_or_host(k)) =>
        {
            if permanent {
                Ok(())
            } else {
                Err("an instant or sorcery")
            }
        }
        "DamageDone" | "DamageDoneOnce" | "DamageDealtOnce"
            if this_or_host("ValidSource") || this_or_host("ValidTarget") =>
        {
            if permanent {
                Ok(())
            } else {
                Err("an instant or sorcery")
            }
        }
        "SpellCast" | "SpellCastOrCopy" | "AbilityCast" if about_this("ValidCard") => {
            Err("casting this spell")
        }
        "PlaneswalkedTo" | "PlaneswalkedFrom" | "ChaosEnsues" => Err("a plane"),
        "Discarded" | "Cycled" | "Exiled" | "Milled" | "Revealed" if about_this("ValidCard") => {
            Err("this card moving between other zones")
        }
        _ if rec
            .params
            .iter()
            .any(|(k, v)| k.starts_with("Valid") && v.split(',').any(self_alt)) =>
        {
            Err("an event of this permanent")
        }
        // D-183. A status such as "tapped" requires a permanent.
        "Phase" if permanent && trigger_source_status(rec).is_some() => Ok(()),
        "Phase" | "TurnBegin" | "NewTurn" => Err("a step or turn"),
        _ => Err("other"),
    }
}

/// Where a move of "those cards" takes them (Forge's zone name), if `e` is one.
fn noted_moved(e: &Effect) -> Option<&'static str> {
    match e {
        Effect::PutInto {
            what: ObjRef::Noted,
            ..
        }
        | Effect::Exile {
            what: ObjRef::Noted,
        }
        | Effect::ReturnToHand {
            what: ObjRef::Noted,
        }
        | Effect::Destroy {
            what: ObjRef::Noted,
        } => noted_zone(e),
        _ => None,
    }
}

/// Forge's `AtEOT$` value (docs/forge/effects.md §0.6, `registerDelayedTrigger`): the action
/// (`Sacrifice` — by the effect's controller —, `Exile`, `Destroy`, `Hand`: back to its
/// owner's hand), and when: the next end step; `Your…` your next end step; `…Combat` the next
/// end of combat; `…Upkeep` the next upkeep. Anything else (`SacrificeCtrl`, `Library`) is
/// not read.
fn at_eot(what: &str) -> Option<(&'static str, TriggerStep, Who)> {
    let (whose, rest) = match what.strip_prefix("Your") {
        Some(rest) => (Who::You, rest),
        None => (Who::Any, what),
    };
    let (rest, step) = if let Some(rest) = rest.strip_suffix("Combat") {
        (rest, TriggerStep::EndCombat)
    } else if let Some(rest) = rest.strip_suffix("Upkeep") {
        (rest, TriggerStep::Upkeep)
    } else {
        (rest, TriggerStep::EndStep)
    };
    let action = match rest {
        "Sacrifice" => "Sacrifice",
        "Exile" => "Exile",
        "Destroy" => "Destroy",
        "Hand" => "Hand",
        _ => return None,
    };
    Some((action, step, whose))
}

/// Forge can split one zone-change instruction at the second use of
/// “target”. Both targets are chosen separately (CR 115.3), but move
/// together (CR 603.10a, 608.2c). A subability alone is not evidence.
fn paired_move(text: &str, effects: &[Effect]) -> bool {
    let verb = match effects {
        [
            Effect::ReturnToHand {
                what: ObjRef::Target(0),
            },
            Effect::ReturnToHand {
                what: ObjRef::Target(1),
            },
        ] => "Return target ",
        [
            Effect::Destroy {
                what: ObjRef::Target(0),
            },
            Effect::Destroy {
                what: ObjRef::Target(1),
            },
        ] => "Destroy target ",
        [
            Effect::Exile {
                what: ObjRef::Target(0),
            },
            Effect::Exile {
                what: ObjRef::Target(1),
            },
        ] => "Exile target ",
        _ => return false,
    };
    let sentence = text.trim().trim_end_matches('.');
    sentence.starts_with(verb)
        && sentence.contains(" and target ")
        && !sentence.contains(['.', ';'])
        && !sentence.contains(" then ")
}

/// CR 603.12: "[Do X]. When you do, …" with nothing else saying what happened: the
/// reflexive ability triggers only if X did something ("if you do", `IfDone`), not whenever
/// the instruction is reached. Applied to a chain's instructions, and to each half of a
/// Branch (D-107), which is a chain of its own.
fn when_you_do(effects: &mut Vec<Effect>) {
    while let Some(j) = (1..effects.len()).find(|&j| {
        matches!(
            effects[j],
            Effect::DelayedTrigger {
                window: DelayWindow::Reflexive,
                ..
            }
        ) && !matches!(effects[j - 1], Effect::SetX(_) | Effect::IfDone { .. })
    }) {
        let then = Box::new(effects.remove(j));
        // "You may [X]. When you do, …": declining is no doing (its answer is an event
        // of its own, which `IfDone` would count), so the "if you do" goes inside.
        let done = match effects.remove(j - 1) {
            Effect::May(first) => Effect::May(Box::new(Effect::IfDone { first, then })),
            Effect::PlayerMay { who, effect } => Effect::PlayerMay {
                who,
                effect: Box::new(Effect::IfDone {
                    first: effect,
                    then,
                }),
            },
            first => Effect::IfDone {
                first: Box::new(first),
                then,
            },
        };
        effects.insert(j - 1, done);
    }
}

/// Why a trigger an `Effect` carries for a while (D-106, CR 603.7b) can't be one of the
/// engine's delayed triggered abilities: such an ability is watched by the detectors that
/// read every permanent's abilities, as an ability of no object.
fn lasting_trigger_gap(a: &AbilityDef) -> Option<&'static str> {
    if a.supports_delayed_mana() {
        return None;
    }
    let AbilityDef::Triggered { when, .. } = a else {
        return Some(if matches!(a, AbilityDef::ManaTrigger { .. }) {
            "Effect:Triggers a mana ability referring to an object or choice"
        } else {
            "Effect:Triggers not a triggered ability"
        });
    };
    if when.events().iter().any(|t| {
        matches!(
            t,
            Trigger::Ward
                | Trigger::BecomesTarget { .. }
                | Trigger::FirstTargetThisTurn { .. }
                | Trigger::Cycles { this: true, .. }
                | Trigger::CastThis
                | Trigger::CastThisSacrificed
                | Trigger::CastThisKicked(_)
                | Trigger::CastThisKicker(_)
                | Trigger::Chapter(_)
        )
    }) {
        // Watched only among a permanent's (or the cycled card's, or the spell's) own
        // abilities.
        return Some("Effect:Triggers on an event of the object itself");
    }
    // What it is attached to, or "of the chosen type": an ability of no object has neither.
    let rules = Rules::of(when);
    if rules.uses_host() || rules.has(|s: &Selector| s.chosen.is_some()) {
        return Some("Effect:Triggers about a host or a choice");
    }
    None
}

/// Is what the chain last noted one object — a single target moved, one token made?
fn notes_one(chain: &Chain) -> bool {
    let single = |i: &u8| {
        !chain.groups.iter().any(|g| {
            g.variable.is_some() || (g.count > 1 && (g.first..g.first + g.count).contains(i))
        })
    };
    let Some(inner) = chain.effects.iter().rev().find_map(|e| match e {
        Effect::Note(inner) => Some(inner),
        _ => None,
    }) else {
        return false;
    };
    match &**inner {
        Effect::Exile {
            what: ObjRef::Target(i),
        }
        | Effect::ReturnToHand {
            what: ObjRef::Target(i),
        }
        | Effect::Destroy {
            what: ObjRef::Target(i),
        }
        | Effect::PutInto {
            what: ObjRef::Target(i),
            ..
        } => single(i),
        Effect::ExileTopFaceDown
        | Effect::Exile {
            what: ObjRef::DiscardedCard | ObjRef::This,
        } => true,
        Effect::Amass { .. }
        | Effect::CopyPermanent {
            what: CopyWhat::Obj(_),
            count: Amount::Fixed(1),
            ..
        } => true,
        _ => false,
    }
}

/// Shared context for recognizing a whole mode and reading its chain.
/// The first instruction can have a different root during trigger payment.
#[derive(Clone, Copy)]
struct ModeInput<'a, 'r> {
    first: &'a Record,
    triggered: bool,
    root: &'r str,
    priced_mode: bool,
}

/// Only Continue permits another recognizer or the generic chain.
/// Break(None) rejects a recognized shape whose details are unsupported.
type ModeMatch = core::ops::ControlFlow<Option<Mode>>;

/// The targets and effects of one mode, as they are collected along a sub-ability chain.
#[derive(Default)]
struct Chain {
    /// X paid for an optional tap as an attack trigger resolves.
    tap_x: bool,
    /// D-258. Only the chain reader can promise to consume a matching
    /// DamageResolve after two damage instructions.
    damage_map_start: bool,
    /// The root may only be activated or cast during combat.
    combat_only: bool,
    /// Where the cards the chain has noted so far are (Forge's zone name), once it has
    /// noted any (D-069).
    noted_at: Option<&'static str>,
    /// The first link remembered the pre-move permanent (D-760).
    returned_permanent: bool,
    /// D-2141. A graveyard return explicitly remembered the target.
    remembered_graveyard_target: bool,
    /// The immediate exile instruction remembered the resulting card.
    changed_to_exile: bool,
    /// The first move from the battlefield recorded the resulting
    /// cards in hand, as opposed to targets or last known information.
    changed_to_hand: bool,
    targets: Vec<TargetFilter>,
    effects: Vec<Effect>,
    /// "…where X is [amount]": the script variable that `Amount::X` stands for.
    x: Option<(String, Amount)>,
    /// The instruction (its place in `effects`) that first uses that X: the amount is
    /// worked out as that instruction is applied (CR 608.2h), not before the ones ahead
    /// of it ("draw a card, then … equal to the number of cards in your hand").
    x_at: usize,
    /// D-261. Expressions read directly by one instruction. A second
    /// use could require a saved value spanning intervening effects.
    independent: Vec<String>,
    /// Some link said `Defined$ Targeted` — in Forge, every target of the whole chain.
    refers_to_targets: std::cell::Cell<bool>,
    /// D-134: a later link used all slots of a "target" group. A further
    /// target would change what Forge's `Defined$ Targeted` means.
    referenced_group: Option<usize>,
    /// A link moved a target to another zone: the target is no longer that object
    /// (CR 400.7), and Forge's `Defined$ Targeted` (which follows the card) means
    /// something the engine's target slot doesn't.
    /// (Its place in `effects`, and the zone it went to.) A later reference to it is the
    /// card where that link put it — found because that link is noted (CR 400.7j).
    target_moved: Option<(usize, &'static str)>,
    /// Two conditional graveyard destinations share a single target (D-141).
    /// Accepted only when `return_instead` proves they are alternatives.
    return_choice: bool,
    /// A later link referred to the moved target: note the link that moved it.
    note_moved_target: std::cell::Cell<bool>,
    /// "Two target creatures", "up to two target creatures": slots that are one "target".
    groups: Vec<TargetGroup>,
    /// The group the record being compiled has just made: (first slot, slots).
    fresh_group: Option<(u8, u8)>,
    /// A "counter target spell" link remembered its target (`RememberTargets$`) or that
    /// spell's mana value (`RememberCounteredCMC$`): its target slot, and which.
    countered: Option<(u8, bool, bool)>,
}

impl Chain {
    /// D-249, D-1465. A look or search moving at most one card from
    /// a single library. A simple exile of the top card needs no choice.
    fn noted_one_exile(&self) -> bool {
        // D-1479. A random exile can also produce just one object.
        if let [Effect::Note(exile)] = self.effects.as_slice()
            && crate::validation::links::random_graveyard_exile(exile, PlayerRef::You)
        {
            return self.noted_at == Some("Exile");
        }
        let last = match self.effects.as_slice() {
            [.., Effect::Note(last)] => last,
            // D-1219. A temporary power/toughness bonus reads the
            // noted set but neither writes it nor moves any cards.
            [
                Effect::Note(last),
                Effect::Apply {
                    what: ObjRef::This,
                    effects,
                    until_end_of_turn: true,
                },
            ] if matches!(
                effects.as_slice(),
                [ContinuousEffect::ModifyPT(..) | ContinuousEffect::ModifyPTBy { .. }]
            ) =>
            {
                last
            }
            _ => return false,
        };
        self.noted_at == Some("Exile")
            && matches!(last.as_ref(),
            Effect::ExileTop {who, count: Amount::Fixed(1)}
            | Effect::ChooseCards {who,from:CardZone::Library,to:CardDest::Exile,
                count:Amount::Fixed(1),by:Picker::Player(PlayerRef::You),shuffle:true,
                from_all:false, optional:false, selection:None, ..}
            | Effect::Dig {who,count: Amount::Fixed(1),..}
            | Effect::Dig {who,take: Take::Exactly(1)|Take::UpTo(1),..}
                if !matches!(who,PlayerRef::Each | PlayerRef::EachOpponent))
    }

    /// D-212. With no choice of target count on the nearest
    /// targeted link, the last slot uniquely names that target.
    /// Only call before reading this link's own targets.
    fn parent_slot(&self) -> Option<u8> {
        let i = u8::try_from(self.targets.len().checked_sub(1)?).ok()?;
        (!self
            .groups
            .iter()
            .any(|g| i >= g.first && i - g.first < g.count))
        .then_some(i)
    }
}

/// The blockers raised while one card is compiled: each name once, and a count of every
/// raise — so "did this line raise anything?" (`len` before and after) holds even when a
/// later line raises a name an earlier one already did (two abilities with the same
/// unsupported parameter are both explained).
#[derive(Clone, Debug, Default)]
struct Raised {
    set: Blockers,
    raised: usize,
}

impl Raised {
    fn insert(&mut self, b: String) -> bool {
        self.raised += 1;
        self.set.insert(b)
    }

    /// How many raises so far (not how many names).
    fn len(&self) -> usize {
        self.raised
    }

    fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
}

struct Tx<'a> {
    face: &'a Face,
    blockers: Raised,
    /// D-119: the `ConditionDefined$` of the link being compiled when its condition is
    /// about one object — named once the link's own targets are known.
    pending_is: Option<&'a str>,
    /// D-291. The exact ETB root whose payment check was moved
    /// to a trigger or sacrifice instruction by the Oracle guard.
    entry_payment: Option<&'a Record>,
    /// D-387. The instruction whose matching entrant count is
    /// already included in the intervening condition.
    entry_others: Option<&'a Record>,
    /// A result variable bound only while translating one instruction chain.
    outcome: Option<(&'a str, card_model::Outcome)>,
    /// D-1153. The result of the die that was not chosen.
    other_die: Option<&'a str>,
    used_svars: BTreeSet<String>,
    tokens: BTreeSet<String>,
    has_x_cost: bool,
    /// Reading a spell's own `Cost$` (its additional costs): "pay X life" is X announced.
    spell_cost: bool,
    /// Compiling the body of a triggered ability (where "X" is not the X being paid).
    in_trigger: bool,
    /// Reading the `ValidCard$` of a "when this enters" trigger: "this card, if it also …"
    /// (`Card.Self+untapped`, `Card.Self+wasCastByYou`) may be read (D-111).
    self_props: bool,
    /// D-1036. Only the initial targeting instruction of this mode
    /// may claim the cross-mode different-player restriction.
    distinct_player_mode: Option<&'a Record>,
    /// A trigger without `TriggerZones$` was given the battlefield by one of D-111's classes
    /// (this card entering; combat and damage of this permanent or what it is attached to):
    /// the Oracle guard reads its trigger conditions for another zone. (The defaults in place
    /// before D-111 — leaving the battlefield, `Card.Self` entering or attacking — are not
    /// guarded: guarding them too blocks no compiled card but Viridian Harvest, wrongly — its
    /// "is put into a graveyard" is from the battlefield.)
    zone_defaulted: bool,
    /// The zone the activated ability being compiled works from ("this card" is then the
    /// card in that hand or graveyard).
    from_zone: ActivationZone,
    /// What the event of the trigger being compiled lets its ability refer to.
    trig: TrigCtx,
    /// Compiling a "whenever you cast [one of these types] spell" trigger: those types
    /// ("copy it for each other instant and sorcery spell you've cast before it this turn"
    /// counts the same kind).
    cast_kinds: Option<Vec<CardType>>,
    /// The trigger being compiled is "you may" as a whole (`OptionalDecider$`).
    optional_trigger: bool,
    /// Compiling the spell ability of an instant or sorcery ("exile this spell").
    in_spell: bool,
    /// Additional costs of the spell, found on its `SP$` line.
    additional: Vec<AbilityDef>,
    /// The filter of the card's `K:Enchant:<filter>` line, if it is an Aura.
    enchant: Option<&'a str>,
    /// The card is an Equipment (its statics may speak of the "equipped creature").
    equipment: bool,
    /// The script variables that hold abilities, parsed.
    records: &'a [(String, Record)],
    known: &'a Known,
    /// Abilities the card gives to other objects (`CardDef::granted`), as compiled so far.
    granted: Vec<AbilityDef>,
    /// Compiling an ability that another object is given (how deep): "this" is whatever
    /// has it, a permanent on the battlefield.
    granting: u8,
    /// D-1838. Only records on this branch are active. Reusing an SVar
    /// in another grant (including a sibling) is valid.
    grant_path: [Option<&'a Record>; 3],
    /// D-112: the triggered ability being given is the only one its grant names: a
    /// `Secondary$` on it only hides its text (there is no other line to join).
    lone_grant: bool,
    /// Compiling what an effect object carries: `EffectSource` is "this" (the source of
    /// the spell or ability that made it) and `IsRemembered` what it is about.
    in_effect: bool,
    /// The number of targets of the chain whose amount is being read (`None` outside an
    /// effect's amount): `Targeted$…` is about its one target.
    chain_targets: Option<usize>,
    /// The source slot while reading a DamageSource$ ParentTarget amount.
    damage_parent: Option<u8>,
    /// An amount just read is about the chain's target (`Targeted$…`).
    read_target: bool,
    /// The trigger bodies (by the name of what they execute) in which "its controller"
    /// was taken for "you" because the event's object is the source itself: a second
    /// event added to such an ability must be about the source too.
    it_is_you: BTreeSet<String>,
    /// The body being compiled took the event's object for the source (see `it_is_you`).
    took_it_for_this: bool,
    /// The trigger bodies in which "that player" was taken for "you": a second event
    /// added to such an ability must happen to you too.
    player_is_you: BTreeSet<String>,
    /// The body being compiled took "that player" for "you".
    took_player_for_you: bool,
    /// The line just compiled means nothing for the rules (only hints for Forge's AI): no
    /// ability, and nothing blocked.
    nothing: bool,
    /// Reading a filter the resolver turns into concrete mana value bounds.
    /// Never use this for targets or for a nested predicate in the count.
    counted_mana_value: bool,
    /// Compiling a chain whose "remembered" cards are its own (D-069): it remembers, and
    /// its last link forgets. Only there do `Remembered`, `IsRemembered`, `Remembered$…`
    /// mean "those cards".
    memory: bool,
    /// The zone of the objects the delayed ability being compiled remembers: its chain
    /// starts with them noted (taken by the chain's first mode).
    delayed_noted: Option<&'static str>,
    /// Compiling a delayed ability that remembers objects.
    in_delayed: bool,
    /// D-115: compiling the body of Forge's `RepeatEach` over players — the players it
    /// repeats for. The player Forge remembers in each repetition is "that player": an
    /// instruction for them is one instruction for all of them at once (CR 608.2e–f), with
    /// amounts about that player counted for each ([`Amount::PerPlayer`]).
    each: Option<PlayerRef>,
    /// That body remembers cards of its own, forgotten at its end in each repetition: what
    /// it counts of them is each player's own ([`Amount::PerPlayer`] of those they control).
    each_memory: bool,
}

/// The parameters with which a link of a chain remembers cards on the card (Forge's
/// `Remember…$`) in ordinary chains. Other parameters must have a separate,
/// explicitly scoped reader (for example D-1376) or block the card.
const REMEMBER: [&str; 11] = [
    "RememberFound",
    // A countered spell's mana value, for a delayed trigger of the chain (CR 603.7c).
    "RememberCounteredCMC",
    "RememberChanged",
    "RememberTargets",
    "RememberLKI",
    "RememberDestroyed",
    "RememberSacrificed",
    "RememberTokens",
    "RememberAmass",
    "RememberMilled",
    "RememberDiscarded",
];

/// Where "those cards" an instruction noted are, by Forge's zone names.
fn noted_zone(e: &Effect) -> Option<&'static str> {
    let dest = |d: &CardDest| match d {
        CardDest::Hand => "Hand",
        CardDest::Battlefield { .. }
        | CardDest::BattlefieldWithCounters { .. }
        | CardDest::BattlefieldAttacking { .. }
        | CardDest::AttackDefenderOrWalker => "Battlefield",
        CardDest::Graveyard => "Graveyard",
        CardDest::Exile => "Exile",
        CardDest::LibraryTop | CardDest::LibraryBottom | CardDest::Stay => "Library",
    };
    Some(match e {
        Effect::Exile { .. }
        | Effect::ExileUntilSourceLeaves { .. }
        | Effect::ExileGraveyard { .. } => "Exile",
        Effect::ReturnToHand { .. } | Effect::LinkedGroupToHands => "Hand",
        // CR 111.2, 614.6. The usual note captures each token
        // actually created, independent of its entry instructions.
        Effect::ReturnToBattlefield { .. }
        | Effect::CreateToken { .. }
        | Effect::CreateSizedToken { .. }
        | Effect::CreateTappedToken { .. }
        | Effect::CreateAttackingToken { .. }
        | Effect::CopyPermanent { .. }
        | Effect::GrantCreatedTokens { .. }
        | Effect::ChooseCounterRecipient { .. }
        | Effect::Bolster(_)
        | Effect::Amass { .. } => "Battlefield",
        Effect::Dig {
            note_revealed: true,
            ..
        } => "Revealed",
        Effect::PutInto { to, .. }
        | Effect::ChooseCards { to, .. }
        | Effect::Dig { to, .. }
        | Effect::DigUntil { found_to: to, .. }
        | Effect::MoveAll { to, .. } => dest(to),
        Effect::Destroy { .. }
        | Effect::DestroyAll(_)
        | Effect::DestroyByCombatHistory(_)
        | Effect::DestroyMatching { .. }
        | Effect::Sacrifice { .. }
        | Effect::SacrificeAll(_)
        | Effect::SacrificeChoice { .. }
        | Effect::ControllerSacrificesThis
        | Effect::ControllerSacrifices { .. }
        | Effect::SacrificeIt { .. }
        | Effect::SacrificeThis
        | Effect::EachPlayer(EachPlayerAction::SacrificeCreature(_))
        | Effect::EachPlayer(EachPlayerAction::Discard(_))
        | Effect::DiscardUpTo { .. }
        | Effect::Discard { .. }
        | Effect::DiscardHand { .. }
        | Effect::LinkedToGraveyards
        | Effect::Surveil { .. }
        | Effect::Mill { .. } => "Graveyard",
        Effect::ExileTop { .. }
        | Effect::ExileDamagedTop
        | Effect::ExileHandsFaceDown
        | Effect::ExileTopFaceDown
        | Effect::DivideThree(card_model::ThreeDestinations::HandBottomExile) => "Exile",
        Effect::Together(v) => {
            let zones: Vec<_> = v.iter().map(noted_zone).collect();
            return zones
                .first()
                .copied()
                .flatten()
                .filter(|z| zones.iter().all(|x| *x == Some(*z)));
        }
        Effect::EachTarget(inner) | Effect::May(inner) | Effect::CantBeRegenerated(inner) => {
            return noted_zone(inner);
        }
        _ => return None,
    })
}

/// D-115: is the instruction done to or by `players` — each of them, the same for each, so
/// that it is one action for all of them at once (CR 608.2f)? A noted one (the body of a
/// repetition remembering what it did) moves only that player's own cards.
fn for_players(e: &Effect, players: PlayerRef) -> bool {
    match e {
        Effect::LoseLife { who, .. }
        | Effect::SetLife { who, .. }
        | Effect::Draw { who, .. }
        | Effect::Mill { who, .. }
        | Effect::DiscardHand { who, .. }
        | Effect::Sacrifice { who, .. }
        | Effect::CreateToken { who, .. }
        | Effect::DealDamage {
            to: TargetRef::Players(who),
            ..
        } => *who == players,
        Effect::MoveAll {
            from: CardZone::Hand | CardZone::Graveyard,
            whose,
            ..
        } => *whose == players,
        Effect::Note(inner) => {
            for_players(inner, players)
                && !matches!(
                    **inner,
                    Effect::DealDamage { .. } | Effect::CreateToken { .. }
                )
        }
        Effect::If { test, then } => {
            !Rules::of(test).uses_per_player() && for_players(then, players)
        }
        _ => false,
    }
}

/// The kinds of ability a script gives to other objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Given {
    /// `AddAbility$` / `Abilities$`: an activated ability (`AB$ …`).
    Activated,
    /// CR 114.4. A command-zone ability granted to the emblem itself.
    EmblemActivated,
    /// `AddTrigger$` / `Triggers$`
    Triggered,
    /// An Equipment gives itself a damage trigger referring to its host.
    EquipmentTrigger,
    /// `AddStaticAbility$`
    Static,
    /// D-2414. An Aura grants this static ability to enchanted Equipment.
    EquipmentStatic,
    /// `staticAbilities$` granted to an animated permanent.
    AnimatedStatic { equipment: bool },
    /// `AddReplacementEffect$` / `Replacements$`
    Replacement,
}

/// A rule about one creature that Forge writes as a keyword and a card as a sentence:
/// "can't block", "prevent all damage that would be dealt to [it]". Not an ability of the
/// creature (CR 113.12).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hidden {
    CantAttack,
    CantBlock,
    /// A requirement or a restriction on the whole declaration (D-094): "can't attack
    /// alone", "must be blocked if able", "all creatures able to block it do so".
    Combat(Box<CombatRule>),
    /// Prevent all [combat] damage that would be dealt to it, or (`by_it`) by it.
    Prevent {
        by_it: bool,
        combat: Option<bool>,
    },
}

/// The rules a keyword text stands for, if it is one of those (with or without Forge's
/// `HIDDEN` mark, which only keeps it off the card's keyword line).
fn hidden_rules(text: &str) -> Option<Vec<Hidden>> {
    let text = text.strip_prefix("HIDDEN ").unwrap_or(text).trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    let prevent = |by_it, combat| Hidden::Prevent { by_it, combat };
    Some(match text {
        "CARDNAME can't block" => vec![Hidden::CantBlock],
        "CARDNAME can't attack" => vec![Hidden::CantAttack],
        "CARDNAME can't attack or block" => vec![Hidden::CantAttack, Hidden::CantBlock],
        // CR 506.5, 508.1c.
        "CARDNAME can only attack alone" => {
            vec![Hidden::Combat(Box::new(CombatRule::CanOnlyAttackAlone))]
        }
        "CARDNAME can't attack alone" => {
            vec![Hidden::Combat(Box::new(CombatRule::CantAttackAlone))]
        }
        // CR 506.5, 509.1b. The two restrictions apply at distinct steps.
        "CARDNAME can't block alone" => vec![Hidden::Combat(Box::new(CombatRule::CantBlockAlone))],
        "CARDNAME can't attack or block alone" => vec![
            Hidden::Combat(Box::new(CombatRule::CantAttackAlone)),
            Hidden::Combat(Box::new(CombatRule::CantBlockAlone)),
        ],
        // CR 509.1c: requirements of the defending player's creatures.
        "CARDNAME must be blocked if able" | "MustBeBlockedBy Creature" => {
            vec![Hidden::Combat(Box::new(CombatRule::MustBeBlocked))]
        }
        "All creatures able to block CARDNAME do so" => {
            vec![Hidden::Combat(Box::new(CombatRule::MustBeBlockedByAll))]
        }
        "Prevent all damage that would be dealt to CARDNAME" => vec![prevent(false, None)],
        "Prevent all damage that would be dealt by CARDNAME" => vec![prevent(true, None)],
        "Prevent all combat damage that would be dealt to CARDNAME" => {
            vec![prevent(false, Some(true))]
        }
        "Prevent all combat damage that would be dealt by CARDNAME" => {
            vec![prevent(true, Some(true))]
        }
        "Prevent all damage that would be dealt to and dealt by CARDNAME" => {
            vec![prevent(false, None), prevent(true, None)]
        }
        "Prevent all combat damage that would be dealt to and dealt by CARDNAME" => {
            vec![prevent(false, Some(true)), prevent(true, Some(true))]
        }
        _ => return None,
    })
}

/// Forge's optional draw as a cost on resolution (CR 118.12).
/// Restrict this to a single draw instruction for the controller.
fn draw_price(text: &str) -> Option<&str> {
    let n = text.strip_prefix("Draw<")?.strip_suffix("/You>")?;
    (n == "X" || n.parse::<u32>().is_ok_and(|n| n > 0)).then_some(n)
}

/// CR 118.12: accepting commits to the rest even if the draw is replaced
/// or X is zero. In particular, don't use IfDone's event-count test.
fn may_draw_then(amount: Amount, then: Effect) -> Effect {
    Effect::May(Box::new(Effect::Seq(vec![
        Effect::Draw {
            who: PlayerRef::You,
            amount,
        },
        then,
    ])))
}

/// What kind of cost a Forge `Cost$` text is, for a blocker's name ("mana", "PayLife",
/// "Sac", …).
fn cost_kind(cost: &str) -> String {
    let head: String = cost
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if head.is_empty() || cost.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
        "mana with colors".to_string()
    } else {
        head
    }
}

/// Can `a` be counted by a static ability (as `layers::count_amount` does) — not a value
/// that only exists while a spell or ability resolves (X, its target, what triggered it)?
fn static_countable(a: &Amount) -> bool {
    match a {
        Amount::Fixed(_)
        | Amount::Count(_)
        | Amount::TotalPower(_)
        | Amount::Among { .. }
        | Amount::BattlefieldAndGraveyards(_)
        | Amount::CountPair { .. }
        | Amount::ExtremeCountPair { .. }
        | Amount::MostControlled { .. }
        | Amount::FewestControlled { .. }
        | Amount::LargestGraveyard(_)
        | Amount::LargestHand(_)
        | Amount::MostDrawnThisTurn(_)
        | Amount::OpponentsWithLargerHands
        | Amount::PlayersWithHandAtMost(_)
        | Amount::OpponentsWithHandAtMost(_)
        | Amount::OpponentDrawsThisTurn
        | Amount::PlaneswalkerActivationsThisTurn
        | Amount::SacrificedThisTurn(_)
        | Amount::AllSacrificedThisTurn(_)
        | Amount::DiscardsThisTurn(_)
        | Amount::PlayersWhoDiscardedThisTurn
        | Amount::LifeBelowStarting
        | Amount::CommanderCasts
        | Amount::LinkedCardCount
        | Amount::OpponentsWithDraws(_)
        | Amount::OpponentsWithLandEntries(_)
        | Amount::OpponentsAttackedThisCombat
        | Amount::PlayersBeingAttacked(_)
        | Amount::OpponentsAttackedThisTurn
        | Amount::StartingLife
        | Amount::YourSpeed
        | Amount::CompletedDungeons
        | Amount::PlayersWithMore { .. }
        | Amount::HasInitiative
        | Amount::CardsInExileOwnedBy(_)
        | Amount::AllCardsInExile
        | Amount::OwnedExileWithCounter(_)
        | Amount::Revolt
        | Amount::Void
        | Amount::CastThisTurn { .. }
        | Amount::InGraveyards { .. }
        | Amount::CardsIn { .. }
        | Amount::Domain
        | Amount::Party
        | Amount::Devotion(_)
        | Amount::Greatest { .. }
        | Amount::GreatestCommanderManaValue
        | Amount::GreatestCommanderInPlayOrCommand
        | Amount::GreatestExileManaValue
        | Amount::HandSize
        | Amount::LifeTotal
        | Amount::AllUnspentMana
        | Amount::UnspentMana(_)
        | Amount::Players(_)
        | Amount::LifeAmong { .. }
        | Amount::Monarch(_)
        | Amount::HaveRingBearer
        | Amount::TemptationsAsBearer
        | Amount::RingBearerPower
        | Amount::EnduringStory
        | Amount::CitysBlessing
        | Amount::AllAttackersDeclared
        | Amount::CastTotalManaSpent
        | Amount::Converge
        | Amount::AttackersDeclared
        | Amount::NoncombatDamageOfColor(_)
        | Amount::MaxOpponentDamageThisTurn
        | Amount::DamageToOpponents
        | Amount::NoncombatDamageToOpponents
        | Amount::LifeThisTurn { .. }
        | Amount::PlayersWhoLost
        | Amount::PlayersWhoLostLife
        | Amount::PlayersWithGraveyardAtLeast(_)
        | Amount::OpponentsWhoLostLife
        | Amount::OpponentsWithLessLife
        | Amount::EnergyRemovedThisTurn
        | Amount::DescentsThisTurn
        | Amount::CountersPlacedThisTurn(_)
        | Amount::CountersOnThis(_)
        | Amount::AllCountersOnThis => true,
        Amount::Calc(base, _) => static_countable(base),
        Amount::IfAtLeast { .. } => false,
        _ => false,
    }
}

/// A hidden rule as an ability about `affected`. `None` if these can't be told apart from
/// other objects in a damage filter (several selectors at once).
fn hidden_ability(rule: Hidden, affected: &Affected) -> Option<AbilityDef> {
    let it = || match affected {
        Affected::This => Some(ObjFilter::This),
        Affected::Enchanted => Some(ObjFilter::Host),
        Affected::Remembered => Some(ObjFilter::Remembered),
        Affected::Pair => None,
        Affected::All(sel) => Some(ObjFilter::Matching(sel.clone())),
        Affected::InZones { .. } | Affected::Qualified { .. } => None,
    };
    Some(match rule {
        Hidden::CantAttack => AbilityDef::CombatRule {
            affected: affected.clone(),
            rule: CombatRule::CantAttack,
        },
        Hidden::CantBlock => AbilityDef::CombatRule {
            affected: affected.clone(),
            rule: CombatRule::CantBlock,
        },
        Hidden::Combat(rule) => AbilityDef::CombatRule {
            affected: affected.clone(),
            rule: *rule,
        },
        Hidden::Prevent { by_it, combat } => AbilityDef::Replacement {
            replaces: Replaces::Damage {
                unblocked: false,
                by_zone: None,
                untapped: false,
                delirium: false,
                your_turn: None,
                by: if by_it { Some(it()?) } else { None },
                to: if by_it {
                    DamageTo::Anything
                } else {
                    DamageTo::Permanent(it()?)
                },
                combat,
            },
            with: ReplaceWith::Prevent,
        },
    })
}

/// Script variables that only tell Forge's AI something, by the name a card that is given
/// them knows them under (`AddSVar$` of a variable written `SVar:<name>:<value>`).
const AI_HINTS: [&str; 12] = [
    "HasAttackEffect",
    "HasCombatEffect",
    "MustBeBlocked",
    "MustAttack",
    "EquipMe",
    "DontEquip",
    "EnchantMe",
    "SacMe",
    "DestroyWhenDamaged",
    "AITapDown",
    "EndOfTurnLeavePlay",
    "Targeting",
];

/// Complete script forms that grant play of a chosen exiled card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExileChoice {
    Discard,
    Own,
    Opponent,
    AfterMana,
}

/// Which instruction supplied the remembered card and viewing right.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrivateGrant {
    Active,
    Search,
    Dig,
    OwnDig,
    ControlledDig,
    OpponentBottom,
    Combat {
        source_controller: bool,
    },
    /// Only the top card is remembered after the source hits a player.
    SelfHit,
}

/// What a trigger's event gives its ability to refer to (Forge's `Triggered…` names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrigCtx {
    /// CR 603.4. The trigger owns both checks of this comparison.
    name_checked: bool,
    /// D-849. The trigger owns both checks of the life comparison.
    defender_life_checked: bool,
    /// CR 608.2i. The controller's bending history is available.
    bent: bool,
    /// CR 603.4. Match the subtraction to the intervening threshold.
    recipient_life_limit: Option<u32>,
    /// D-850. By whom a direct player attack was declared.
    direct_attack: Option<Who>,
    /// D-2451. Token restriction already applied to the attack count.
    attacker_tokens: Option<bool>,
    /// Names of the event's object ("it"): `TriggeredCard`, `TriggeredAttacker`, … (each
    /// also with `LKICopy` appended).
    it: &'static [&'static str],
    /// Names that mean the ability's own source.
    this: &'static [&'static str],
    /// The names of "that player": the player the event happened to (also written as
    /// the controller or owner of a card that is always theirs, like a card they drew).
    players: &'static [&'static str],
    /// "It" is the ability's own source ("when this creature dies"): its controller is
    /// "you" (CR 603.3a — the controller of the source when it triggered).
    it_is_this: bool,
    /// D-2563. The event identifies the enchanted player at upkeep.
    enchanted_player_upkeep: bool,
    /// "That player" is always the ability's controller ("at the beginning of your
    /// upkeep", "whenever you draw a card"): it is "you".
    player_is_you: bool,
    /// The expression for "that much".
    amount: Option<&'static str>,
    /// A single permanent entered. Exploration can still identify it via
    /// `TriggeredCardLKICopy` after it leaves (CR 701.44c).
    entered: bool,
    /// D-1903. One individual permanent received counters.
    counter_recipient: bool,
    /// The phase in which this trigger necessarily goes on the stack.
    phase: Option<card_model::PhaseBoundary>,
    /// A combat damage source is a permanent (CR 510).
    combat_source: bool,
    /// CR 120.9. The damage dealer identified by this ability
    /// is the creature this permanent was attached to at the hit.
    host_hit_player: bool,
    /// A single recipient which could be a permanent or a player.
    damage_recipient: bool,
    /// A permanent died: `TriggeredNewCardLKICopy` is the card it became in the graveyard.
    died: bool,
    /// D-1359. A permanent card put into your graveyard.
    graveyard_permanent: bool,
    /// D-2117. One card in a graveyard from anywhere.
    graveyard_card: bool,
    /// D-2144. The subject is the new graveyard object.
    library_arrival: bool,
    /// D-2268. The actual arrivals in your graveyard from your library.
    grouped_library_arrivals: bool,
    /// D-602. TriggerObjectsCards is the group that died.
    grouped_creature_deaths: bool,
    /// D-343. The first destination is the graveyard or exile.
    died_or_exiled: bool,
    /// The event's object left the battlefield (dies, leaves): Forge's `TriggeredCard`
    /// follows it to its new zone, `TriggeredCardLKICopy` is it as it last was (D-119).
    left: bool,
    /// A graveyard departure looks back too, but its subject
    /// was a card in the graveyard rather than a permanent.
    left_graveyard: bool,
    /// D-2134. Single battlefield departure in a general
    /// ChangesZone trigger. Only the snapshot supplies counters.
    departed_snapshot: bool,
    /// … and that permanent was the ability's own source.
    died_self: bool,
    /// D-550. A single sacrificed permanent and the card it became.
    sacrificed: bool,
    /// D-446. This player discarded one card, for "that card from your graveyard".
    discarded: bool,
    /// The enchanted or equipped permanent left the battlefield (CR 400.7f).
    host_left: bool,
    /// The spell's own cast trigger can use its announced X.
    cast_this: bool,
    /// The card's own cycling trigger can use the activation's X.
    cycle_x: bool,
    /// CR 702.140d. The source is the creature that just mutated.
    mutated: bool,
    /// CR 701.37c. The original number of its monstrosity X action.
    monstrous_x: bool,
    /// CR 715.2e. The triggering ability identifies the Saga.
    final_chapter: bool,
    /// D-679. Simultaneous mills supply one shared count.
    mill_batch: bool,
    /// CR 603.2c. One batch of counters received by the player.
    player_counter_batch: bool,
    /// A spell was cast: `TriggeredSpellAbility` is that spell.
    spell: bool,
    /// D-1814. A spell that cannot enter the battlefield on resolution.
    instant_or_sorcery: bool,
    triggering_spell_x: bool,
    /// A spell or ability targeted this: `TriggeredSourceSA` is it (D-089).
    targeting: bool,
    /// D-2201. Targeted by a spell. Its source card is the spell.
    targeting_spell: bool,
}

/// What one of Forge's `Triggered…` names stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    It,
    This,
}

impl Default for TrigCtx {
    fn default() -> Self {
        TrigCtx {
            it: &["TriggeredCard"],
            ..TrigCtx::NOTHING
        }
    }
}

impl TrigCtx {
    const NOTHING: TrigCtx = TrigCtx {
        it: &[],
        this: &[],
        players: &[],
        it_is_this: false,
        enchanted_player_upkeep: false,
        player_is_you: false,
        amount: None,
        name_checked: false,
        defender_life_checked: false,
        bent: false,
        recipient_life_limit: None,
        direct_attack: None,
        attacker_tokens: None,
        entered: false,
        counter_recipient: false,
        host_hit_player: false,
        combat_source: false,
        damage_recipient: false,
        phase: None,
        died: false,
        graveyard_permanent: false,
        graveyard_card: false,
        library_arrival: false,
        grouped_library_arrivals: false,
        grouped_creature_deaths: false,
        died_or_exiled: false,
        left: false,
        left_graveyard: false,
        departed_snapshot: false,
        died_self: false,
        sacrificed: false,
        discarded: false,
        host_left: false,
        cast_this: false,
        cycle_x: false,
        mutated: false,
        monstrous_x: false,
        final_chapter: false,
        mill_batch: false,
        player_counter_batch: false,
        spell: false,
        instant_or_sorcery: false,
        triggering_spell_x: false,
        targeting_spell: false,
        targeting: false,
    };

    fn named(&self, name: &str) -> Option<Named> {
        let base = name.strip_suffix("LKICopy").unwrap_or(name);
        if self.it.contains(&base) {
            Some(Named::It)
        } else if self.this.contains(&base) {
            Some(Named::This)
        } else {
            None
        }
    }

    fn of(when: &Trigger) -> TrigCtx {
        let about_source = |f: &ObjFilter| matches!(f, ObjFilter::This | ObjFilter::Host);
        match when {
            Trigger::PlayersDamaged {
                by: card_model::GroupDealer::OpponentsCreatures,
                ..
            } => TrigCtx {
                players: &["TriggeredSourcesController"],
                ..TrigCtx::NOTHING
            },
            Trigger::PlayersDamaged { .. } => TrigCtx {
                amount: Some("TriggeredPlayersTargets$Amount"),
                ..TrigCtx::NOTHING
            },
            Trigger::OpponentDealsDamageToYou => TrigCtx {
                players: &["TriggeredSourceController"],
                amount: Some("TriggerCount$DamageAmount"),
                ..TrigCtx::NOTHING
            },
            Trigger::ControlledSourceDamage(_) => TrigCtx::NOTHING,
            Trigger::SourceDamage { to, .. } => TrigCtx {
                players: if to.is_some() {
                    &["TriggeredTarget"]
                } else {
                    &[]
                },
                player_is_you: *to == Some(Who::You),
                damage_recipient: to.is_none(),
                amount: Some("TriggerCount$DamageAmount"),
                ..TrigCtx::NOTHING
            },
            Trigger::DamagePreventedToYou => TrigCtx {
                amount: Some("TriggerCount$DamageAmount"),
                ..TrigCtx::NOTHING
            },
            Trigger::Damage {
                per: DamagePer::Excess { together: true },
                ..
            } => TrigCtx::NOTHING,
            Trigger::Damage {
                per: DamagePer::SourceController,
                ..
            } => TrigCtx {
                players: &["TriggeredAttackingPlayer"],
                amount: Some("TriggerCount$DamageAmount"),
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            Trigger::Damage {
                by,
                to,
                per,
                combat,
            } => {
                let player = matches!(
                    to,
                    DamageTo::Player(_)
                        | DamageTo::RememberedPlayer
                        | DamageTo::PlayerWithMoreLands
                        | DamageTo::EnchantedPlayer
                );
                let own = *by == Some(ObjFilter::This);
                TrigCtx {
                    // The permanent dealt damage; or the one source of damage dealt to a
                    // player.
                    it: match to {
                        // CR 120.9. Grouping by source alone doesn't
                        // identify a permanent that was dealt damage.
                        DamageTo::Permanent(_) if *per != DamagePer::Source => &["TriggeredTarget"],
                        // CR 120.9. A single host is a permanent
                        // dealer even outside combat. A later move
                        // of the attachment cannot change it.
                        _ if *per == DamagePer::Source
                            && !own
                            && (*combat == Some(true) || *by == Some(ObjFilter::Host)) =>
                        {
                            &["TriggeredSource"]
                        }
                        DamageTo::Player(_)
                        | DamageTo::RememberedPlayer
                        | DamageTo::EnchantedPlayer
                            if !own && *per != DamagePer::Recipient =>
                        {
                            &["TriggeredSource"]
                        }
                        _ => &[],
                    },
                    this: if own { &["TriggeredSource"] } else { &[] },
                    // Damage grouped by source can span several recipients.
                    players: if player && *per != DamagePer::Source {
                        &["TriggeredTarget"]
                    } else {
                        &[]
                    },
                    player_is_you: matches!(to, DamageTo::Player(Who::You)),
                    amount: Some("TriggerCount$DamageAmount"),
                    host_hit_player: *by == Some(ObjFilter::Host)
                        && *per == DamagePer::Each
                        && matches!(to, DamageTo::Player(_)),
                    combat_source: *combat == Some(true),
                    phase: (*combat == Some(true)).then_some(card_model::PhaseBoundary::Combat),
                    ..TrigCtx::NOTHING
                }
            }
            Trigger::CountersPlaced {
                what: ObjFilter::This,
                how: card_model::CounterTrigger::First,
                kind: None,
                ..
            } => TrigCtx {
                this: &["TriggeredObject"],
                ..TrigCtx::NOTHING
            },
            Trigger::CountersPlaced { what, how, .. } => {
                use card_model::CounterTrigger;
                let own = *what == ObjFilter::This;
                TrigCtx {
                    counter_recipient: !own && *how == CounterTrigger::OneOrMore,
                    it: if own || *how == CounterTrigger::Group {
                        &[]
                    } else {
                        &["TriggeredCard"]
                    },
                    this: if own { &["TriggeredCard"] } else { &[] },
                    amount: matches!(how, CounterTrigger::OneOrMore | CounterTrigger::First)
                        .then_some("TriggerCount$Amount"),
                    ..TrigCtx::NOTHING
                }
            }
            Trigger::YouPutCounters { on } => TrigCtx {
                it: if on.is_some() {
                    // D-1378. named() strips an optional LKICopy suffix.
                    &["TriggeredObject"]
                } else {
                    &[]
                },
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            Trigger::PlayerCountersAdded { .. } => TrigCtx {
                player_counter_batch: true,
                players: &["TriggeredPlayer"],
                player_is_you: true,
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            Trigger::ActivatePermanent { by, .. } | Trigger::ActivateAnyPermanent(by) => TrigCtx {
                players: &["TriggeredActivator"],
                player_is_you: *by == Who::You,
                ..TrigCtx::NOTHING
            },
            Trigger::CommitsCrime(who) => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                ..TrigCtx::NOTHING
            },
            Trigger::DungeonCompleted
            | Trigger::RingTempted
            | Trigger::ChoosesRingBearer { .. } => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: true,
                ..TrigCtx::NOTHING
            },
            Trigger::Discovers(who) => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            Trigger::RolledDie { who, .. }
            | Trigger::RolledDice { who }
            | Trigger::RolledDiceResult { who } => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                amount: Some(if matches!(when, Trigger::RolledDice { .. }) {
                    "TriggerCountMax$Result"
                } else {
                    "TriggerCount$Result"
                }),
                ..TrigCtx::NOTHING
            },
            // The player is known. Don't assign one amount to simultaneous gains.
            Trigger::FlippedCoin { who, .. }
            | Trigger::Investigates { who, .. }
            | Trigger::Proliferates(who)
            | Trigger::SearchesOwnLibrary(who)
            | Trigger::FirstLife { who, .. } => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                ..TrigCtx::NOTHING
            },
            Trigger::ActiveOpponentGainsLife(_) => TrigCtx {
                players: &["TriggeredPlayer"],
                amount: Some("TriggerCount$LifeAmount"),
                ..TrigCtx::NOTHING
            },
            Trigger::GainsLife(who) | Trigger::LosesLife(who) | Trigger::PaysLife(who) => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                amount: Some("TriggerCount$LifeAmount"),
                ..TrigCtx::NOTHING
            },
            Trigger::PlaysLand { by, .. } => TrigCtx {
                players: &["TriggeredCardController"],
                player_is_you: *by == Who::You,
                it: &["TriggeredCard"],
                ..TrigCtx::NOTHING
            },
            Trigger::Milled { group, .. } => TrigCtx {
                amount: Some("TriggerCount$Amount"),
                mill_batch: *group == card_model::MillGroup::Batch,
                ..TrigCtx::NOTHING
            },
            Trigger::DiscardedByOpponent => TrigCtx {
                players: &["TriggeredCauseController"],
                ..TrigCtx::NOTHING
            },
            // CR 603.2c. A batch has a player and count, no single "it".
            Trigger::DiscardsMatching {
                who,
                one_or_more: true,
                ..
            } => TrigCtx {
                players: &["TriggeredPlayer"],
                player_is_you: *who == Who::You,
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            // The card drawn is in its owner's hand; the card discarded is in its owner's
            // graveyard: its controller and owner are the player who drew or discarded it.
            Trigger::ActiveDraw(_) | Trigger::ActiveOpponentDraws(_) => TrigCtx {
                players: &[
                    "TriggeredPlayer",
                    "TriggeredCardController",
                    "TriggeredCardOwner",
                ],
                ..TrigCtx::NOTHING
            },
            Trigger::EnchantedPlayerDraws => TrigCtx {
                players: &["TriggeredPlayer", "TriggeredCardOwner"],
                ..TrigCtx::NOTHING
            },
            Trigger::Draws { who, .. }
            | Trigger::DrawStepCard { who, .. }
            | Trigger::Discards(who)
            | Trigger::DiscardsMatching { who, .. } => TrigCtx {
                discarded: matches!(
                    when,
                    Trigger::Discards(_)
                        | Trigger::DiscardsMatching {
                            one_or_more: false,
                            ..
                        }
                ),
                players: &[
                    "TriggeredPlayer",
                    "TriggeredCardController",
                    "TriggeredCardOwner",
                ],
                player_is_you: *who == Who::You,
                ..TrigCtx::NOTHING
            },
            // Forge's `SpellCast`: `TriggeredActivator` is who cast it, and so is the
            // controller of the spell (`TriggeredCard`). The spell itself is no "it" here.
            // Forge's `BecomesTarget`: `TriggeredSourceSA` is the spell or ability,
            // `TriggeredSourceSAController` its controller.
            Trigger::PermanentTargeted { by, .. } => TrigCtx {
                it: &["TriggeredTarget"],
                players: if *by == Who::Opponent {
                    &[
                        "TriggeredSourceSAController",
                        "TriggeredSourceController",
                        "TriggeredActivator",
                    ]
                } else {
                    &["TriggeredSourceSAController", "TriggeredActivator"]
                },
                ..TrigCtx::NOTHING
            },
            Trigger::OpponentTargets { .. }
            | Trigger::OpponentTargetsCreatureOrSpell
            | Trigger::Ward
            | Trigger::BecomesTarget { .. }
            | Trigger::FirstTargetThisTurn { .. } => TrigCtx {
                players: &["TriggeredSourceSAController", "TriggeredActivator"],
                targeting_spell: matches!(
                    when,
                    Trigger::BecomesTarget {
                        only_spells: true,
                        ..
                    }
                ),
                targeting: true,
                ..TrigCtx::NOTHING
            },
            Trigger::CastThis
            | Trigger::CastThisSacrificed
            | Trigger::CastThisKicked(_)
            | Trigger::CastThisKicker(_) => TrigCtx {
                players: &["TriggeredActivator", "TriggeredCardController"],
                player_is_you: true,
                cast_this: true,
                ..TrigCtx::NOTHING
            },
            Trigger::FirstCastOfEach { .. }
            | Trigger::CastSharingCreatureType
            | Trigger::CastDuringCombat
            | Trigger::CastWhileAttacking => TrigCtx {
                players: &["TriggeredActivator", "TriggeredCardController"],
                spell: true,
                player_is_you: true,
                ..TrigCtx::NOTHING
            },
            Trigger::CastWithTargets(by) => TrigCtx {
                amount: Some("TriggeredSpellAbility>TargetedObjects$Amount"),
                players: &["TriggeredActivator", "TriggeredCardController"],
                player_is_you: *by == Who::You,
                spell: true,
                ..TrigCtx::NOTHING
            },
            Trigger::ChosenPlayerCasts
            | Trigger::OpponentCastChosenNumber { .. }
            | Trigger::ActiveCast(_)
            | Trigger::EnchantedPlayerCasts { .. }
            | Trigger::OutsideOwnTurnCast => TrigCtx {
                players: &["TriggeredActivator", "TriggeredCardController"],
                spell: true,
                ..TrigCtx::NOTHING
            },
            Trigger::Cast { by, .. }
            | Trigger::CastAfterFirst { by, .. }
            | Trigger::CastTargeting { by, .. }
            | Trigger::SpellCopied(by)
            | Trigger::CastUnowned(by) => TrigCtx {
                triggering_spell_x: crate::validation::links::observes_spell_x(when),
                instant_or_sorcery: matches!(when,Trigger::Cast { types,spells,.. }
                    if !types.is_empty() && spells.is_empty()
                    && types.iter().all(|t| matches!(t,CardType::Instant|CardType::Sorcery))),
                players: &["TriggeredActivator", "TriggeredCardController"],
                player_is_you: *by == Who::You,
                spell: true,
                ..TrigCtx::NOTHING
            },
            // Forge's `Phase`: `TriggeredPlayer` is the player whose step it is.
            Trigger::DuringPhase {
                phase: card_model::PhaseWindow::Combat,
                event,
            } => TrigCtx {
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::of(event)
            },
            Trigger::DuringTurn { event, .. }
            | Trigger::DuringPhase { event, .. }
            | Trigger::UntilActionTaken(event) => TrigCtx::of(event),
            Trigger::EntersWhileInGraveyard(_)
            | Trigger::CombatDamageWhileInGraveyard { .. }
            | Trigger::AttacksWhileInGraveyard(_)
            | Trigger::PlayerAttacksWhileInGraveyard(_)
            | Trigger::AttackCountWhileInGraveyard(_)
            | Trigger::EntersWhileInExile(_)
            | Trigger::CrimeWhileInGraveyard
            | Trigger::DayNightSwitch
            | Trigger::DrawWhileInGraveyard { .. }
            | Trigger::RingTemptedWhileInGraveyard
            | Trigger::ProliferatesWhileInGraveyard
            | Trigger::DayNightSwitchWhileInGraveyard
            | Trigger::TurnedFaceUpWhileInGraveyard
            | Trigger::CastWhileInGraveyard(_)
            | Trigger::MilledWhileInGraveyard { .. }
            | Trigger::DiesWhileInGraveyard(_) => TrigCtx::NOTHING,
            Trigger::ExiledCardOwnerEndStep | Trigger::EndStepIfStillExiled => TrigCtx::NOTHING,
            Trigger::ChosenOpponentEndStep => TrigCtx::of(&Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::Opponent,
            }),
            Trigger::StepWhileInGraveyard { step, whose } => TrigCtx::of(&Trigger::BeginningOf {
                step: *step,
                whose: *whose,
            }),
            Trigger::EnchantedPlayerStep { step, .. } => TrigCtx {
                enchanted_player_upkeep: *step == TriggerStep::Upkeep,
                ..TrigCtx::of(&Trigger::BeginningOf {
                    step: *step,
                    whose: Who::Any,
                })
            },
            Trigger::EnchantedFirstUpkeep => TrigCtx {
                players: &["TriggeredPlayer"],
                phase: Some(card_model::PhaseBoundary::Upkeep),
                ..TrigCtx::NOTHING
            },
            Trigger::EnchantedUpkeep => TrigCtx {
                it: &["Enchanted"],
                players: &["TriggeredPlayer", "EnchantedController"],
                ..TrigCtx::NOTHING
            },
            Trigger::BeginningOf { whose, .. } | Trigger::BecomesMonarch { who: whose, .. } => {
                TrigCtx {
                    players: &["TriggeredPlayer"],
                    player_is_you: *whose == Who::You,
                    phase: match when {
                        Trigger::BeginningOf {
                            step:
                                TriggerStep::PostcombatMain
                                | TriggerStep::PrecombatMain
                                | TriggerStep::EachMain
                                | TriggerStep::SecondMain,
                            ..
                        } => Some(card_model::PhaseBoundary::Main),
                        Trigger::BeginningOf {
                            step:
                                TriggerStep::EndCombat
                                | TriggerStep::BeginCombat
                                | TriggerStep::EndFirstCombat,
                            ..
                        } => Some(card_model::PhaseBoundary::Combat),
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            ..
                        } => Some(card_model::PhaseBoundary::FirstEnd),
                        _ => None,
                    },
                    ..TrigCtx::NOTHING
                }
            }
            Trigger::UnlockThisDoor => TrigCtx {
                it_is_this: true,
                player_is_you: true,
                ..TrigCtx::NOTHING
            },
            Trigger::FullyUnlockRoom => TrigCtx {
                player_is_you: true,
                ..TrigCtx::NOTHING
            },
            Trigger::WhileSuspended(_) | Trigger::FinalChapterTriggered => TrigCtx::NOTHING,
            Trigger::ManaAbilityResolves => TrigCtx {
                amount: Some("TriggeredSpellAbility$AmountManaProduced"),
                ..TrigCtx::NOTHING
            },
            Trigger::FinalChapterResolves => TrigCtx {
                final_chapter: true,
                ..TrigCtx::NOTHING
            },
            Trigger::BecomesCrewed | Trigger::FirstCrewedBy(_) => TrigCtx {
                this: &["TriggeredCard"],
                it_is_this: true,
                ..TrigCtx::NOTHING
            },
            Trigger::CounterRemovedFromThis(_) | Trigger::Evolves | Trigger::Mutates => TrigCtx {
                mutated: matches!(when, Trigger::Mutates),
                this: &["TriggeredCard", "TriggeredCardLKICopy"],
                it_is_this: true,
                ..TrigCtx::NOTHING
            },
            Trigger::BecomesRenowned(ObjFilter::This) => TrigCtx {
                this: &["TriggeredCard"],
                it_is_this: true,
                ..TrigCtx::NOTHING
            },
            Trigger::BecomesRenowned(_) => TrigCtx {
                it: &["TriggeredCard"],
                ..TrigCtx::NOTHING
            },
            Trigger::BecomesMonstrous => TrigCtx {
                monstrous_x: true,
                this: &["TriggeredCard"],
                it_is_this: true,
                ..TrigCtx::NOTHING
            },
            Trigger::ClassLevelReached(_)
            | Trigger::Explores { .. }
            | Trigger::Connives { .. }
            | Trigger::Foretell
            | Trigger::Foraged
            | Trigger::SacrificedFoodGroup
            | Trigger::Exerted => TrigCtx::NOTHING,
            // CR 508.3. The player who attacked is recorded even
            // if the defender was a planeswalker or the attackers left.
            Trigger::PlayerAttacksWhen { by, check }
                if matches!(
                    check.as_ref(),
                    AttackCheck::Against(_)
                        | AttackCheck::AgainstYouAtLeast(_)
                        | AttackCheck::AgainstYouAsMonarch
                ) =>
            {
                TrigCtx {
                    players: &["TriggeredAttackingPlayer"],
                    player_is_you: *by == Who::You,
                    amount: matches!(
                        check.as_ref(),
                        AttackCheck::Against(card_model::Attacked::Player(Who::You))
                    )
                    .then_some("TriggerObjectsAttackers$Amount"),
                    phase: Some(card_model::PhaseBoundary::Combat),
                    ..TrigCtx::NOTHING
                }
            }
            Trigger::PlayerAttacksWhen { .. } | Trigger::ExertedByThisCost => TrigCtx {
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            // Forge TriggerAttackersDeclared filters the triggering
            // list by ValidAttackers, exactly as EventFacts::amount.
            Trigger::PlayerAttacks { by, .. } | Trigger::OpponentAttacked(by) => TrigCtx {
                direct_attack: matches!(when, Trigger::OpponentAttacked(_)).then_some(*by),
                attacker_tokens: match when {
                    Trigger::PlayerAttacks {
                        with: Some(filter), ..
                    } => filter.token,
                    _ => None,
                },
                players: &["TriggeredAttackingPlayer"],
                player_is_you: *by == Who::You,
                amount: Some("TriggerObjectsAttackers$Amount"),
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            // CR 508.5: the player it attacks or the attacked planeswalker's controller.
            Trigger::Attacks(f)
            | Trigger::AttacksAlone(f)
            | Trigger::AttacksWhen { attacker: f, .. } => TrigCtx {
                it: &["TriggeredCard", "TriggeredAttacker"],
                it_is_this: *f == ObjFilter::This,
                players: &["TriggeredDefendingPlayer"],
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            Trigger::Blocks(_) => TrigCtx {
                it: &["TriggeredBlocker"],
                ..TrigCtx::NOTHING
            },
            Trigger::TappedForMana { .. } => TrigCtx {
                it: &["TriggeredCard"],
                players: &["TriggeredActivator"],
                ..TrigCtx::NOTHING
            },
            // Forge's TriggeredCard is the permanent whose status changed.
            Trigger::YouBend => TrigCtx {
                bent: true,
                ..TrigCtx::NOTHING
            },
            Trigger::Scry => TrigCtx {
                amount: Some("TriggerCount$ScryNum"),
                ..TrigCtx::NOTHING
            },
            Trigger::UntapsDuringYourUntap => TrigCtx {
                phase: Some(card_model::PhaseBoundary::CurrentBeginningStep),
                ..TrigCtx::NOTHING
            },
            Trigger::YourUntapGroup => TrigCtx {
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            Trigger::FirstTapThisTurn(f) => TrigCtx {
                it: &["TriggeredCard", "TriggeredCardLKICopy"],
                it_is_this: *f == ObjFilter::This,
                ..TrigCtx::NOTHING
            },
            Trigger::BecomesTapped(f)
            | Trigger::TappedOutsideDeclaration(f)
            | Trigger::BecomesUntapped(f)
            | Trigger::Transformed(f)
            | Trigger::TurnedFaceUp(f) => TrigCtx {
                it: &["TriggeredCard"],
                it_is_this: *f == ObjFilter::This,
                ..TrigCtx::NOTHING
            },
            Trigger::UnblockedAgainstPlayer(f) => TrigCtx {
                it: &["TriggeredAttacker"],
                it_is_this: *f == ObjFilter::This,
                players: &["TriggeredDefender", "TriggeredDefendingPlayer"],
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            Trigger::UnblockedAttackOnYou => TrigCtx {
                players: &["TriggeredAttackingPlayer"],
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            // Forge's `AttackerBlocked` / `AttackerUnblocked`: `TriggeredDefendingPlayer` is
            // the player the attacker attacks.
            Trigger::BecomesBlocked(f)
            | Trigger::Unblocked(f)
            | Trigger::UnblockedWhileInExile(f) => TrigCtx {
                it: &["TriggeredAttacker"],
                it_is_this: *f == ObjFilter::This,
                players: &["TriggeredDefendingPlayer"],
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            // "It" is the other creature.
            Trigger::BlockedBy { attacker, blocker } => {
                if about_source(blocker) {
                    TrigCtx {
                        it: &["TriggeredAttacker"],
                        this: if *blocker == ObjFilter::This {
                            &["TriggeredBlocker"]
                        } else {
                            &[]
                        },
                        ..TrigCtx::NOTHING
                    }
                } else {
                    TrigCtx {
                        it: &["TriggeredBlocker"],
                        this: if *attacker == ObjFilter::This {
                            &["TriggeredAttacker"]
                        } else {
                            &[]
                        },
                        ..TrigCtx::NOTHING
                    }
                }
            }
            // Several events for one ability: only what all of them give alike.
            Trigger::Any(v) => {
                let mut all = v.iter().map(TrigCtx::of);
                let Some(mut common) = all.next() else {
                    return TrigCtx::NOTHING;
                };
                for c in all {
                    common.entered &= c.entered;
                    common.combat_source &= c.combat_source;
                    if c.phase != common.phase {
                        common.phase = None;
                    }
                    if common
                        != (TrigCtx {
                            entered: common.entered,
                            combat_source: common.combat_source,
                            phase: common.phase,
                            ..c
                        })
                    {
                        return TrigCtx::NOTHING;
                    }
                }
                common
            }
            Trigger::OpponentDestroysNoncreature => TrigCtx {
                players: &["TriggeredCauser"],
                left: true,
                ..TrigCtx::default()
            },
            Trigger::PlayersAttackedBy(_)
            | Trigger::PlayedLinkedCard
            | Trigger::ChosenOpponentLoses
            | Trigger::PlayerLoses(_) => TrigCtx::NOTHING,
            Trigger::ChosenCreatureLeaves => TrigCtx {
                left: true,
                ..TrigCtx::NOTHING
            },
            Trigger::GoadedCombatantDies => TrigCtx {
                died: true,
                left: true,
                ..TrigCtx::default()
            },
            Trigger::Dies(f) | Trigger::DiesWithCounters { what: f, .. } => TrigCtx {
                died: true,
                left: true,
                died_self: matches!(f, ObjFilter::This | ObjFilter::ThisMatching(_)),
                host_left: f.requires_host(),
                it_is_this: matches!(f, ObjFilter::This | ObjFilter::ThisMatching(_)),
                ..TrigCtx::default()
            },
            Trigger::EntersDuringDeclareAttackers
            | Trigger::EntersKicked(_)
            | Trigger::EntersKicker(_)
            | Trigger::EntersIfGiftPromised => TrigCtx {
                it_is_this: true,
                entered: true,
                ..TrigCtx::default()
            },
            Trigger::Enters(f) if f.enchanted_player_controls() => TrigCtx {
                entered: true,
                players: &["TriggeredCardController"],
                ..TrigCtx::default()
            },
            Trigger::Enters(f) | Trigger::EntersNotByThisAbility(f) | Trigger::Leaves(f) => {
                TrigCtx {
                    // ("When this land enters untapped": it is this too, D-111.)
                    it_is_this: matches!(f, ObjFilter::This | ObjFilter::ThisMatching(_)),
                    entered: matches!(
                        when,
                        Trigger::Enters(_) | Trigger::EntersNotByThisAbility(_)
                    ),
                    left: matches!(when, Trigger::Leaves(_)),
                    host_left: matches!(when, Trigger::Leaves(ObjFilter::Host)),
                    ..TrigCtx::default()
                }
            }
            Trigger::Sacrifices { .. } => TrigCtx {
                sacrificed: true,
                ..TrigCtx::default()
            },
            // D-112: "one or more": no one object is "it"; "that many" is how many
            // (Forge's `TriggerCount$Amount`).
            Trigger::ChangesZone {
                one_or_more: true,
                what,
                from,
                ..
            } => TrigCtx {
                grouped_library_arrivals: when.your_library_arrival_group(),
                grouped_creature_deaths: when.grouped_creature_deaths(),
                phase: (matches!(from.as_slice(), [AffectZone::Battlefield])
                    && matches!(what,ObjFilter::Matching(s) if s.attacking==Some(true)))
                .then_some(card_model::PhaseBoundary::Combat),
                amount: Some("TriggerCount$Amount"),
                ..TrigCtx::NOTHING
            },
            // D-112: one object judged where it went is "it" there (CR 603.6: the ability
            // looks for it in that zone). One that left the battlefield or a graveyard is
            // gone from where it was; what it became is not named yet.
            // Forge's `TokenCreated`: `TriggeredCard` is the token, `TriggeredPlayer` who
            // made it; `TokenCreatedOnce` names no one token.
            Trigger::TokensCreated {
                by,
                one_or_more: false,
                ..
            } => TrigCtx {
                it: &["TriggeredCard"],
                players: &["TriggeredPlayer"],
                player_is_you: *by == Who::You,
                ..TrigCtx::NOTHING
            },
            Trigger::MainBeforeMana => TrigCtx::NOTHING,
            Trigger::FirstGraveyardLand
            | Trigger::GraveyardEntryGroup(_)
            | Trigger::GraveyardGroupWhileCounters { .. }
            | Trigger::NoManaEntryGroup(_)
            | Trigger::UnplayedLandGroup(_)
            | Trigger::LeavesWithoutDying { .. } => TrigCtx::NOTHING,
            Trigger::TokensCreated { .. } => TrigCtx::NOTHING,
            Trigger::ChangesZone { from, to, what, .. } if Trigger::looks_back(from, to) => {
                TrigCtx {
                    left: true,
                    died_or_exiled: when.died_or_exiled(),
                    left_graveyard: matches!(from.as_slice(), [AffectZone::Graveyard]),
                    departed_snapshot: from == &[AffectZone::Battlefield],
                    it_is_this: matches!(what, ObjFilter::This | ObjFilter::ThisMatching(_)),
                    ..TrigCtx::NOTHING
                }
            }
            // D-454. A single card in a graveyard identifies
            // its owner. Its former controller can be different.
            Trigger::ChangesZone {
                from,
                to,
                one_or_more: false,
                ..
            } if from.is_empty() && to == &[AffectZone::Graveyard] => TrigCtx {
                graveyard_card: when.graveyard_card_from_anywhere(),
                it: &["TriggeredCard"],
                players: &["TriggeredCardOwner"],
                ..TrigCtx::NOTHING
            },
            Trigger::EntersExceptFrom { .. } => TrigCtx {
                entered: true,
                it: &["TriggeredCard"],
                ..TrigCtx::NOTHING
            },
            Trigger::ChangesZone { to, .. } => TrigCtx {
                graveyard_permanent: when.your_graveyard_permanent(),
                library_arrival: matches!(when,Trigger::ChangesZone { from, one_or_more:false, .. }
                    if from == &[AffectZone::Library] && to == &[AffectZone::Graveyard]),
                entered: matches!(to.as_slice(), [AffectZone::Battlefield]),
                it: &["TriggeredCard"],
                ..TrigCtx::NOTHING
            },
            // Forge's `CounterAdded`: `TriggeredCard` is what the counters were put on —
            // the Saga itself.
            Trigger::Chapter(_) => TrigCtx {
                this: &["TriggeredCard"],
                ..TrigCtx::NOTHING
            },
            // D-389. No later references to the countered
            // spell or to the countering ability are bound here.
            Trigger::AttackEachPlayer { .. } => TrigCtx {
                direct_attack: Some(Who::You),
                phase: Some(card_model::PhaseBoundary::Combat),
                ..TrigCtx::NOTHING
            },
            Trigger::OpponentsLoseExactly(_)
            | Trigger::OpponentsLoseLife
            | Trigger::NoCounters(_)
            | Trigger::CounterThreshold { .. }
            | Trigger::ControlsNone(_)
            | Trigger::ControlThreshold { .. }
            | Trigger::TappedGroup(_)
            | Trigger::Expend(_)
            | Trigger::WinsClash
            | Trigger::Surveil
            | Trigger::SpellCountered { .. }
            | Trigger::Vanishing => TrigCtx::NOTHING,
            _ => TrigCtx::default(),
        }
    }

    fn is_player(&self, name: &str) -> bool {
        self.players.contains(&name)
    }
}

fn event_controlled(filter: &str) -> Option<&str> {
    let (plain, property) = filter.rsplit_once(['+', '.'])?;
    (property == "ControlledBy TriggeredPlayer"
        && !plain.split(['+', '.']).any(|p| p.trim().is_empty())
        && (plain.contains('.') || filter.as_bytes()[plain.len()] == b'.'))
        .then_some(plain)
}

/// A selector for cards outside the battlefield: there a card has no controller, and the
/// selector's `controller` stands for its owner ("a creature card you own in a graveyard").
fn owned(mut s: Selector) -> Selector {
    if s.owner != Who::Any {
        s.controller = std::mem::take(&mut s.owner);
    }
    s
}

/// A cost names the card only where the ability works from: `{T}` and "sacrifice this" on
/// the battlefield, "discard this card" in the hand, "exile this card from your graveyard"
/// in the graveyard.
fn zone_cost_fits(cost: &Cost, from: ActivationZone) -> bool {
    let on_battlefield =
        cost.tap || cost.sacrifice_self || cost.unattach_self || cost.exiles_or_returns_source();
    match from {
        ActivationZone::Battlefield => !cost.discard_self && !cost.exile_self,
        ActivationZone::Hand | ActivationZone::HandOrCommand => !on_battlefield && !cost.exile_self,
        ActivationZone::Command => cost.only_mana(),
        ActivationZone::Graveyard => !on_battlefield && !cost.discard_self,
    }
}

/// What the compiler needs to know about the whole card pool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// Every subtype (creature type, land type, artifact type, …) that exists. A word in a
    /// filter is taken as a subtype only if it is one of these — otherwise it is some
    /// property the compiler doesn't know, and the card is blocked rather than misread.
    pub subtypes: BTreeSet<String>,
    /// A bare */* token requires an instruction giving it both numbers.
    pub sized_tokens: BTreeSet<String>,
    /// A */N template needs only its power supplied at creation.
    pub fixed_toughness_tokens: std::collections::BTreeMap<String, u32>,
    /// A token Aura needs something to enchant (CR 303.4).
    pub aura_tokens: BTreeSet<String>,
    /// CR 111.3. Singular phrases with one quoted token ability
    /// from the already compiled and checked token definitions.
    pub quoted_tokens: std::collections::BTreeMap<String, String>,
}

impl Known {
    /// The subtypes used on the type lines of `scripts` (card or token script texts), and
    /// every creature type of CR 205.3m's list, which are subtypes whether or not a card in
    /// the pool has them (a pool of a few test cards names few).
    pub fn from_scripts<'s>(scripts: impl Iterator<Item = &'s str>) -> Known {
        // (Two-word types are one subtype, `card_model::split_subtypes`, CR 205.3b.)
        let mut subtypes: BTreeSet<String> = card_model::CREATURE_TYPES
            .iter()
            .map(|t| t.to_string())
            .collect();
        for text in scripts {
            for line in text.lines() {
                let Some(words) = line.strip_prefix("Types:") else {
                    continue;
                };
                for w in card_model::split_subtypes(words).iter().map(String::as_str) {
                    let super_or_card = card_type(w).is_some()
                        || matches!(
                            w,
                            "Basic" | "Legendary" | "Snow" | "World" | "Ongoing" | "Tribal"
                        );
                    // Words Forge's filters use for players and for kinds of object are
                    // never read as subtypes, whatever a joke card's type line says
                    // ("Planeswalker — You"): "You have hexproof" is not about permanents.
                    let filter_word = matches!(
                        w,
                        "You" | "Opponent" | "Player" | "Card" | "Permanent" | "Spell" | "Emblem"
                    );
                    if !super_or_card && !filter_word {
                        subtypes.insert(w.to_string());
                    }
                }
            }
        }
        Known {
            subtypes,
            ..Known::default()
        }
    }
}

const CARD_TYPES: [(&str, CardType); 9] = [
    ("Artifact", CardType::Artifact),
    ("Battle", CardType::Battle),
    ("Creature", CardType::Creature),
    ("Enchantment", CardType::Enchantment),
    ("Instant", CardType::Instant),
    ("Kindred", CardType::Kindred),
    ("Land", CardType::Land),
    ("Planeswalker", CardType::Planeswalker),
    ("Sorcery", CardType::Sorcery),
];

/// The tokens of a cost: separated by spaces, except inside `<…>`
/// (`Sac<1/Creature.Other/another creature>` is one token).
fn cost_tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth) = (None, 0u32);
    for (i, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(s) = start.take() {
                out.push(&text[s..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out
}

/// CR 303.4e. The Aura's controller can differ from the creature's.
fn enchanted_by_your_aura() -> Selector {
    Selector {
        types: vec![CardType::Creature],
        attachment: Some(AttachmentFilter::EnchantedBy {
            other: false,
            controller: Who::You,
        }),
        ..Selector::default()
    }
}

/// Require all semantic parameters exactly once. Text used only for
/// display does not change a nested instruction.
fn require_fields(r: &Record, fields: &[(&str, &str)]) -> Option<()> {
    (r.params
        .iter()
        .filter(|(k, _)| !TEXT_ONLY.contains(&k.as_str()))
        .count()
        == fields.len()
        && fields.iter().all(|(k, v)| r.get(k) == Some(*v)))
    .then_some(())
}

/// D-1467. Only an announced additional cost on the spell itself.
/// Other sources of X and other amounts need independent validation.
fn spell_waterbend_x(face: &Face) -> bool {
    let ([raise], [spell]) = (face.statics.as_slice(), face.abilities.as_slice()) else {
        return false;
    };
    require_fields(
        raise,
        &[
            ("Mode", "RaiseCost"),
            ("ValidCard", "Card.Self"),
            ("Activator", "You"),
            ("Type", "Spell"),
            ("Cost", "Waterbend<X>"),
            ("EffectZone", "All"),
        ],
    )
    .is_some()
        && spell.head() == Some(("SP", "ChangeZone"))
        && spell.get("Announce") == Some("X")
        && spell.get("TargetMin") == Some("X")
        && spell.get("TargetMax") == Some("X")
        && spell.get("Cost").is_none()
        && face.svars.get("X").is_some_and(|v| v == "Count$xPaid")
}

/// D-2002. The printed bound and announced variable must refer
/// to the same compulsory blight price on this spell.
fn spell_blight_x(face: &Face) -> bool {
    let ([raise], [spell]) = (face.statics.as_slice(), face.abilities.as_slice()) else {
        return false;
    };
    require_fields(
        raise,
        &[
            ("Mode", "RaiseCost"),
            ("ValidCard", "Card.Self"),
            ("Activator", "You"),
            ("Type", "Spell"),
            ("Cost", "Blight<X>"),
            ("EffectZone", "All"),
        ],
    )
    .is_some()
        && spell.head() == Some(("SP", "DamageAll"))
        && spell.get("Announce") == Some("X")
        && spell.get("Cost").is_none()
        && spell.get("NumDmg") == Some("X")
        && spell
            .get("XMax")
            .and_then(|n| face.svars.get(n))
            .is_some_and(|x| x == "Count$Valid Creature.YouCtrl$GreatestCardToughness")
        && face.svars.get("X").is_some_and(|v| v == "Count$xPaid")
}

/// D-1393, D-2246. A fixed generic discount by spell type or historic status.
/// "The next spell", a variable amount and other casters need other rules.
fn lasting_discount(r: &Record) -> bool {
    let (Some(valid), Some(amount)) = (r.get("ValidCard"), r.get("Amount")) else {
        return false;
    };
    (valid == "Card.Historic"
        || valid
            .split(',')
            .all(|kind| card_type(kind).is_some_and(|t| t != CardType::Land)))
        && amount.parse::<u32>().is_ok_and(|n| n > 0)
        && require_fields(
            r,
            &[
                ("Mode", "ReduceCost"),
                ("Activator", "You"),
                ("ValidCard", valid),
                ("Type", "Spell"),
                ("Amount", amount),
            ],
        )
        .is_some()
}

/// A `Mode$ Continuous` line with nothing but whom it affects and hints for Forge's AI.
fn only_ai_hints(rec: &Record) -> bool {
    rec.params.iter().all(|(k, _)| {
        matches!(
            k.as_str(),
            "Mode" | "Affected" | "AffectedDefined" | "AddSVar" | "Description" | "Secondary"
        )
    })
}

/// A word of a filter that names players, not cards (`You`, `Player.Opponent`).
fn player_word(head: &str) -> bool {
    matches!(head, "You" | "Player" | "Opponent")
}

/// Forge spells "return it to the battlefield instead" as two ChangeZone
/// links. Prove the same comparison splits the possible amounts into disjoint
/// halves. Test it just once before moving the target (CR 608.2h).
fn return_instead(effects: &[Effect]) -> Option<Effect> {
    let [
        Effect::If {
            test:
                Condition::Compare {
                    amount: low,
                    cmp,
                    n: max,
                },
            then: hand,
        },
        Effect::If {
            test:
                high @ Condition::Compare {
                    amount,
                    cmp: Cmp::AtLeast,
                    n: min,
                },
            then: field,
        },
    ] = effects
    else {
        return None;
    };
    if low != amount
        || !amount.stands_alone()
        || max.checked_add(1) != Some(*min)
        || !matches!((cmp, max), (Cmp::AtMost, _) | (Cmp::Exactly, 0))
        || !matches!(
            **hand,
            Effect::ReturnToHand {
                what: ObjRef::Target(0)
            }
        )
        || !matches!(
            **field,
            Effect::ReturnToBattlefield {
                what: ObjRef::Target(0)
            }
        )
    {
        return None;
    }
    Some(Effect::IfElse {
        test: high.clone(),
        then: field.clone(),
        otherwise: hand.clone(),
    })
}

fn monarch_check(rd: &Rd<'_>) -> Option<Who> {
    let who = match rd.rec.get("CheckDefinedPlayer")? {
        "You.isMonarch" => Who::You,
        "Opponent.isMonarch" => Who::Opponent,
        "Player.isMonarch" => Who::Any,
        _ => return None,
    };
    rd.get("CheckDefinedPlayer");
    Some(who)
}

fn monarch_condition(who: Who) -> Condition {
    Condition::Compare {
        amount: Amount::Monarch(who),
        cmp: Cmp::AtLeast,
        n: 1,
    }
}

/// Cards in the controller's own graveyard. Outside the battlefield
/// a selector's controller is the card's owner (D-069).
fn your_cards() -> Vec<Selector> {
    vec![Selector {
        controller: Who::You,
        ..Selector::default()
    }]
}

fn delirium_types() -> Amount {
    Amount::types_in_your_graveyard()
}

/// D-144. Each named expression chooses one of two fixed numbers.
/// Morbid checks a death this turn, including a token's death. Others
/// check the zone contents as the amount is used (CR 608.2h–i).
fn conditional_amount(word: &str, mut then: u32, mut otherwise: u32) -> Option<Amount> {
    let (test, at_least) = match word {
        "Morbid" => (
            Amount::EnteredThisTurn {
                to: AffectZone::Graveyard,
                from: Some(AffectZone::Battlefield),
                what: vec![Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                }],
            },
            1,
        ),
        "Threshold" => (
            Amount::CardsIn {
                zone: CardZone::Graveyard,
                cards: your_cards(),
            },
            7,
        ),
        "Delirium" => (delirium_types(), 4),
        "Revolt" => (Amount::Revolt, 1),
        "Void" => (Amount::Void, 1),
        "EnduringStory" => (Amount::EnduringStory, 1),
        "Blessing" => (Amount::CitysBlessing, 1),
        "Metalcraft" => (
            Amount::Count(Selector {
                types: vec![CardType::Artifact],
                controller: Who::You,
                ..Selector::default()
            }),
            3,
        ),
        "Hellbent" => {
            std::mem::swap(&mut then, &mut otherwise);
            (Amount::HandSize, 1)
        }
        _ => return None,
    };
    Some(Amount::IfAtLeast {
        test: Box::new(test),
        at_least,
        then,
        otherwise,
    })
}

/// What Forge's named conditions for ability words mean (CR 207.2c: an ability word has no
/// rules meaning; the card's text says it): threshold "seven or more cards in your
/// graveyard", delirium "four or more card types among cards in your graveyard",
/// metalcraft "three or more artifacts" you control, hellbent "no cards in hand".
fn ability_word_condition(word: &str) -> Option<Condition> {
    match word {
        "Delirium" => Some(Condition::Compare {
            amount: delirium_types(),
            cmp: Cmp::AtLeast,
            n: 4,
        }),
        "Threshold" => Some(Condition::CardsInGraveyard {
            cards: Selector::default(),
            at_least: 7,
        }),
        "Metalcraft" => Some(Condition::Control {
            what: Selector {
                types: vec![CardType::Artifact],
                controller: Who::You,
                ..Selector::default()
            },
            at_least: 3,
        }),
        "Hellbent" => Some(Condition::HandAtMost(0)),
        "EnduringStory" => Some(Condition::enduring_story()),
        "Blessing" => Some(Condition::Compare {
            amount: Amount::CitysBlessing,
            cmp: Cmp::AtLeast,
            n: 1,
        }),
        _ => None,
    }
}

fn revolt_condition() -> Condition {
    Condition::Compare {
        amount: Amount::Revolt,
        cmp: Cmp::AtLeast,
        n: 1,
    }
}

/// Conditions of a spell, an ability or a trigger, distinct from
/// Forge's activation restrictions or static-ability parameters.
fn controller_condition(word: &str) -> Option<Condition> {
    match word {
        "Revolt" => Some(revolt_condition()),
        _ => ability_word_condition(word),
    }
}

/// Intersect one Forge integer comparison with the other properties
/// in this alternative. An empty interval or unrepresentable endpoint
/// blocks the whole filter. Strict comparisons never wrap around.
fn narrow<T>(comparison: &str, min: &mut Option<T>, max: &mut Option<T>) -> Option<()>
where
    T: Copy + Ord + std::str::FromStr + Into<i64> + TryFrom<i64>,
{
    let (op, value) = comparison.split_at_checked(2)?;
    let n: T = value.parse().ok()?;
    let (floor, ceiling) = match op {
        "EQ" => (Some(n), Some(n)),
        "GE" => (Some(n), None),
        "LE" => (None, Some(n)),
        "GT" => (Some(T::try_from(n.into().checked_add(1)?).ok()?), None),
        "LT" => (None, Some(T::try_from(n.into().checked_sub(1)?).ok()?)),
        _ => return None,
    };
    if let Some(lo) = floor {
        *min = Some(min.map_or(lo, |old| old.max(lo)));
    }
    if let Some(hi) = ceiling {
        *max = Some(max.map_or(hi, |old| old.min(hi)));
    }
    (!matches!((*min, *max), (Some(lo), Some(hi)) if lo > hi)).then_some(())
}

fn card_type(word: &str) -> Option<CardType> {
    CARD_TYPES.iter().find(|(n, _)| *n == word).map(|(_, t)| *t)
}

/// D-779, D-1718. Inspect only the saved cost payment, never
/// the player's new hand or a subsequent discard.
fn paid_discard_test(filter: &str) -> Option<card_model::DiscardTest> {
    use card_model::DiscardTest as D;
    let word = filter.strip_prefix("Card.").unwrap_or(filter);
    Some(match word {
        "Land" => D::Land,
        "nonLand" => D::Nonland,
        _ if let Some(t) = card_type(word) => D::Type(t),
        _ => D::OfType(card_model::CreatureType::named(word)?),
    })
}

fn mana_letter(word: &str) -> Option<ManaType> {
    match word {
        "W" => Some(ManaType::White),
        "U" => Some(ManaType::Blue),
        "B" => Some(ManaType::Black),
        "R" => Some(ManaType::Red),
        "G" => Some(ManaType::Green),
        "C" => Some(ManaType::Colorless),
        _ => None,
    }
}

fn color(word: &str) -> Option<Color> {
    Some(match word {
        "White" => Color::White,
        "Blue" => Color::Blue,
        "Black" => Color::Black,
        "Red" => Color::Red,
        "Green" => Color::Green,
        _ => return None,
    })
}

/// The keywords the engine implements, by their name in a `K:` line or a `KW$` parameter.
pub fn keyword(name: &str) -> Option<Keyword> {
    Some(match name {
        "Deathtouch" => Keyword::Deathtouch,
        "Double Strike" => Keyword::DoubleStrike,
        "First Strike" => Keyword::FirstStrike,
        "Flash" => Keyword::Flash,
        "Retrace" => Keyword::Retrace,
        "Flying" => Keyword::Flying,
        "Haste" => Keyword::Haste,
        "Lifelink" => Keyword::Lifelink,
        "Menace" => Keyword::Menace,
        "Reach" => Keyword::Reach,
        "Trample" => Keyword::Trample,
        "Vigilance" => Keyword::Vigilance,
        "Defender" => Keyword::Defender,
        "Fear" => Keyword::Fear,
        "Hexproof" => Keyword::Hexproof,
        "Hexproof:Card.MonoColor:monocolored" => Keyword::HexproofFrom(Quality::Monocolored),
        "Hexproof:Card.MultiColor:multicolored" => Keyword::HexproofFrom(Quality::Multicolored),
        s if s.starts_with("Hexproof:") => {
            let quality = s.strip_prefix("Hexproof:")?;
            Keyword::HexproofFrom(match color(quality) {
                Some(c) => Quality::Color(c),
                None => Quality::CardType(card_type(quality)?),
            })
        }
        "Indestructible" => Keyword::Indestructible,
        "Intimidate" => Keyword::Intimidate,
        "Shroud" => Keyword::Shroud,
        "Shadow" => Keyword::Shadow,
        "Horsemanship" => Keyword::Horsemanship,
        "Skulk" => Keyword::Skulk,
        "Split second" => Keyword::SplitSecond,
        "Start your engines" => Keyword::StartYourEngines,
        "Storied" => Keyword::Storied,
        "Ascend" => Keyword::Ascend,
        s if s.starts_with("Landwalk:") => landwalk(s)?,
        "Infect" => Keyword::Infect,
        "Wither" => Keyword::Wither,
        // CR 702.26a (D-108).
        "Phasing" => Keyword::Phasing,
        "Decayed" => Keyword::Decayed,
        // CR 702.52. A printed ability or a grant on a card in a graveyard.
        k if k.starts_with("Dredge:") => {
            let n = k.strip_prefix("Dredge:")?;
            if !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Keyword::Dredge(n.parse::<u32>().ok().filter(|n| *n > 0)?)
        }
        // CR 702.164a: "toxic N".
        k if k.starts_with("Toxic:") => {
            let n = k["Toxic:".len()..].parse::<u32>().ok().filter(|n| *n > 0)?;
            Keyword::Toxic(n)
        }
        _ => return None,
    })
}

/// CR 702.14c. Forge KeywordWithType.java uses the first field
/// as the land filter and the optional second field for display.
fn landwalk(k: &str) -> Option<Keyword> {
    use card_model::LandwalkTest;
    let mut fields = k.strip_prefix("Landwalk:")?.split(':');
    let test = fields.next()?;
    if fields.count() > 1 {
        return None;
    }
    Some(Keyword::LandwalkWith(match test {
        "Desert" => LandwalkTest::Desert,
        "Land.nonBasic" => LandwalkTest::Nonbasic,
        "Land.Legendary" => LandwalkTest::Legendary,
        "Land.Artifact" => LandwalkTest::Artifact,
        "Land.Snow" => LandwalkTest::Snow(None),
        ty => {
            let kind = match ty.strip_suffix(".Snow").unwrap_or(ty) {
                "Plains" => BasicLandType::Plains,
                "Island" => BasicLandType::Island,
                "Swamp" => BasicLandType::Swamp,
                "Mountain" => BasicLandType::Mountain,
                "Forest" => BasicLandType::Forest,
                _ => return None,
            };
            if !ty.ends_with(".Snow") {
                return Some(Keyword::Landwalk(kind));
            }
            LandwalkTest::Snow(Some(kind))
        }
    }))
}

/// The keywords a `K:` line, `KW$` or `AddKeyword$` names: one, or several for a shorthand
/// ("protection from each color" is one protection per color, CR 702.16h). `None` if the
/// engine doesn't have it.
pub fn keywords(name: &str) -> Option<Vec<Keyword>> {
    if name == "Hexproof:Card.nonColorless:each color" {
        return Some(
            Color::ALL
                .into_iter()
                .map(|c| Keyword::HexproofFrom(Quality::Color(c)))
                .collect(),
        );
    }
    if name.starts_with("Protection") {
        return protection(name).map(|qs| qs.into_iter().map(Keyword::Protection).collect());
    }
    keyword(name).map(|k| vec![k])
}

/// The qualities of a protection keyword (CR 702.16, D-108; Forge `keyword/Protection.java`):
/// `Protection from <white|blue|black|red|green|colorless|each color|everything>` or
/// `Protection:<valid>[:<description>]` — the description is only what Forge displays. A
/// fourth field requires a separate Aura grant (CR 702.16n–p);
/// bare `Protection` and `ProtectionColor` are Forge's placeholders for "the protection
/// abilities of those cards" (`getSharedKeywords`), not keywords.
fn protection(name: &str) -> Option<Vec<Quality>> {
    if let Some(rest) = name.strip_prefix("Protection from ") {
        return Some(match rest {
            "white" => vec![Quality::Color(Color::White)],
            "blue" => vec![Quality::Color(Color::Blue)],
            "black" => vec![Quality::Color(Color::Black)],
            "red" => vec![Quality::Color(Color::Red)],
            "green" => vec![Quality::Color(Color::Green)],
            "colorless" => vec![Quality::Colorless],
            // CR 702.16h: one protection ability per color (Forge: `nonColorless`).
            "each color" => Color::ALL.iter().map(|&c| Quality::Color(c)).collect(),
            "everything" => vec![Quality::Everything],
            _ => return None,
        });
    }
    let rest = name.strip_prefix("Protection:")?;
    let fields: Vec<&str> = rest.split(':').collect();
    if fields.len() > 2 {
        return None;
    }
    protection_quality(fields[0].trim()).map(|q| vec![q])
}

/// A protection quality from the filter Forge judges the source with (`ValidSource$`; for
/// colors it is the source's color, the `…Source` forms).
fn protection_quality(valid: &str) -> Option<Quality> {
    Some(match valid {
        "Spell" => Quality::Spell,
        "Card.IsRingbearer" => Quality::RingBearer,
        "Permanent.ThisTurnCast" => Quality::PermanentCastThisTurn,
        s if let Some(n) = s.strip_prefix("Card.cmcLE")
            && n.bytes().all(|c| c.is_ascii_digit()) =>
        {
            Quality::ManaValueAtMost(n.parse().ok()?)
        }
        s if let Some(n) = s.strip_prefix("Card.cmcGE")
            && n.bytes().all(|c| c.is_ascii_digit()) =>
        {
            Quality::ManaValueAtLeast(n.parse().ok()?)
        }
        "Card.MultiColor" => Quality::Multicolored,
        "Card.MonoColor" => Quality::Monocolored,
        "Card.Colorless" => Quality::Colorless,
        "Card.ChosenColor" => Quality::ChosenColor,
        // CR 702.16k via 702.16i: "each of your opponents" (`ControlledBy Player.Opponent`).
        "Player.Opponent" => Quality::Opponents,
        "Snow" => Quality::Supertype(Supertype::Snow),
        v => match v.strip_prefix("Card.").and_then(color) {
            Some(c) => Quality::Color(c),
            None => match card_type(v) {
                Some(t) => Quality::CardType(t),
                None => Quality::CreatureType(card_model::CreatureType::named(v)?),
            },
        },
    })
}

/// The blocker for a keyword the engine doesn't have: its text, or for protection its shape.
fn keyword_blocker(k: &str) -> String {
    if !k.starts_with("Protection") {
        return format!("kw:{k}");
    }
    match k.strip_prefix("Protection:") {
        None if k == "Protection" || k == "ProtectionColor" => "kw:Protection placeholder".into(),
        None => format!("kw:{k}"),
        Some(rest) if rest.split(':').count() > 2 => "kw:Protection that doesn't remove".into(),
        Some(rest) => format!(
            "kw:Protection from {}",
            rest.split(':').next().unwrap_or(rest)
        ),
    }
}

/// A counter recipient in a permanent filter is on the battlefield, including
/// one receiving counters on entry (CR 122.6).
fn counter_recipient(f: &str) -> String {
    let alts: Vec<String> = f
        .split(',')
        .map(|a| {
            let (head, props) = a.trim().split_once('.').unwrap_or((a.trim(), ""));
            let props: Vec<&str> = props
                .split('+')
                .filter(|p| {
                    !p.is_empty() && !matches!(*p, "inZoneBattlefield" | "inRealZoneBattlefield")
                })
                .collect();
            if props.is_empty() {
                head.to_string()
            } else {
                format!("{head}.{}", props.join("+"))
            }
        })
        .collect();
    alts.join(",")
}

/// The kinds of counter a player can get that the engine has (CR 122.1): poison (122.1f),
/// energy (107.14), experience and rad (122.1i).
fn player_counter_kind(name: Option<&str>) -> Option<CounterKind> {
    match name? {
        "POISON" => Some(CounterKind::POISON),
        "ENERGY" => Some(CounterKind::ENERGY),
        "RAD" => Some(CounterKind::RAD),
        "EXPERIENCE" | "Experience" => Some(CounterKind::EXPERIENCE),
        _ => None,
    }
}

/// A hidden zone (CR 400.2): a card put there is seen by nobody else unless revealed.
fn hidden_dest(d: CardDest) -> bool {
    matches!(
        d,
        CardDest::Hand | CardDest::LibraryTop | CardDest::LibraryBottom
    )
}

/// CR 107.4e–f. The same Forge shard is used in printed, alternative and
/// activation costs. Two-type hybrid and single-color Phyrexian symbols.
fn compound_symbol(shard: &str) -> Option<&'static str> {
    Some(match shard {
        "WU" | "UW" => "{W/U}",
        "WB" | "BW" => "{W/B}",
        "UB" | "BU" => "{U/B}",
        "UR" | "RU" => "{U/R}",
        "BR" | "RB" => "{B/R}",
        "BG" | "GB" => "{B/G}",
        "RW" | "WR" => "{R/W}",
        "RG" | "GR" => "{R/G}",
        "GW" | "WG" => "{G/W}",
        "GU" | "UG" => "{G/U}",
        "CW" => "{C/W}",
        "CU" => "{C/U}",
        "CB" => "{C/B}",
        "CR" => "{C/R}",
        "CG" => "{C/G}",
        "WP" => "{W/P}",
        "UP" => "{U/P}",
        "BP" => "{B/P}",
        "RP" => "{R/P}",
        "GP" => "{G/P}",
        _ => return None,
    })
}

/// `ManaCost:` → our cost text. `Ok(None)` for "no cost".
pub fn mana_cost(text: &str) -> Result<Option<ManaCost>, String> {
    read_mana_cost(text, false)
}

// D-1282. A printed cost is announced on the casting path.
// Do not admit a split symbol on unrelated payment paths.
fn read_mana_cost(text: &str, printed: bool) -> Result<Option<ManaCost>, String> {
    if text == "no cost" {
        return Ok(None);
    }
    let mut out = String::new();
    for shard in text.split_whitespace() {
        if printed
            && let Some(c) = shard
                .strip_prefix('2')
                .map(|t| t.strip_prefix('/').unwrap_or(t))
            && matches!(c, "W" | "U" | "B" | "R" | "G")
        {
            out.push_str(&format!("{{2/{c}}}"));
            continue;
        }
        // CR 107.4f. Only printed costs go through the
        // hybrid expansion before the Phyrexian announcement.
        if printed
            && let Some(pair) = shard.strip_suffix('P')
            && pair.len() == 2
            && pair.bytes().all(|b| b"WUBRG".contains(&b))
            && let Some(symbol) = compound_symbol(pair)
        {
            out.push_str(symbol.trim_end_matches('}'));
            out.push_str("/P}");
            continue;
        }
        if let Some(symbol) = compound_symbol(shard) {
            out.push_str(symbol);
            continue;
        }
        let ok = shard.parse::<u32>().is_ok()
            || matches!(shard, "W" | "U" | "B" | "R" | "G" | "C" | "X");
        if !ok {
            return Err(format!("mana:{shard}"));
        }
        out.push_str(&format!("{{{shard}}}"));
    }
    ManaCost::parse(&out)
        .map(Some)
        .map_err(|_| format!("mana:{text}"))
}

fn modal_price_keyword(k: &str) -> bool {
    matches!(k, "Spree" | "Tiered") || k.starts_with("Escalate:")
}

/// CR 702.151a. Each route must agree with the printed price.
/// Keep the number of energy symbols bounded by the actual text.
fn reconfigure_prices(text: &str, oracle: Option<&str>) -> Option<[AbilityDef; 2]> {
    let (mana, alternative) = text
        .split_once(':')
        .map_or((text, None), |(m, e)| (m, Some(e)));
    let cost = mana_cost(mana).ok()??;
    if mana.trim().is_empty() || cost.has_x() {
        return None;
    }
    let Some(other) = alternative else {
        return (printed_keyword_cost(oracle, "Reconfigure")? == cost)
            .then(|| card_model::reconfigure(cost));
    };
    let energy = other
        .strip_prefix("PayEnergy<")?
        .strip_suffix('>')?
        .parse::<u32>()
        .ok()?;
    let price = oracle?
        .split("\\n")
        .find_map(|line| line.trim().strip_prefix("Reconfigure"))?;
    let printed = price
        .split_once(" (")
        .map_or(price, |(p, _)| p)
        .trim_end_matches('.');
    let (base, symbols) = printed
        .trim()
        .strip_prefix('—')?
        .trim_start()
        .strip_prefix("Pay ")?
        .split_once(" or ")?;
    let n = symbols.matches("{E}").count();
    if energy == 0
        || n != energy as usize
        || symbols.len() != 3 * n
        || ManaCost::parse(base).ok()? != cost
    {
        return None;
    }
    Some(card_model::reconfigure_with_energy(cost, energy))
}

/// Read the printed mana symbols independently of Forge's keyword parameter.
fn printed_keyword_cost(oracle: Option<&str>, keyword: &str) -> Option<ManaCost> {
    let printed = oracle?.split("\\n").find_map(|line| {
        line.trim()
            .strip_prefix(keyword)?
            .strip_prefix(' ')?
            .split_whitespace()
            .next()
    })?;
    ManaCost::parse(printed).ok()
}

impl<'a> Tx<'a> {
    fn block(&mut self, what: impl Into<String>) {
        self.blockers.insert(what.into());
    }

    /// A line that produced nothing must have said why. If no blocker was recorded since
    /// `before` (a count of blockers), the line would silently vanish from the card: that
    /// is a hole in the compiler, and the card is blocked for it.
    fn explained(&mut self, before: usize, what: &str) {
        if self.blockers.len() == before {
            self.block(format!("unexplained:{what}"));
        }
    }

    fn svar(&mut self, name: &str) -> Option<&'a str> {
        // A result variable can have an initial Number$0. Only a
        // direct read of the active binding can use the actual value.
        if self.outcome.is_some_and(|(bound, _)| name == bound) || self.other_die == Some(name) {
            self.block("expr:indirect use of result");
            return None;
        }
        // D-872. The announcement replaces the initial zero. Only
        // the linked payment and reduction consume this value.
        if name == "Exiled"
            && self
                .face
                .abilities
                .iter()
                .any(|r| r.get("Announce") == Some(name))
        {
            self.block("expr:unbound exile count");
            return None;
        }
        let v = self.face.svars.get(name)?;
        self.used_svars.insert(name.to_string());
        Some(v.as_str())
    }

    /// The filter of a trigger's `ValidCard$`.
    /// Is the card a permanent card (not an instant or sorcery)?
    /// Does the card say "reveal" anywhere (CR 701.20)? Without known Oracle text, what
    /// the script says stands.
    fn oracle_reveals(&self) -> bool {
        self.face
            .oracle
            .as_ref()
            .is_none_or(|o| o.to_lowercase().contains("reveal"))
    }

    /// Does the card's Oracle text say this (lowercase)? Without known Oracle text: no.
    fn oracle_says(&self, words: &str) -> bool {
        self.face
            .oracle
            .as_ref()
            .is_some_and(|o| o.to_lowercase().replace('’', "'").contains(words))
    }

    /// D-1641. Resolve contradictory Dig flags only for a single,
    /// complete private look with a matching optional reveal.
    fn oracle_private_dig(
        o: &str,
        count: Option<&Amount>,
        valid: Option<&str>,
        take: Option<&Take>,
    ) -> bool {
        let (Some(Amount::Fixed(n @ 2..)), Some(valid)) = (count, valid) else {
            return false;
        };
        let mentions = if take == Some(&Take::Any) { 2 } else { 1 };
        if o.matches("look at the top").count() != 1 || o.matches("reveal").count() != mentions {
            return false;
        }
        let kinds = valid.to_ascii_lowercase();
        let kinds = kinds.split(',').map(str::trim).collect::<Vec<_>>();
        if kinds.len() > 2
            || kinds
                .iter()
                .any(|kind| kind.is_empty() || !kind.bytes().all(|c| c.is_ascii_lowercase()))
        {
            return false;
        }
        let what = kinds.join(" or ");
        let choice = match take {
            Some(Take::UpTo(1)) => {
                let what = card_model::describe::with_article(&what);
                format!("{what} card from among them and put it into your hand")
            }
            Some(Take::Any) => format!(
                "any number of {what} cards from among them and put the revealed cards into your hand"
            ),
            _ => return false,
        };
        o.contains(&format!("look at the top {} cards of your library. you may reveal {choice}. put the rest on the bottom of your library in a random order.",card_model::describe::num(*n)))
    }

    /// D-117: how the card shows another player's hand — "target player reveals their
    /// hand" (CR 701.20a) or "look at target player's hand" (701.20e); `None` if it says
    /// neither, both, or the Oracle text isn't known (a script's own choice is not
    /// trusted: Forge shows a hand to the chooser either way).
    fn hand_shown_by_oracle(&self) -> Option<HandShown> {
        let reveals = [
            "reveals their hand",
            "reveals his or her hand",
            "reveal their hands",
        ]
        .iter()
        .any(|w| self.oracle_says(w));
        let looks = self.oracle_says("look at") && self.oracle_says("'s hand");
        match (reveals, looks) {
            (true, false) => Some(HandShown::Revealed),
            (false, true) => Some(HandShown::LookedAt),
            _ => None,
        }
    }

    /// CR 702.33e. Only a printed, linked kicker.
    fn has_kicker(&self) -> bool {
        self.granting == 0
            && !self.in_effect
            && self
                .face
                .keywords
                .iter()
                .any(|k| k.starts_with("Kicker:") || k.starts_with("Multikicker:"))
    }

    fn has_prowl(&self) -> bool {
        self.granting == 0
            && !self.in_effect
            && self.face.keywords.iter().any(|k| k.starts_with("Prowl:"))
    }

    fn has_paired_kicker(&self) -> bool {
        self.has_kicker()
            && self.face.keywords.iter().any(|k| {
                k.strip_prefix("Kicker:")
                    .is_some_and(|costs| costs.contains(':'))
            })
    }

    fn has_multikicker(&self) -> bool {
        self.granting == 0
            && !self.in_effect
            && self
                .face
                .keywords
                .iter()
                .any(|k| k.starts_with("Multikicker:"))
    }

    fn permanent(&self) -> bool {
        // What is given an ability is on the battlefield.
        self.granting > 0
            || !self
                .face
                .types
                .iter()
                .any(|t| t == "Instant" || t == "Sorcery")
    }

    // ------------------------------------------------------------------ amounts

    fn token_script(&mut self, key: &str) {
        if key.starts_with(card_model::NAMED_TOKEN_PREFIX) {
            self.block("Token:expected token script");
        }
        self.tokens.insert(key.into());
    }

    /// A token template needs explicit values for all its stars.
    fn ordinary_token(&mut self, token: &str) {
        if self.known.aura_tokens.contains(token) {
            self.block("Token:unspecified Aura host");
        }
        if self.known.sized_tokens.contains(token)
            || self.known.fixed_toughness_tokens.contains_key(token)
        {
            self.block("Token:missing base power and toughness");
        }
        self.token_script(token);
    }

    /// "Its power and its toughness" can name two independent values,
    /// both read off this permanent when the tokens are made. Neither
    /// is a shared X for the rest of this resolution.
    fn token_stat(&mut self, name: &str, chain: &mut Chain) -> Option<Amount> {
        if self.in_trigger
            && self.trig.grouped_creature_deaths
            && self
                .face
                .svars
                .get(name)
                .is_some_and(|v| v == "TriggerObjectsCards$CardPower")
        {
            self.svar(name)?;
            return Some(Amount::DyingGroupPower);
        }
        if matches!(
            self.face.svars.get(name).map(String::as_str),
            Some("Count$CardPower" | "Count$CardToughness")
        ) {
            return self.expr(name);
        }
        let value = self.amount(name, chain)?;
        if value.per_player() {
            self.block("Token:per-player size");
            return None;
        }
        if value == Amount::X && chain.x.as_ref().is_some_and(|(key, _)| key != name) {
            self.block("Token:shared X overwritten");
            return None;
        }
        Some(value)
    }

    /// The record of a script variable that holds an ability.
    fn sub(&mut self, name: &str) -> Option<&'a Record> {
        self.used_svars.insert(name.to_string());
        let records = self.records;
        records
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r)
            .or_else(|| {
                self.block(format!("svar:missing {name}"));
                None
            })
    }

    /// `K:Chapter:<N>:<SVar1>,…,<SVarN>` (CR 715.2): a Saga's chapter abilities, the i-th
    /// SVar being chapter i's effect. "I, II — [effect]" names the same SVar twice: two
    /// abilities (CR 715.2c), as Forge makes them.
    fn chapters(&mut self, rest: &str) -> Option<Vec<AbilityDef>> {
        let (n, names) = rest.split_once(':')?;
        let names: Vec<&str> = names.split(',').map(str::trim).collect();
        if n.parse::<usize>().ok() != Some(names.len()) || names.iter().any(|s| s.is_empty()) {
            self.block("kw:Chapter shape");
            return None;
        }
        let mut out = Vec::new();
        for (i, name) in names.into_iter().enumerate() {
            let when = Trigger::Chapter(i as u32 + 1);
            let rec = self.sub(name)?;
            self.in_trigger = true;
            self.optional_trigger = false;
            self.trig = TrigCtx::of(&when);
            self.took_it_for_this = false;
            self.took_player_for_you = false;
            let body = self.body(rec, true, "DB");
            self.in_trigger = false;
            self.trig = TrigCtx::default();
            self.took_it_for_this = false;
            self.took_player_for_you = false;
            out.push(AbilityDef::Triggered {
                when,
                intervening_if: None,
                body: body?,
                once_each_turn: false,
            });
        }
        Some(out)
    }
}

/// The comparison that holds exactly when `cmp n` doesn't; `None` if `cmp n` always or
/// never holds.
/// A step of Forge's `Phase$` (docs/forge/triggers-statics-replacements-keywords.md).
/// A zone as Forge's triggers name it (`ZoneType`); the zones of the rules only (CR 400.1).
fn trigger_zone(name: &str) -> Option<AffectZone> {
    Some(match name {
        "Battlefield" => AffectZone::Battlefield,
        "Graveyard" => AffectZone::Graveyard,
        "Hand" => AffectZone::Hand,
        "Library" => AffectZone::Library,
        "Exile" => AffectZone::Exile,
        "Stack" => AffectZone::Stack,
        "Command" => AffectZone::Command,
        _ => return None,
    })
}

fn phase_step(name: &str) -> Option<TriggerStep> {
    match name {
        "Upkeep" => Some(TriggerStep::Upkeep),
        "Draw" => Some(TriggerStep::DrawStep),
        // CR 513.1a: "at end of turn" is "at the beginning of the end step".
        "End of Turn" | "End Of Turn" => Some(TriggerStep::EndStep),
        "BeginCombat" => Some(TriggerStep::BeginCombat),
        "EndCombat" => Some(TriggerStep::EndCombat),
        "Main1" => Some(TriggerStep::PrecombatMain),
        "Main2" => Some(TriggerStep::PostcombatMain),
        _ => None,
    }
}

fn negate(cmp: Cmp, n: u32) -> Option<(Cmp, u32)> {
    match cmp {
        Cmp::AtLeast => Some((Cmp::AtMost, n.checked_sub(1)?)),
        Cmp::AtMost => Some((Cmp::AtLeast, n.checked_add(1)?)),
        Cmp::Exactly => Some((Cmp::Not, n)),
        Cmp::Not => Some((Cmp::Exactly, n)),
    }
}

/// Several selectors that differ only in one "at least one of" list — card type, subtype
/// or color — each naming one, are one selector: "Island.YouCtrl,Mountain.YouCtrl" is
/// "an Island or a Mountain you control" (X∧a ∨ X∧b = X∧(a∨b)).
fn merge(sels: &[Selector]) -> Option<Selector> {
    if let [one] = sels {
        return Some(one.clone());
    }
    merge_on(sels, |s| &mut s.types)
        .or_else(|| merge_on(sels, |s| &mut s.subtypes))
        .or_else(|| merge_on(sels, |s| &mut s.colors))
        .or_else(|| merge_two_types(sels))
}

/// Alternatives that each ask for two card types and share one ("artifact creature or land
/// creature": `Creature.Artifact,Creature.Land`) are one selector: the shared type is
/// required (`all_types`), one of the others is (`types`): D-104.
fn merge_two_types(sels: &[Selector]) -> Option<Selector> {
    if sels
        .iter()
        .any(|s| s.types.len() != 1 || s.all_types.len() != 1)
    {
        return None;
    }
    let first = &sels[0];
    let common = [first.types[0], first.all_types[0]].into_iter().find(|t| {
        sels.iter()
            .all(|s| s.types[0] == *t || s.all_types[0] == *t)
    })?;
    let swapped: Vec<Selector> = sels
        .iter()
        .map(|s| {
            let other = if s.types[0] == common {
                s.all_types[0]
            } else {
                s.types[0]
            };
            Selector {
                types: vec![other],
                all_types: vec![common],
                ..s.clone()
            }
        })
        .collect();
    merge_on(&swapped, |s| &mut s.types)
}

/// [`merge`] over one list of the selector.
fn merge_on<T: Clone + PartialEq>(
    sels: &[Selector],
    field: fn(&mut Selector) -> &mut Vec<T>,
) -> Option<Selector> {
    let mut rest: Option<Selector> = None;
    let mut any_of: Vec<T> = Vec::new();
    for s in sels {
        let mut bare = s.clone();
        let v = std::mem::take(field(&mut bare));
        let [one] = v.as_slice() else {
            return None;
        };
        match &rest {
            None => rest = Some(bare),
            Some(r) if *r == bare => {}
            Some(_) => return None,
        }
        if !any_of.contains(one) {
            any_of.push(one.clone());
        }
    }
    let mut out = rest?;
    *field(&mut out) = any_of;
    Some(out)
}

/// A list of alternatives with those that are just a card type ("Artifact", "Enchantment")
/// folded into one selector, placed where the first of them was.
fn merge_bare(sels: Vec<Selector>) -> Vec<Selector> {
    let bare = |s: &Selector| {
        s.types.len() == 1
            && Selector {
                types: Vec::new(),
                ..s.clone()
            } == Selector::default()
    };
    let mut out: Vec<Selector> = Vec::new();
    let mut folded: Option<usize> = None;
    for s in sels {
        match (bare(&s), folded) {
            (true, Some(i)) => out[i].types.extend(s.types),
            (true, None) => {
                folded = Some(out.len());
                out.push(s);
            }
            (false, _) => out.push(s),
        }
    }
    out
}

/// A `ChangeZone` aimed at a player who chooses cards from their own
/// zone. D-1446 also allows mandatory exile from that player's public
/// graveyard. Another chooser is [`another_player_chooses`].
fn targeted_player_chooses(rec: &Record) -> bool {
    rec.get("Chooser") == Some("Targeted")
        && (matches!(rec.get("Origin"), Some("Hand" | "Library"))
            || (rec.get("Origin") == Some("Graveyard")
                && rec.get("Destination") == Some("Exile")
                && rec.get("Mandatory") == Some("True")
                && rec.get("DefinedPlayer").is_some()))
        && matches!(
            rec.get("ValidTgts"),
            Some("Opponent" | "Player" | "Player.Opponent")
        )
        && matches!(
            rec.get("DefinedPlayer"),
            None | Some("Targeted" | "TargetedPlayer")
        )
}

/// D-117: a hidden-zone `ChangeZone` in a targeted player's hand or library where the
/// activator picks: "you choose a nonland card from it" (`Chooser$ You`), "search target
/// player's library" (no `Chooser$` and no `DefinedPlayer$`: Forge's decider is then the
/// activator, in the target's zone).
fn another_player_chooses(rec: &Record) -> bool {
    matches!(rec.get("Origin"), Some("Hand" | "Library"))
        && matches!(
            rec.get("ValidTgts"),
            Some("Opponent" | "Player" | "Player.Opponent")
        )
        && match rec.get("Chooser") {
            Some("You") => matches!(
                rec.get("DefinedPlayer"),
                None | Some("Targeted" | "TargetedPlayer")
            ),
            None => rec.get("DefinedPlayer").is_none(),
            Some(_) => false,
        }
}

/// An expression with its numbers and filters blanked, for grouping blockers.
fn shape(v: &str) -> String {
    let head: String = v
        .chars()
        .map(|c| if c.is_ascii_digit() { 'N' } else { c })
        .collect();
    let head = head.split('/').next().unwrap_or("").to_string();
    match head.split_once("Valid ") {
        Some((a, _)) => format!("{a}Valid <filter>"),
        None => head.chars().take(40).collect(),
    }
}

/// Lines of script variables that hold abilities, parsed once.
fn ability_records(face: &Face) -> Vec<(String, Record)> {
    face.svars
        .iter()
        .filter(|(_, v)| v.contains('$') && (v.contains('|') || v.starts_with("DB$")))
        .map(|(n, v)| (n.clone(), Record::parse(v)))
        .collect()
}

/// Scripts found, by reading the compiled card against its Oracle text, to say something
/// other than the card does. The compiler can't see that, so they are named here and
/// never compile (invariant 8: a wrong card is worse than a missing one). Each entry says
/// what differs; remove it when the pinned Forge commit has the script corrected.
const SCRIPT_DIFFERS: &[(&str, &str)] = &[
    (
        "Solstice Revelations",
        "the spell must have mana value strictly below the land count (D-2240)",
    ),
    (
        "Owlbear Cub",
        "look at the top cards privately before choosing an attacker (D-1544)",
    ),
    (
        "Scion of the Ur-Dragon",
        "search only for Dragon permanent cards, excluding kindred instants and sorceries (D-1870)",
    ),
    (
        "Banon, the Returners' Leader",
        "the graveyard permission must restrict the cards to their owner (D-2032)",
    ),
    (
        "Fungal Fortitude",
        "the Aura's controller controls its own death trigger (D-1866)",
    ),
    (
        "Kaito Shizuki",
        "the intervening entry check belongs only to your end step (D-2145)",
    ),
    (
        "Welcome to . . .",
        "replace creature types, expire haste, destroy all Walls and return under chapter control (D-2124)",
    ),
    (
        "Osgood, Operation Double",
        "the cast trigger creates a token directly instead of copying a spell on the stack (D-1516)",
    ),
    (
        "Hex Parasite",
        "the removal must allow zero through X counters (D-1515)",
    ),
    (
        "Elbrus, the Binding Blade",
        "the damage trigger needs to unattach before transforming (D-1730)",
    ),
    (
        "Withengar Unbound",
        "the player loss trigger needs to function only on the battlefield (D-1730)",
    ),
    (
        "Vial Smasher the Fierce",
        "the damage omits the chosen opponent's planeswalkers (D-1783)",
    ),
    (
        "Narset, Enlightened Exile",
        "the immediate copy action permits playing a modal land face (D-1764)",
    ),
    (
        "Caetus, Sea Tyrant of Segovia",
        "the end-step trigger omits its battlefield zone and excludes opposing creatures (D-1468)",
    ),
    (
        "Gatta and Luzzu",
        "the counter action applies even to damage that can't be prevented (D-1701)",
    ),
    (
        "Nihil Spellbomb",
        "the graveyard exile incorrectly shuffles the target's library (D-1759)",
    ),
    (
        "Gift of Estates",
        "the comparison aggregates all opponents' lands instead of comparing each separately (D-1697)",
    ),
    (
        "Rampant Frogantua",
        "the graveyard-only count misses lands milled into exile (D-1753)",
    ),
    (
        "Chef's Kiss",
        "the random target list excludes legal objects outside the battlefield (D-1752)",
    ),
    (
        "Bounty Board",
        "the trigger gains life before drawing instead of after drawing (D-1715)",
    ),
    (
        "Shay Cormac",
        "the bounty death trigger incorrectly excludes creatures you control (D-1335)",
    ),
    (
        "Transmute Artifact",
        "the no-sacrifice sentinel needs an explicit check for a completed sacrifice (D-1320)",
    ),
    (
        "Haunted One",
        "the group can omit the source and include kindred noncreatures (D-1428)",
    ),
    (
        "Clavileño, First of the Blessed",
        "the attacking Vampire is restricted to one you control (D-1392)",
    ),
    (
        "Goldbug, Scrappy Scout",
        "the joint attack condition is checked again on resolution (D-1387)",
    ),
    (
        "Moonmist",
        "the group to transform omits kindred noncreature Humans (D-1194)",
    ),
    (
        "Temporal Intervention",
        "the discard must target an opponent, not any player (D-1653)",
    ),
    (
        "Surge to Victory",
        "the copied card's casting choice is missing (D-1652)",
    ),
    (
        "Grist, Voracious Larva",
        "a direct entry must be from your own graveyard (D-1249)",
    ),
    (
        "Grist, the Plague Swarm",
        "milling two matching cards should also grant the counter (D-1249)",
    ),
    (
        "Xantcha, Sleeper Agent",
        "the ability draws before the source controller loses life (D-1291)",
    ),
    (
        "Charred Graverobber",
        "the escape cost is missing one black mana symbol (D-1188)",
    ),
    (
        "The Grand Evolution",
        "the mill excludes cards put in exile and the final return omits the chapter controller (D-1366)",
    ),
    (
        "The True Scriptures",
        "the last chapter returns the Saga under the trigger controller's control (D-1365)",
    ),
    (
        "The Great Work",
        "the last chapter returns the Saga under the trigger controller's control (D-1365)",
    ),
    (
        "Genesis Storm",
        "the self-copy trigger grants an extra retarget choice (D-1365)",
    ),
    (
        "Urza's Bauble",
        "a public reveal would tell other players which random card was seen (D-1275)",
    ),
    (
        "Tamiyo, Field Researcher",
        "the ultimate draws after creating the emblem instead of before it (D-1273)",
    ),
    (
        "Kiora Bests the Sea God",
        "the next-untap restriction in chapter II omits noncreature nonland permanents (D-1350)",
    ),
    (
        "Bronzebeak Foragers",
        "the linked X activation incorrectly excludes nonpermanent cards in exile (D-1235)",
    ),
    (
        "Vivien Reid",
        "the loyalty ability orders the remainder instead of randomizing it (D-1216)",
    ),
    (
        "Maddening Hex",
        "damage is to the caster even if the Aura moved since triggering (D-1106)",
    ),
    (
        "Jirina Kudro",
        "the supplied token lacks the Soldier subtype (D-1022)",
    ),
    (
        "Empyrial Storm",
        "the self-copy trigger grants an extra retarget choice (D-1022)",
    ),
    (
        "Hatut Zeraze Strike Force",
        "choosing targets is part of the enters trigger, not the self-copy trigger (D-1022)",
    ),
    (
        "Compleat Devotion",
        "the target must be a creature you control (D-631)",
    ),
    (
        "Runechanter's Pike",
        "a card with both instant and sorcery types counts only once (D-632)",
    ),
    (
        "Narset Transcendent",
        "the next hand spell trigger needs to expire this turn (D-2637)",
    ),
    (
        "Curse of Clinging Webs",
        "the shortened selector suffix tests ownership instead of control at death (D-2634)",
    ),
    (
        "Torch Courier",
        "the target selector allows the creature sacrificed as a cost (D-2824)",
    ),
    (
        "Meneldor, Swift Savior",
        "the immediate return omits the trigger controller for the owned creature (D-2633)",
    ),
    (
        "Felidar Guardian",
        "the immediate return is to the owner, even for a stolen permanent (D-617)",
    ),
    (
        "Charming Prince",
        "the delayed return explicitly gives control to the ability's controller (D-617)",
    ),
    (
        "Phyrexian Delver",
        "the script adds a controller clause to a return already limited to your graveyard (D-617)",
    ),
    (
        "Terastodon",
        "choosing zero targets does not provide the optional choice on resolution (D-470)",
    ),
    (
        "Compound Fracture",
        "the additional reduction counts matching cards in all graveyards instead of yours (D-462)",
    ),
    (
        "Growth Cycle",
        "the additional boost counts matching cards in all graveyards instead of yours (D-462)",
    ),
    (
        "Timberpack Wolf",
        "subtracting one misses a peer if the source no longer has the specified name (D-462)",
    ),
    (
        "Mirror-Mad Phantasm",
        "the reveal instruction uses the activator's library even if another player owns the source (D-462)",
    ),
    (
        "Amoeboid Changeling",
        "the second ability removes creature subtypes without also giving the creature card type (D-350 review)",
    ),
    (
        "Firion, Wild Rose Warrior",
        "the additional other restriction misses a source that enters as nontoken Equipment (D-521)",
    ),
    (
        "Gisa and Geralf",
        "the graveyard allowance requires a creature spell, excluding kindred noncreatures of that type (D-518)",
    ),
    (
        "Windbrisk Heights",
        "the script limits activation to the controller's turn, but only the play instruction checks the attackers declared this turn (D-361)",
    ),
    (
        "Guardian Project",
        "the raw name filters include noncreatures. Pair the two checks with the creature scope of Oracle (D-304 review)",
    ),
    (
        "Timeless Witness",
        "the script makes the enters retrieval optional despite a legal target (D-303 review)",
    ),
    (
        "Eternal Flame",
        "the script splits one simultaneous damage event in two and recounts Mountains instead of using the original X (D-261 review)",
    ),
    (
        "Mordant Dragon",
        "the script uses the source's current power instead of the damage actually dealt to the player (D-213 review)",
    ),
    (
        "Momo's Heist",
        "the script gives the artifact haste only until end of turn, Oracle gives haste indefinitely (D-217 review)",
    ),
    (
        "Balduvian Atrocity",
        "the script gives the returned creature haste only until end of turn, Oracle gives haste indefinitely (D-217 review)",
    ),
    (
        "Karvanista, Loyal Lupari",
        "the attack trigger restricts counters to Human creatures where Oracle includes noncreature Human permanents (D-216 review)",
    ),
    (
        "Aggressive Sabotage",
        "the script restricts the discard target to an opponent where the card allows any player (D-212 review)",
    ),
    (
        "Ventifact Bottle",
        "the script adds mana before removing the charge counters and tapping, instead of counting the counters actually removed (D-185 review)",
    ),
    (
        "Genji Glove",
        "the script untaps the current equipped creature even if it changed after the attack trigger (D-194 review)",
    ),
    (
        "Gallifrey Stands",
        "the hand filter admits a noncreature Kindred Doctor card where Oracle requires a creature (D-193 review)",
    ),
    (
        "Iname as One",
        "both Spirit filters allow nonpermanent Kindred cards, but the card requires \
         Spirit permanent cards (D-132 review)",
    ),
    (
        "Dread Rider",
        "the script allows any player where the ability targets only an opponent (D-130 review)",
    ),
    (
        "Tomb Fortress",
        "the script lets its controller decline the graveyard return even with an eligible \
         creature card (Hidden without Mandatory, D-130 review)",
    ),
    (
        "Creepy Doll",
        "NoRegen$ False still prohibits regeneration in DestroyEffect, which checks for the key (D-180 review)",
    ),
    (
        "Doom Foretold",
        "the final SacrificeAll lacks Controller$ You, so a new controller would sacrifice it even though the trigger controller no longer can (D-176 review)",
    ),
    (
        "Nature's Wrath",
        "the player who put the permanent onto the battlefield may differ from its controller, used in the script (D-176 review)",
    ),
    (
        "Thalakos Deceiver",
        "the optional SacrificeAll lacks Controller$ You, so a new controller could be made to sacrifice it (D-176 review)",
    ),
    (
        "Reborn Hero",
        "the granted dies trigger must return the card under the ability controller's control even when another player owns it (D-170 review)",
    ),
    (
        "Black Sun's Twilight",
        "the public graveyard choice is optional even when X is large enough and a card qualifies (D-169 review)",
    ),
    (
        "The Weaver King",
        "the script lets the player decline a mandatory graveyard return (D-169 review)",
    ),
    (
        "Ill-Gotten Gains",
        "the script exiles the spell after everyone discards instead of before (D-169 review)",
    ),
    (
        "Overburden",
        "the script uses the new permanent's controller, who might not be the player who put it there (D-169 review)",
    ),
    (
        "Admiral Brass, Unsinkable",
        "the graveyard target allows noncreature Pirate cards such as kindreds with changeling (D-158 review)",
    ),
    (
        "Alien Angel Token",
        "the token script omits the black color required by Blink (D-155 review)",
    ),
    (
        "Streambed Aquitects",
        "the pump targets any Merfolk, including noncreature kindreds (D-155 review)",
    ),
    (
        "Dancing Sword",
        "the script removes other card types besides Equipment when becoming an artifact creature (D-155 review)",
    ),
    (
        "Evolved Spinoderm",
        "the script requires the permanent still to be a creature for its oil-based abilities (D-150 review)",
    ),
    (
        "Nullstone Gargoyle",
        "a check of the number cast on resolution misses the first spell if another followed (D-147 review)",
    ),
    (
        "Slick Sequence",
        "two spells cast is not equivalent to another spell cast when this spell is a copy (D-147 review)",
    ),
    (
        "Sun Droplet",
        "the optional payment can be made at resolution even with no counters at upkeep (D-138 review)",
    ),
    (
        "Living Artifact",
        "the optional payment can be made at resolution even with no counters at upkeep (D-138 review)",
    ),
    (
        "Burning Sun's Avatar",
        "the two damage instructions would resolve in sequence instead of one damage event (D-138 review)",
    ),
    (
        "Eater of the Dead",
        "the script checks tapped as an activation restriction instead of on resolution (D-138 review)",
    ),
    (
        "Evolved Sleeper",
        "the type changes add subtypes without removing the old creature types (D-138 review)",
    ),
    (
        "Vivid Revival",
        "the targets lack the restriction to cards from your own graveyard (D-138 review)",
    ),
    (
        "Earthquake Dragon",
        "cost reduction counts only Dragon creatures, missing noncreature Dragons (D-135 review)",
    ),
    (
        "Sapling of Colfenor",
        "the script puts a revealed creature into hand before the life gain and loss. \
         The card does both while it is still in the library (CR 608.2c, D-124 review)",
    ),
    (
        "Kediss, Emberclaw Familiar",
        "the script watches damage to any player. The ability triggers only for damage to an opponent (D-336 review)",
    ),
    (
        "Rodolf Duskbringer",
        "the payment trigger checks positive life gain, excluding mana value zero (D-748 review)",
    ),
    (
        "Sorin, Imperious Bloodlord",
        "the sacrifice can be a noncreature Vampire, which must still trigger the damage and life gain (D-756 review)",
    ),
    (
        "Kappa Cannoneer",
        "the source triggers for itself even if it enters without the artifact type (D-449 review)",
    ),
    (
        "Kishla Skimmer",
        "the script watches every graveyard, while the card watches only yours (D-173 review)",
    ),
    (
        "Szarel, Genesis Shepherd",
        "the script restricts the target to a creature you control. The card also allows an opponent's creature (D-173 review)",
    ),
    (
        "Tomb Tyrant",
        "the random choice includes noncreature Kindred Zombies. Only Zombie creature cards qualify (CR 308.2, D-173 review)",
    ),
    (
        "Sword of the Paruns",
        "the script requires an equipped creature to activate the ability, but the card has no such restriction (D-145 review)",
    ),
    (
        "The Torment of Gollum",
        "the script can target any player, but only an opponent may be targeted (D-136 review)",
    ),
    (
        "Alarum",
        "the script increases power and toughness before untapping. The card untaps first \
         (CR 608.2c, D-125 review)",
    ),
    (
        "Rising Populace",
        "only the creature alternative excludes the source (D-131 review)",
    ),
    (
        "Fire Servant",
        "the damage source filter omits the red requirement (D-131 review)",
    ),
    (
        "Giott, King of the Dwarves",
        "two trigger events collapsed into a single filter, so an Equipment that is also \
         a Dwarf triggers only once (D-131 review)",
    ),
    (
        "Tiana, Ship's Caretaker",
        "the script makes creating the delayed trigger optional instead of offering the \
         return at the next end step (D-131 review)",
    ),
    (
        "Nazgûl",
        "a Wraith need not be a creature (CR 308.2, D-476)",
    ),
    (
        "Norn's Choirmaster",
        "the two triggers use YouOwn where the card checks control of a commander (D-126 review)",
    ),
    (
        "Revelation of Power",
        "ConditionPresent counts any permanent with a counter, missing ConditionDefined to \
         check only the target (D-126 review)",
    ),
    (
        "Deepway Navigator",
        "the script counts every creature you attacked with (Count$AttackersDeclared) where the card counts only Merfolk (D-128)",
    ),
    (
        "Vulpine Harvester",
        "counts all Phyrexians currently attacking, including those put onto the battlefield attacking. The card refers to those that attacked (D-190)",
    ),
    (
        "Dragonspark Reactor",
        "the script splits simultaneous damage to a player and up to one creature into two sequential instructions (D-190)",
    ),
    (
        "Instrument of the Bards",
        "the search shuffles before the conditional Treasure creation. The card shuffles after it (D-190)",
    ),
    (
        "Sphere of Annihilation",
        "the script exiles the source, then permanents, then graveyard cards. The card exiles them simultaneously (D-190)",
    ),
    (
        "Death Baron",
        "both alternatives require creatures, excluding Kindred noncreature Zombies and \
         Skeletons that should also gain deathtouch (CR 308.2, D-186)",
    ),
    (
        "Kumena's Speaker",
        "the second alternative requires another Merfolk creature, excluding a Kindred \
         noncreature Merfolk that also satisfies the condition (CR 308.2, D-186)",
    ),
    (
        "Battle Cry Goblin",
        "the pump grants haste to Goblin creatures only (Creature.Goblin+YouCtrl), excluding Kindred noncreature Goblins (CR 308.2, D-128)",
    ),
    (
        "Corpse Traders",
        "\"target opponent reveals their hand\": the script targets any player \
         (`ValidTgts$ Player`), the activator too (D-117 review)",
    ),
    (
        "Pilfering Imp",
        "\"target opponent reveals their hand\": the script targets any player \
         (`ValidTgts$ Player`), the activator too (D-117 review)",
    ),
    (
        "Psychic Spear",
        "\"a Spirit or Arcane card\": the script's filter is `Creature.Spirit,Instant.Arcane,\
         Sorcery.Arcane`, so a kindred Spirit card that isn't a creature can't be chosen \
         (CR 308.2; D-117 review)",
    ),
    (
        "Mindwhip Sliver",
        "the granted ability is \"Activate only as a sorcery\"; the script's ability can be \
         activated at any time (no `SorcerySpeed$`; D-117 review)",
    ),
    (
        "Zirilan of the Claw",
        "\"search your library for a Dragon permanent card\": the script's filter is `Dragon`, \
         any card with that creature type, so a Kindred noncreature, nonpermanent Dragon could \
         be found (CR 308.2; D-118 review)",
    ),
    (
        "Éowyn, Shieldmaiden",
        "\"if another Human entered the battlefield under your control this turn\": the \
         script counts `Creature.Human` entries, Human creatures only, so a Kindred noncreature \
         Human that entered wouldn't count (CR 308.2: a kindred card has creature types; D-119 \
         review)",
    ),
    (
        "Lowland Oaf",
        "\"target Goblin creature you control\": the script's target is `Goblin.YouCtrl`, any \
         Goblin permanent, so a Kindred noncreature Goblin could be pumped and then \
         sacrificed (CR 308.2: a kindred card has creature types; D-118 review)",
    ),
    (
        "From the Rubble",
        "\"return target creature card of the chosen type\": the script's target is \
         `Card.ChosenType`, any card with that creature type, so a Kindred noncreature card \
         of the type could be returned (CR 308.2: a kindred card has creature types; D-116 \
         review)",
    ),
    (
        "Harness Infinity",
        "\"exchange your hand and graveyard\" (CR 701.12a, 701.12d: one exchange, all or none) \
         is scripted as two moves, the hand into the graveyard and then the rest of the \
         graveyard into the hand: two events where the card has one (D-115)",
    ),
    (
        "Yathan Roadwatcher",
        "the same \"mill four cards. When you do\" as Primal Witchstalker's, scripted as \
         exactly four cards milled (`ConditionCompare$ EQ4`), which CR 701.17b doesn't settle \
         (D-111)",
    ),
    (
        "Tormentor's Helm",
        "\"whenever equipped creature becomes blocked, it deals 1 damage to defending \
         player\": the script's damage comes from the Equipment (DealDamage's default source), \
         where the card's \"it\" reads as the equipped creature (D-111; its lifelink, \
         deathtouch, protection would differ)",
    ),
    (
        "Primal Witchstalker",
        "the reflexive ability waits for exactly four cards milled (`ConditionCompare$ EQ4`); \
         the card says \"mill four cards. When you do\", and CR 701.17b (mill as many as \
         possible) doesn't settle whether milling fewer is doing it (D-106)",
    ),
    (
        "Hesitation",
        "counters that spell, then sacrifices itself (`Counter | SubAbility$ DBSacrifice`); the \
         card says \"sacrifice this enchantment and counter that spell\": the written order \
         is the order of the instructions (CR 608.2c)",
    ),
    (
        "Lunar Force",
        "counters that spell, then sacrifices itself (`Counter | SubAbility$ DBSacrifice`); the \
         card says \"sacrifice this enchantment and counter that spell\": the written order \
         is the order of the instructions (CR 608.2c)",
    ),
    (
        "Rescue Retriever",
        "prevents only *combat* damage to other attacking Soldiers (`IsCombat$ True`); the \
         card says \"all damage\"",
    ),
    (
        "Origin of the Avengers",
        "chapter II puts any Hero card (`Hero.cmcLE3`); the card says \"a Hero *creature* card\" \
         (a Kindred Hero card that isn't a creature must not be put onto the battlefield)",
    ),
    (
        "Manabond",
        "puts the lands from the hand without revealing it; the card says \"reveal your hand\", \
         and \"if you do, discard your hand\" whether or not a land was put",
    ),
    (
        "Knight of the Mists",
        "destroys target Knight *creature*; the card says \"target Knight\" (a Kindred Knight \
         permanent that isn't a creature is a legal target, CR 308.2)",
    ),
    (
        "Swarmyard Massacre",
        "counts Insects, Rats, Spiders and Squirrels you control; the card counts *creatures* \
         you control of those types (a noncreature permanent of such a type must not count)",
    ),
    (
        "Chain Lightning",
        "paying the mana leaves a separate choice to copy (D-2115)",
    ),
    (
        "Chain of Plasma",
        "discarding a card leaves a separate choice to copy (D-2115)",
    ),
    (
        "Chain of Vapor",
        "paying the cost leaves a separate choice to copy (D-477)",
    ),
    (
        "Chain Stasis",
        "paying the cost leaves a separate choice to copy (D-477)",
    ),
    (
        "Welcome to Mini-apolis",
        "creation of a token copying a spell is different from copying a spell on the stack (D-477)",
    ),
    (
        "String of Disappearances",
        "the choice to copy is optional and does not require the creature to remain a permanent (D-477)",
    ),
    (
        "Clash of Realities",
        "gives its trigger to Spirit *creatures*; the card says \"all Spirits\" (a noncreature \
         Kindred Spirit must get it too)",
    ),
    (
        "Pirate's Cutlass",
        "attaches itself to target Pirate *creature* you control (`Creature.Pirate+YouCtrl`); \
         the card says \"target Pirate you control\" (a noncreature Kindred Pirate is a legal \
         target, D-114)",
    ),
    (
        "Sokka and Suki",
        "triggers when another Ally *creature* you control enters (`Creature.Other+Ally`); the \
         card says \"another Ally you control\" (a noncreature Kindred Ally triggers it too, \
         D-114)",
    ),
    (
        "For the Ancestors",
        "takes creature cards of the chosen type; the card says \"cards of the chosen type\" (a \
         Kindred card of that type may be taken too)",
    ),
];

/// Script variables that Forge's own code sets while a spell or ability resolves
/// (`sa.setSVar(…)`): the value written in the script is only a placeholder
/// (`SVar:AFLifeLost:Number$0`). Reading one by its written value would be wrong, so each
/// is either compiled by its meaning or a blocker.
const SET_WHILE_RESOLVING: &[&str] = &[
    "AFLifeLost",
    "PreventedDamage",
    "CostCountersRemoved",
    "Votes",
    "VoteNum",
    "Wins",
    "Losses",
    "ShieldAmount",
    "AffectedX",
    "DifferentResults",
    "Doubles",
    "EvenResults",
    "OddResults",
    "MaxRolls",
    "Revealed",
    "TimesFlipped",
    "ModsThisTurn",
    "CasualtyPaid",
    "Sunburst",
    "Compleated",
    "StormCount",
    "GravestormCount",
    "PhySpent",
    "ReplicateAmount",
    "SquadAmount",
    "RampageCount",
    "CharmOrder",
    "HoneCounters",
    "NumTurns",
    "Dies",
    "MoveToHand",
];

/// Compile a script. `Err` lists every blocker found (not just the first), on every face.
pub fn compile(script: &Script, known: &Known) -> Result<Compiled, Blockers> {
    compile_import(script, known, None)
}

/// D-250. Only the importer has both original files for a reviewed correction.
/// Tokens and standalone scripts always keep the discrepancy blocker.
pub(super) fn compile_import(
    script: &Script,
    known: &Known,
    inputs: Option<(&str, &str)>,
) -> Result<Compiled, Blockers> {
    // How the faces relate (docs/forge/script-format.md §1.2). Only the layouts the engine
    // has rules for compile; each face is then compiled as a card of its own.
    let layout = match (script.alternate_mode.as_deref(), script.faces.len()) {
        (None, 1) => Some(Layout::Normal),
        (Some("Modal"), 2) => Some(Layout::Modal),
        (Some("DoubleFaced"), 2) => Some(Layout::Transform),
        (Some("Adventure"), 2) => Some(Layout::Adventure),
        (Some("Omen"), 2) => Some(Layout::Omen),
        (Some("Prepare"), 2) => Some(Layout::Prepare),
        (Some("Meld"), 1 | 2) => Some(Layout::Meld),
        (Some("Split"), 2) => Some(Layout::Split),
        _ => None,
    };
    let Some(layout) = layout else {
        return Err(Blockers::from([format!(
            "layout:{}",
            script.alternate_mode.as_deref().unwrap_or("multi-face")
        )]));
    };
    let mut blockers = Blockers::new();
    let mut tokens = BTreeSet::new();
    let mut faces = Vec::new();
    if matches!(layout, Layout::Meld) != script.meld_pair.is_some()
        || script.meld_pair.as_ref().is_some_and(|name| {
            name.is_empty() || name == &script.faces[0].name || name.contains(['|', ':', '$'])
        })
    {
        return Err(Blockers::from(["layout:invalid meld pair".into()]));
    }
    let mut prototype = None;
    let mut fuse = false;
    for (index, face) in script.faces.iter().enumerate() {
        let count = face
            .keywords
            .iter()
            .filter(|k| k.as_str() == "Fuse")
            .count();
        if count > 0 {
            if count != 1 || layout != Layout::Split || index != 0 {
                blockers.insert("kw:Fuse requires a single marker on the first half".into());
            }
            fuse = true;
        }
        let aftermath = face
            .keywords
            .iter()
            .filter(|k| k.as_str() == "Aftermath")
            .count();
        if aftermath > 0 && (aftermath != 1 || layout != Layout::Split || index != 1) {
            blockers.insert("kw:Aftermath requires the second half of a split card".to_string());
        }
        if layout != Layout::Normal
            && face
                .keywords
                .iter()
                .any(|k| k.starts_with("Embalm:") || k.starts_with("Eternalize:"))
        {
            blockers.insert("kw:embalm or eternalize layout".into());
        }
        if layout != Layout::Normal && face.keywords.iter().any(|k| k.starts_with("Encore:")) {
            blockers.insert("kw:Encore layout".into());
        }
        let differs = SCRIPT_DIFFERS.iter().any(|(name, _)| *name == face.name);
        let corrected = if differs && matches!(layout, Layout::Normal | Layout::Transform) {
            inputs.and_then(|(text, oracle)| super::reviewed::correct(&face.name, text, oracle))
        } else {
            None
        };
        if differs && corrected.is_none() {
            blockers.insert("script:differs from the card".to_owned());
        }
        let face = corrected.as_ref().unwrap_or(face);
        let mut without;
        let face = if let Some(marker) = face.keywords.iter().find(|k| k.starts_with("Prototype:"))
        {
            if layout != Layout::Normal
                || face
                    .keywords
                    .iter()
                    .filter(|k| k.starts_with("Prototype:"))
                    .count()
                    != 1
            {
                return Err(Blockers::from([
                    "kw:Prototype requires one inset on one card".into(),
                ]));
            }
            prototype = Some(
                prototype_values(marker)
                    .ok_or_else(|| Blockers::from(["kw:Prototype cost or size".into()]))?,
            );
            without = face.clone();
            without.keywords.retain(|k| k != marker);
            &without
        } else {
            face
        };
        match compile_face(face, known) {
            Ok(c) => {
                tokens.extend(c.tokens);
                faces.push(c.def);
            }
            Err(b) => blockers.extend(b),
        }
    }
    if !blockers.is_empty() {
        return Err(blockers);
    }
    if layout == Layout::Split {
        return split_card(faces, fuse).map(|def| Compiled { def, tokens });
    }
    let mut def = faces.remove(0);
    def.layout = layout;
    def.meld_partner.clone_from(&script.meld_pair);
    def.faces = faces;
    if let Some((cost, power, toughness)) = prototype {
        let mut inset = def.clone();
        inset.mana_cost = Some(cost);
        inset.power = Some(power);
        inset.toughness = Some(toughness);
        def.layout = Layout::Prototype;
        def.faces.push(inset);
    }
    Ok(Compiled { def, tokens })
}

/// D-1457. Inset values are printed numbers, never expressions.
fn prototype_values(marker: &str) -> Option<(ManaCost, i32, i32)> {
    let mut parts = marker.strip_prefix("Prototype:")?.split(':');
    let cost = mana_cost(parts.next()?).ok()??;
    let power = parts.next()?.parse::<i32>().ok()?;
    let toughness = parts.next()?.parse::<i32>().ok()?;
    (parts.next().is_none() && !cost.has_x() && power >= 0 && toughness > 0)
        .then_some((cost, power, toughness))
}

/// A split card (CR 709): the two halves, and the card they make combined (CR 709.4) —
/// what it is everywhere but on the stack. Only halves that are instants or sorceries with
/// their spell ability, any additional cost and optional aftermath. The graveyard
/// ability belongs to the combined card and specifies its own half (CR 702.127a).
/// Rooms instead retain their two permanent halves (CR 709.5).
fn split_card(halves: Vec<CardDef>, fuse: bool) -> Result<CardDef, Blockers> {
    let mut blockers = Blockers::new();
    let room = !fuse && halves.len() == 2 && halves.iter().all(CardDef::room_door);
    for h in &halves {
        if room {
            continue;
        }
        if h.creature_types.iter().any(|t| t == "Room") {
            blockers.insert("split:Room".to_string());
        } else if !h
            .card_types
            .iter()
            .all(|t| matches!(t, CardType::Instant | CardType::Sorcery))
        {
            blockers.insert("split:permanent half".to_string());
        }
        // CR 709.3b. A single half resolves with its own grant
        // table. A fused body would need to rebind the indices.
        if !h.keywords.is_empty()
            || (fuse && !h.granted.is_empty())
            || h.abilities.iter().any(|a| {
                !matches!(
                    a,
                    AbilityDef::Spell(_) | AbilityDef::AdditionalCost(_) | AbilityDef::Aftermath
                )
            })
        {
            blockers.insert("split:half with other abilities".to_string());
        }
    }
    if !blockers.is_empty() {
        return Err(blockers);
    }
    let abilities = if fuse {
        let half = |h: &CardDef| match h.abilities.as_slice() {
            [AbilityDef::Spell(Body::Effect(m))] => Some(m.clone()),
            _ => None,
        };
        let (Some(left), Some(right)) = (half(&halves[0]), half(&halves[1])) else {
            blockers.insert("kw:Fuse needs two ordinary spell bodies".into());
            return Err(blockers);
        };
        vec![AbilityDef::Spell(Body::Fused(Box::new([left, right])))]
    } else {
        halves
            .iter()
            .flat_map(|h| &h.abilities)
            .filter(|a| matches!(a, AbilityDef::Aftermath))
            .cloned()
            .collect()
    };
    let union = |f: &dyn Fn(&CardDef) -> Vec<String>| {
        let mut out: Vec<String> = Vec::new();
        for h in &halves {
            for x in f(h) {
                if !out.contains(&x) {
                    out.push(x);
                }
            }
        }
        out
    };
    let mut card_types: Vec<CardType> = Vec::new();
    let mut supertypes: Vec<Supertype> = Vec::new();
    for h in &halves {
        for t in &h.card_types {
            if !card_types.contains(t) {
                card_types.push(*t);
            }
        }
        for t in &h.supertypes {
            if !supertypes.contains(t) {
                supertypes.push(*t);
            }
        }
    }
    // CR 709.4b: the combined mana cost; the colors come from it (or from the halves'
    // color indicators).
    let mana_cost = ManaCost {
        symbols: halves
            .iter()
            .flat_map(|h| h.mana_cost.iter().flat_map(|m| m.symbols.clone()))
            .collect(),
    };
    let colors = halves.iter().any(|h| h.colors.is_some()).then(|| {
        let mut c: Vec<Color> = halves.iter().flat_map(|h| h.printed_colors()).collect();
        c.sort();
        c.dedup();
        c
    });
    Ok(CardDef {
        // CR 709.4a: both names.
        name: union(&|h| vec![h.name.clone()]).join(" // "),
        mana_cost: Some(mana_cost),
        supertypes,
        card_types,
        creature_types: union(&|h| h.creature_types.clone()),
        colors,
        layout: Layout::Split,
        abilities,
        faces: halves,
        ..CardDef::default()
    })
}

fn pump_one(what: ObjRef) -> Body {
    Body::Effect(Mode {
        targets: Vec::new(),
        effect: Effect::Apply {
            what,
            effects: vec![ContinuousEffect::ModifyPT(1, 1)],
            until_end_of_turn: true,
        },
        groups: Vec::new(),
    })
}

fn greatest_commander_in_play_or_command(v: &str) -> bool {
    matches!(
        v,
        "Count$ValidBattlefield,Command Card.IsCommander+YouOwn$GreatestCardManaCost"
            | "Count$ValidCommand,Battlefield Card.IsCommander+YouOwn$GreatestCardManaCost"
    )
}

/// D-2022, CR 702.77. Normalize to the full activation text.
/// Announcing X for this ability is independent of casting the card.
fn reinforce(text: &str) -> Option<AbilityDef> {
    let (number, price) = text.split_once(':')?;
    let mana = mana_cost(price).ok()??;
    if mana.symbols.is_empty() || mana.has_x() != (number == "X") {
        return None;
    }
    let count = if number == "X" {
        Amount::X
    } else {
        Amount::Fixed(positive_keyword_number(number)?)
    };
    Some(AbilityDef::Activated {
        cost: Cost {
            mana: Some(mana),
            discard_self: true,
            ..Cost::default()
        },
        timing: Timing::Instant,
        only_if: None,
        body: Body::Effect(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::PutCounters {
                what: ObjRef::Target(0),
                kind: CounterKind::PlusOne,
                count,
            },
        }),
        from: ActivationZone::Hand,
        cycling: false,
        equip: false,
        reduce: None,
        limit: None,
    })
}

fn positive_keyword_number(n: &str) -> Option<u32> {
    n.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| n.parse().ok())
        .flatten()
        .filter(|n| *n > 0)
}

/// CR 702.86. Each instance triggers separately for the player
/// defending against the creature that attacked. A count of
/// counters is evaluated by this instance on resolution.
fn annihilator(amount: Amount) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Attacks(ObjFilter::This),
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Sacrifice {
                who: PlayerRef::TriggeringPlayer,
                what: Selector::default(),
                amount,
            },
        }),
    }
}

/// CR 702.189a. Each ability resolves on the stack like any
/// other attack trigger, reading the amount when it resolves.
fn firebending(amount: Amount) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Attacks(ObjFilter::This),
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PersistentMana(Box::new(card_model::PersistentMana {
                until_combat_end: true,
                empties_normally: false,
                spend: None,
                add: Effect::AddMana {
                    who: PlayerRef::You,
                    mana: ManaType::Red,
                    amount,
                },
            })),
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// One +1/+1 counter on the permanent that triggered.
fn growth_trigger(when: Trigger, intervening_if: Option<Condition>) -> AbilityDef {
    let effect = if matches!(intervening_if, Some(Condition::Evolve)) {
        Effect::EvolveCounter
    } else {
        Effect::PutCounters {
            what: ObjRef::This,
            kind: CounterKind::PlusOne,
            count: Amount::Fixed(1),
        }
    };
    AbilityDef::Triggered {
        when,
        intervening_if,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }),
        once_each_turn: false,
    }
}

/// CR 113.2c. Each printed or granted instance works separately.
fn independent_keyword(k: &str) -> Option<AbilityDef> {
    if let Some(n) = k.strip_prefix("Renown:") {
        return Some(card_model::renown(positive_keyword_number(n)?));
    }
    // CR 702.54. The X in this keyword is defined by the rules
    // independently of other variables the card may use.
    if let Some(n) = k.strip_prefix("Bloodthirst:") {
        let kind = CounterKind::PlusOne;
        let with = if n == "X" {
            ReplaceWith::EntersWithCounted {
                kind,
                amount: Amount::DamageToOpponents,
            }
        } else {
            ReplaceWith::EntersWithIf {
                kind,
                n: positive_keyword_number(n)?,
                test: card_model::EntryCondition::Check(Box::new(Condition::Compare {
                    amount: Amount::DamageToOpponents,
                    cmp: Cmp::AtLeast,
                    n: 1,
                })),
            }
        };
        return Some(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with,
        });
    }
    // CR 702.70a-b. Printed and granted instances trigger separately.
    if let Some(n) = k.strip_prefix("Poisonous:") {
        let n = positive_keyword_number(n)?;
        return Some(AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(ObjFilter::This),
                to: DamageTo::Player(Who::Any),
                combat: Some(true),
                per: DamagePer::Each,
            },
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect: Effect::PlayerCounters {
                    who: PlayerRef::TriggeringPlayer,
                    kind: CounterKind::POISON,
                    count: Amount::Fixed(n),
                },
                groups: Vec::new(),
            }),
            once_each_turn: false,
        });
    }
    if let Some(n) = k.strip_prefix("Saddle:") {
        return Some(AbilityDef::saddle(positive_keyword_number(n.trim())?));
    }
    // D-731, CR 702.122a. Granted crew works on the recipient,
    // independently of any other crew abilities it already has.
    if let Some(n) = k.strip_prefix("Crew:") {
        let n = positive_keyword_number(n.trim())?;
        return Some(AbilityDef::Activated {
            cost: Cost {
                crew: Some(n),
                ..Cost::default()
            },
            timing: Timing::Instant,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect: Effect::Apply {
                    what: ObjRef::This,
                    effects: vec![ContinuousEffect::AddTypes {
                        card_types: vec![CardType::Artifact, CardType::Creature],
                        subtypes: Vec::new(),
                        land_types: Vec::new(),
                    }],
                    until_end_of_turn: true,
                },
                groups: Vec::new(),
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        });
    }
    if let Some(n) = k.strip_prefix("Firebending:") {
        return Some(firebending(Amount::Fixed(positive_keyword_number(n)?)));
    }
    if let Some(n) = k.strip_prefix("Annihilator:") {
        return Some(annihilator(Amount::Fixed(positive_keyword_number(n)?)));
    }
    // CR 702.108a-b. Printed and granted instances both trigger on their bearer.
    if k == "Prowess" {
        return Some(AbilityDef::Triggered {
            when: Trigger::Cast {
                by: Who::You,
                types: Vec::new(),
                spells: vec![Selector {
                    not_types: vec![CardType::Creature],
                    ..Selector::default()
                }],
                nth: None,
                copies: false,
            },
            intervening_if: None,
            body: pump_one(ObjRef::This),
            once_each_turn: false,
        });
    }
    // CR 702.91. A separate attack trigger for every instance.
    // The affected set is chosen when the trigger resolves.
    if k == "Battle cry" {
        return Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ApplyAll {
                    affected: Selector {
                        types: vec![CardType::Creature],
                        attacking: Some(true),
                        other: true,
                        ..Selector::default()
                    },
                    effects: vec![ContinuousEffect::ModifyPT(1, 0)],
                    until_end_of_turn: true,
                },
            }),
        });
    }
    // CR 702.121. A separate triggered ability for each instance.
    if k == "Melee" {
        let count = Box::new(Signed {
            negative: false,
            amount: Amount::OpponentsAttackedThisCombat,
        });
        return Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Apply {
                    what: ObjRef::This,
                    effects: vec![ContinuousEffect::ModifyPTBy {
                        power: count.clone(),
                        toughness: count,
                    }],
                    until_end_of_turn: true,
                },
            }),
        });
    }
    // D-587. CR 702.105a–b. Check the defender once when
    // attackers are declared, independently for each instance.
    if k == "Dethrone" {
        return Some(AbilityDef::Triggered {
            when: Trigger::AttacksWhen {
                attacker: ObjFilter::This,
                check: Box::new(AttackCheck::While(Condition::AttackingHighestLifePlayer)),
            },
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutCounters {
                    what: ObjRef::This,
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(1),
                },
            }),
            once_each_turn: false,
        });
    }
    // CR 702.130. One event for becoming blocked, irrespective
    // of the number of blockers. Each granted copy is independent.
    if let Some(n) = k.strip_prefix("Afflict:") {
        return Some(AbilityDef::Triggered {
            when: Trigger::BecomesBlocked(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::LoseLife {
                    who: PlayerRef::TriggeringPlayer,
                    amount: Amount::Fixed(positive_keyword_number(n)?),
                },
            }),
        });
    }
    // CR 702.107a. CardFactoryUtil gives each bearer the same
    // sorcery-speed, non-targeting activation. The tap is a cost.
    if let Some(cost) = k.strip_prefix("Outlast:") {
        let mana = mana_cost(cost).ok()??;
        if cost.trim().is_empty() || mana.has_x() {
            return None;
        }
        return Some(AbilityDef::Activated {
            cost: Cost {
                mana: Some(mana),
                tap: true,
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutCounters {
                    what: ObjRef::This,
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(1),
                },
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        });
    }
    // CR 702.64. Each printed or granted instance gives its
    // bearer a fresh allowance for each damage source.
    if let Some(n) = k.strip_prefix("Absorb:") {
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return Some(AbilityDef::Replacement {
            replaces: Replaces::Damage {
                by: None,
                by_zone: None,
                unblocked: false,
                untapped: false,
                to: DamageTo::Permanent(ObjFilter::This),
                combat: None,
                delirium: false,
                your_turn: None,
            },
            with: ReplaceWith::PreventAmount(card_model::PreventionAmount::Fixed(n.parse().ok()?)),
        });
    }
    // CR 702.46. Each instance targets one Spirit card as the
    // trigger goes on the stack. Only the return is optional.
    if let Some(n) = k.strip_prefix("Soulshift:") {
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = n.parse::<u32>().ok()?;
        return Some(AbilityDef::Triggered {
            when: Trigger::Dies(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: vec![TargetFilter::CardInGraveyard {
                    cards: Selector {
                        subtypes: vec!["Spirit".into()],
                        mana_value_max: Some(n),
                        ..Selector::default()
                    },
                    whose: Who::You,
                }],
                groups: Vec::new(),
                effect: Effect::May(Box::new(Effect::ReturnToHand {
                    what: ObjRef::Target(0),
                })),
            }),
            once_each_turn: false,
        });
    }
    let kind = match k {
        "Umbra armor" => {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::EnchantedDestroyed,
                with: ReplaceWith::UmbraArmor,
            });
        }
        "Riot" => {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Riot,
            });
        }
        "Compleated" => {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Compleated,
            });
        }
        "Sunburst" => {
            return Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Sunburst,
            });
        }
        // CR 702.134. Each instance selects its own target.
        "Mentor" => {
            return Some(AbilityDef::Triggered {
                when: Trigger::Attacks(ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::AttackingWithLesserPower],
                    groups: Vec::new(),
                    effect: Effect::PutCounters {
                        what: ObjRef::Target(0),
                        kind: CounterKind::PlusOne,
                        count: Amount::Fixed(1),
                    },
                }),
            });
        }
        "Evolve" => {
            return Some(growth_trigger(
                Trigger::Enters(ObjFilter::Matching(Selector {
                    types: vec![CardType::Creature],
                    controller: Who::You,
                    other: true,
                    ..Selector::default()
                })),
                Some(Condition::Evolve),
            ));
        }
        "Increment" => {
            return Some(growth_trigger(
                Trigger::Cast {
                    by: Who::You,
                    types: Vec::new(),
                    spells: Vec::new(),
                    nth: None,
                    copies: false,
                },
                Some(Condition::Increment),
            ));
        }
        "Training" => {
            return Some(growth_trigger(
                Trigger::AttacksWhen {
                    attacker: ObjFilter::This,
                    check: Box::new(card_model::AttackCheck::WithGreaterPower),
                },
                None,
            ));
        }
        "Exalted" => return Some(exalted()),
        "Exploit" => {
            return Some(AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Exploit,
                }),
                once_each_turn: false,
            });
        }
        "Extort" => {
            return Some(AbilityDef::Triggered {
                when: Trigger::Cast {
                    by: Who::You,
                    types: Vec::new(),
                    spells: Vec::new(),
                    nth: None,
                    copies: false,
                },
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Extort,
                }),
                once_each_turn: false,
            });
        }
        "Persist" => CounterKind::MinusOne,
        "Undying" => CounterKind::PlusOne,
        _ => return None,
    };
    // CR 702.79a, 702.93a. The dying permanent and the card it became
    // are different objects (CR 400.7e). The move names only that card.
    Some(AbilityDef::Triggered {
        when: Trigger::DiesWithCounters {
            what: ObjFilter::This,
            test: card_model::CounterTest {
                kind,
                min: 0,
                max: Some(0),
            },
        },
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PutInto {
                what: ObjRef::TriggeringCard,
                to: CardDest::Battlefield { tapped: false },
                controller: None,
                counters: vec![(kind, 1)],
                entering: Vec::new(),
                shuffle: false,
                transformed: false,
                below: 0,
            },
        }),
        once_each_turn: false,
    })
}

// CR 702.45a, 509.3. An instance triggers once when blocking
// or becoming blocked, even if several blockers are involved.
fn bushido(bonus: ContinuousEffect) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Any(vec![
            Trigger::Blocks(ObjFilter::This),
            Trigger::BecomesBlocked(ObjFilter::This),
        ]),
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Apply {
                what: ObjRef::This,
                effects: vec![bonus],
                until_end_of_turn: true,
            },
        }),
        once_each_turn: false,
    }
}

// CR 702.83a, 113.2c: printed and granted instances trigger independently.
// "You" is the controller of the permanent that has this ability.
fn exalted() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::AttacksAlone(ObjFilter::Matching(Selector {
            types: vec![CardType::Creature],
            controller: Who::You,
            ..Selector::default()
        })),
        intervening_if: None,
        body: pump_one(ObjRef::Triggering),
        once_each_turn: false,
    }
}

// CR 722.2. A P/T box printed in a station symbol belongs to
// that symbol. It is not the card's P/T in other zones or below the
// threshold. Require the script to identify the same last threshold
// in the keyword and in its continuous effects.
fn station_symbols(def: &mut CardDef, threshold: u32) -> bool {
    if def.has_type(CardType::Creature) || threshold == 0 {
        return false;
    }
    let mut last = 0;
    let mut pt = def.power.take().zip(def.toughness.take());
    for ability in &mut def.abilities {
        let Some(n) = ability.charge_threshold() else {
            continue;
        };
        let AbilityDef::Static { effects, .. } = ability else {
            unreachable!()
        };
        last = last.max(n);
        let becomes_creature = effects.iter().any(|e| {
            matches!(
                e,
                ContinuousEffect::AddTypes { card_types, .. }
                    if card_types.contains(&CardType::Creature)
            )
        });
        if becomes_creature {
            let Some((power, toughness)) = pt.take() else {
                return false;
            };
            let sets_stats = effects.iter().any(|e| {
                matches!(
                    e,
                    ContinuousEffect::SetPT(..)
                        | ContinuousEffect::SetPTBy { .. }
                        | ContinuousEffect::SetBaseEqual(_)
                        | ContinuousEffect::SetBasePT { .. }
                )
            });
            if n != threshold || sets_stats {
                return false;
            }
            // One effect, active from layer four through seven (CR 613.6).
            effects.push(ContinuousEffect::SetPT(power, toughness));
        }
    }
    last == threshold && pt.is_none()
}

/// D-329. A spell has just one body at announcement. Specialize the
/// script's linear chain before compiling each body so all references
/// to targets and remembered objects have their ordinary meanings.
struct OptionalPath {
    root: Record,
    records: Vec<(String, Record)>,
    promoted: Option<String>,
}

// CR 506.8. Only the spell itself can supply the phase
// restriction to its modal children.
fn combat_charm(face: &Face) -> bool {
    matches!(face.abilities.as_slice(),[spell] if spell.head()==Some(("SP","Charm")) && spell.get("ActivationPhases")==Some("BeginCombat->EndCombat"))
}

fn optional_path(face: &Face, parsed: &[(String, Record)], paid: bool) -> Option<OptionalPath> {
    let [root] = face.abilities.as_slice() else {
        return None;
    };
    if face.keywords.len() != 1
        || !face
            .types
            .iter()
            .any(|t| matches!(t.as_str(), "Instant" | "Sorcery"))
    {
        return None;
    }
    let kicker = face.keywords[0].starts_with("Kicker:");
    let mut active = Vec::new();
    let mut seen = BTreeSet::new();
    let (mut name, mut cur) = (None, root);
    loop {
        let mut rec = cur.clone();
        let (kind, api) = cur.head()?;
        if kind != if name.is_none() { "SP" } else { "DB" }
            || cur
                .params
                .iter()
                .enumerate()
                .any(|(i, (k, _))| cur.params[..i].iter().any(|(other, _)| k == other))
        {
            return None;
        }
        let mut include = true;
        if kicker {
            // CR 702.33g. A zero target count removes this link
            // only on the branch where its target is absent.
            let read = |key| {
                face.svars
                    .get(cur.get(key)?)
                    .and_then(|v| v.strip_prefix("Count$Kicked."))
            };
            match (read("TargetMin"), read("TargetMax")) {
                (None, None) => {}
                (Some(min), Some(max)) if cur.get("ValidTgts").is_some() => {
                    rec.params
                        .retain(|(k, _)| !matches!(k.as_str(), "TargetMin" | "TargetMax"));
                    if cur.get("Condition") == Some("Kicked") {
                        if min != "1.0" || max != min {
                            return None;
                        }
                        rec.params.retain(|(k, _)| {
                            !matches!(k.as_str(), "Condition" | "ConditionDescription")
                        });
                    }
                    match (min, max) {
                        ("0.1", "0.1") => include = !paid,
                        ("1.0", "1.0") => include = paid,
                        ("0.1", bound) if bound.ends_with(".1") => {
                            let n = bound.strip_suffix(".1")?;
                            if face.svars.get(n)?.strip_prefix("Count$Valid ")
                                != cur.get("ValidTgts")
                            {
                                return None;
                            }
                            if paid {
                                rec.params.push(("TargetMin".into(), "0".into()));
                                rec.params.push(("TargetMax".into(), n.into()));
                            }
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        } else if cur.get("ConditionPresent") == Some("Card.Self+PromisedGift") {
            // This condition gates resolution only. A targeted
            // instruction still requires targets when the condition
            // fails. Do not remove such a target from announcement.
            if cur.get("ConditionZone") != Some("Stack")
                || cur.get("ValidTgts").is_some()
                || name.is_none()
            {
                return None;
            }
            include = match cur.get("ConditionCompare")? {
                "EQ0" => !paid,
                "EQ1" => paid,
                _ => return None,
            };
            rec.params.retain(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "ConditionZone" | "ConditionPresent" | "ConditionCompare"
                )
            });
        } else if let Some(var) = cur.get("ConditionCheckSVar")
            && face
                .svars
                .get(var)
                .is_some_and(|v| v == "Count$PromisedGift.1.0")
        {
            // D-1437. The promise is fixed at announcement. Leave
            // the test of the returned permanent to resolution.
            if cur.get("ConditionSVarCompare").is_some()
                || cur.get("ValidTgts").is_some()
                || name.is_none()
            {
                return None;
            }
            include = paid;
            rec.params.retain(|(k, _)| k != "ConditionCheckSVar");
        } else if let Some(var) = cur.get("TargetMax")
            && let Some(text) = face
                .svars
                .get(var)
                .and_then(|s| s.strip_prefix("Count$PromisedGift."))
        {
            let (yes, no) = text.split_once('.')?;
            let (yes, no) = (yes.parse::<u8>().ok()?, no.parse::<u8>().ok()?);
            let min = cur.get("TargetMin")?;
            if yes == no || cur.get("ValidTgts").is_none() || (min != var && min != "0") {
                return None;
            }
            let count = if paid { yes } else { no };
            include = count > 0;
            rec.params
                .retain(|(k, _)| !matches!(k.as_str(), "TargetMin" | "TargetMax"));
            if count != 1 || min == "0" {
                rec.params.push((
                    "TargetMin".into(),
                    if min == "0" {
                        "0".into()
                    } else {
                        count.to_string()
                    },
                ));
                rec.params.push(("TargetMax".into(), count.to_string()));
            }
        }
        if include {
            rec.params.retain(|(k, _)| k != "SubAbility");
            active.push((name, rec));
        } else if cur.get("Cost").is_some()
            || (name.is_none()
                && !matches!(api, "ChangeZone" | "Counter")
                && !(kicker && matches!(api, "Destroy" | "Phases")))
        {
            return None;
        }
        let Some(next) = cur.get("SubAbility") else {
            break;
        };
        if !seen.insert(next) || next == "GiftAbility" || seen.len() > 32 {
            return None;
        }
        name = Some(next);
        cur = &parsed.iter().find(|(n, _)| n == next)?.1;
    }
    // Relink the surviving instructions, promoting the first DB to
    // SP if the original root targeted zero objects.
    let mut records = parsed.to_vec();
    for i in (0..active.len()).rev() {
        if let Some(&(Some(n), _)) = active.get(i + 1) {
            active[i].1.params.push(("SubAbility".into(), n.into()));
        }
        if let Some(name) = active[i].0 {
            records.iter_mut().find(|(n, _)| n == name)?.1 = active[i].1.clone();
        }
    }
    let (promoted, mut root) = active.into_iter().next()?;
    if promoted.is_some() {
        if root.get("Cost").is_some() {
            return None;
        }
        root.params.first_mut()?.0 = "SP".into();
    }
    Some(OptionalPath {
        root,
        records,
        promoted: promoted.map(String::from),
    })
}

/// D-2156. Some scripts encode one cast-or-copy trigger as
/// two records. Normalize before validating the shared body so
/// it never receives assumptions specific to a cast payment.
fn paired_cast_copy(face: &Face) -> Option<Face> {
    let [cast, copy] = face.triggers.as_slice() else {
        return None;
    };
    if copy.get("Mode") != Some("SpellCopy")
        || cast.get("Mode") != Some("SpellCast")
        || cast.get("TriggerDescription") != copy.get("TriggerDescription")
    {
        return None;
    }
    let cards = cast.get("ValidCard")?;
    let by = cast.get("ValidActivatingPlayer")?;
    if !matches!(cards, "Instant,Sorcery" | "Sorcery,Instant") || !matches!(by, "You" | "Opponent")
    {
        return None;
    }
    let execute = cast.get("Execute")?;
    let mut fields = vec![
        ("Mode", "SpellCast"),
        ("ValidCard", cards),
        ("ValidActivatingPlayer", by),
        ("TriggerZones", "Battlefield"),
        ("Execute", execute),
    ];
    require_fields(cast, &fields)?;
    fields[0].1 = "SpellCopy";
    fields.push(("Secondary", "True"));
    require_fields(copy, &fields)?;
    let mut merged = face.clone();
    merged.triggers.pop();
    merged.triggers[0]
        .params
        .iter_mut()
        .find(|(k, _)| k == "Mode")?
        .1 = "SpellCastOrCopy".into();
    let secondary = merged.order.iter().rposition(|&line| line == 'T')?;
    merged.order.remove(secondary);
    Some(merged)
}

/// Where "the chosen type / color" is written somewhere the engine doesn't read it from
/// (D-076): named, never dropped.
fn chosen_blockers(def: &CardDef) -> Vec<&'static str> {
    fn refers(x: &impl Walk) -> bool {
        Rules::of(x).has(|s: &Selector| s.chosen.is_some())
    }
    // D-1394. A choice made in a trigger's own first instruction
    // survives source loss. Keep other links on the same card blocked.
    let local = |body: &Body| {
        matches!(body,Body::Effect(Mode {effect:Effect::Seq(parts),..})
        if matches!(parts.as_slice(),[Effect::Choose(ChoiceOf::CreatureType),use_it] if use_it.refers_to_chosen()))
    };
    let mut out = Vec::new();
    for a in &def.abilities {
        match a {
            // "When this dies, … of the chosen type": the ability is put on the stack after
            // its source has left, and the choice isn't carried that far.
            AbilityDef::Triggered { when, body, .. }
                if refers(body)
                    && !local(body)
                    && when.events().iter().any(|t| {
                        matches!(
                            t,
                            Trigger::Dies(ObjFilter::This)
                                | Trigger::DiesWithCounters {
                                    what: ObjFilter::This,
                                    ..
                                }
                                | Trigger::Leaves(ObjFilter::This)
                        )
                    }) =>
            {
                out.push("chosen:in a trigger on its source leaving")
            }
            // (A rule about players reads its source's choice: `players::may_play_with`.)
            AbilityDef::FromZone { .. } if refers(a) => out.push("chosen:in another zone"),
            AbilityDef::Mana {
                spend: Some(r),
                cost,
                ..
            } if refers(r) => {
                let not = r
                    .spells
                    .iter()
                    .chain(&r.abilities)
                    .chain(&r.sources)
                    .any(|s| s.chosen == Some(OfChosen::NotType));
                let several = r.spells.len() > 1 || r.abilities.len() > 1 || r.sources.len() > 1;
                if not || cost.sacrifice_self || cost.sacrifice.is_some() || several {
                    out.push("chosen:mana restriction shape");
                }
            }
            _ => {}
        }
    }
    // "Discard a card of the chosen type": the cards a discard cost may take are found
    // without the ability's source.
    let discards = def.abilities.iter().any(|a| match a {
        AbilityDef::Activated { cost, .. }
        | AbilityDef::Mana { cost, .. }
        | AbilityDef::OptionalCost { cost, .. }
        | AbilityDef::AdditionalCost(cost) => cost.discard.as_ref().is_some_and(refers),
        AbilityDef::AdditionalCostChoice(options) => options
            .iter()
            .any(|cost| cost.discard.as_ref().is_some_and(refers)),
        _ => false,
    });
    if discards {
        out.push("chosen:in a discard cost");
    }
    // A delayed triggered ability (CR 603.7c) would have to keep the choice as it was when
    // the ability was created; it takes its source's at the time it triggers instead. No
    // card that compiles otherwise needs it: named, not built.
    let rules = Rules::of(&def.abilities);
    if def
        .abilities
        .iter()
        .any(|a| matches!(a,AbilityDef::Triggered{body,..} if local(body)))
        && (rules.count(|e| matches!(e, Effect::Choose(ChoiceOf::CreatureType))) != 1
            || rules.count(|s: &Selector| s.chosen.is_some()) != 1
            || rules.has(|e| matches!(e, ContinuousEffect::AddChosenType)))
    {
        out.push("chosen:local creature type mixed with another link");
    }
    if def.abilities.iter().any(|a|matches!(a,
        AbilityDef::Activated{body:Body::Effect(Mode{effect:Effect::Seq(steps),..}),..}
            if matches!(steps.as_slice(),[Effect::Choose(ChoiceOf::Color),Effect::Note(_),Effect::CreateToken{count:Amount::Noted(_),..}])))
        && (rules.count(|e|matches!(e,Effect::Choose(ChoiceOf::Color)))!=1
            || rules.count(|s:&Selector| s.chosen==Some(OfChosen::Color))!=1
            || rules.has(|q|matches!(q,Quality::ChosenColor)) || rules.has(|e|matches!(e,Effect::ExileExceptChosenColors)))
    {
        out.push("chosen:local color mixed with another link");
    }
    for (i, a) in def.granted.iter().enumerate() {
        if refers(a) {
            out.push(if rules.has(|e| matches!(e,Effect::DelayedTrigger { ability, .. } if usize::from(*ability)==i)) {
                "chosen:in a delayed trigger"
            } else {
                // An ability given to another object would look for that object's choice.
                "chosen:in an ability given to another object"
            });
        }
    }
    out.sort();
    out.dedup();
    out
}

/// D-2161. CR 111.3. A token script supplies its own abilities.
/// A separate grant on its creator (for example, an emblem) must
/// still match the remaining quoted text. Only remove one exact
/// creation phrase proven by the ability itself and its token.
fn without_token_quote<'a>(
    oracle: &'a str,
    def: &CardDef,
    known: &Known,
) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    if (oracle.contains("token with ") || oracle.contains("tokens with "))
        && oracle.contains(['"', '“'])
    {
        for ability in &def.abilities {
            let (AbilityDef::Activated { body, .. }
            | AbilityDef::Triggered { body, .. }
            | AbilityDef::Spell(body)) = ability
            else {
                continue;
            };
            let Body::Effect(Mode {
                effect:
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Amount::Fixed(count @ 1..),
                        token,
                    },
                ..
            }) = body
            else {
                continue;
            };
            let Some(text) = known.quoted_tokens.get(token) else {
                continue;
            };
            // "When this token …, it …" and "When this token …,
            // this token …" use the same self-reference.
            for text in [text, &text.replace(", this token ", ", it ")] {
                let Some((noun, ability)) = text.strip_suffix('"').and_then(|t| t.split_once('"'))
                else {
                    continue;
                };
                // D-2626. The known phrase describes one token. Keep
                // the whole template intact and require the actual
                // count in the same creation clause for a group.
                let plural;
                let noun = if *count > 1 {
                    let Some((kind, suffix)) = noun
                        .strip_prefix("a ")
                        .or_else(|| noun.strip_prefix("an "))
                        .and_then(|n| n.split_once(" token with "))
                    else {
                        continue;
                    };
                    plural = format!(
                        "{} {kind} tokens with {suffix}",
                        card_model::describe::num(*count)
                    );
                    &plural
                } else {
                    noun
                };
                // D-2568, D-2571. Match every keyword and cost. A
                // creature token can also refer to itself as "this
                // creature" (CR 201.5).
                let creature = ((noun.contains(" creature token with ")
                    || noun.contains(" creature tokens with "))
                    && ability.contains("this token"))
                .then(|| ability.replace("this token", "this creature"));
                for body in core::iter::once(ability).chain(creature.as_deref()) {
                    for (left, right) in [('"', '"'), ('“', '”')] {
                        let phrase = format!("{noun}{left}{body}{right}");
                        if let Some((before, after)) = oracle.split_once(&phrase)
                            && (before.ends_with("Create ") || before.ends_with(", create "))
                        {
                            return Cow::Owned(format!("{before}{noun}{after}"));
                        }
                    }
                }
            }
        }
    }
    Cow::Borrowed(oracle)
}

/// Rules text in lower case without "(reminder text)", split into what is said outright
/// and what is said in quotes (the abilities of tokens, and abilities given to others).
fn outright_and_quoted(text: &str) -> (String, String) {
    let (mut plain, mut inside) = (String::new(), String::new());
    let (mut parens, mut quoted) = (0u32, false);
    for c in text.chars() {
        match c {
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '"' => {
                quoted = !quoted;
                inside.push(' ');
            }
            c if parens == 0 && !quoted => plain.extend(c.to_lowercase()),
            c if parens == 0 => inside.extend(c.to_lowercase()),
            _ => {}
        }
    }
    (plain, inside)
}

/// D-111: a trigger without `TriggerZones$` that D-111 gave the battlefield (this card
/// entering; combat and damage of this permanent or what it is attached to) must not be one
/// whose printed trigger condition names another zone for the card (CR 113.6b, 113.6k): the
/// trigger conditions of the Oracle text ("When …" / "Whenever …" up to the first comma, the
/// card's name taken out) that name a graveyard, a hand, a library, exile, the command zone,
/// casting or discarding are each said by the compiled card too. (An intervening "if" comes
/// after that comma: "When this enters, if you cast it" names nothing here.)
///
/// It reads `describe::rules_text`: a trigger condition is written "When …, " or
/// "Whenever …, " (pinned by `guard_phrases_are_still_written`).
fn trigger_zone_missing(oracle: &str, name: &str, def: &CardDef) -> bool {
    const ZONES: [&str; 7] = [
        "graveyard",
        "hand",
        "library",
        "exile",
        "command zone",
        "cast",
        "discard",
    ];
    fn conditions(text: &str) -> Vec<String> {
        text.split(['\n', '.', '/', '•'])
            .map(str::trim)
            .filter(|s| s.starts_with("when ") || s.starts_with("whenever "))
            .map(|s| s.split(',').next().unwrap_or(s).to_string())
            .collect()
    }
    fn says(condition: &str, zone: &str) -> bool {
        // "Is put into a graveyard from the battlefield" leaves the battlefield (CR 603.6c):
        // the zone it goes to is not where the ability works.
        if condition.contains("from the battlefield") && zone != "cast" && zone != "discard" {
            return false;
        }
        if zone.contains(' ') {
            return condition.contains(zone);
        }
        condition
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|w| w.starts_with(zone))
    }
    // (A script's Oracle text has its line breaks written as `\\n`.)
    let (plain, _) = outright_and_quoted(&oracle.replace("\\n", "\n"));
    let plain = plain.replace(&name.to_lowercase(), "this");
    let (compiled, _) = outright_and_quoted(&card_model::describe::rules_text(def).join("\n"));
    let (said, made) = (conditions(&plain), conditions(&compiled));
    ZONES.iter().any(|z| {
        said.iter().filter(|c| says(c, z)).count() > made.iter().filter(|c| says(c, z)).count()
    })
}

/// Words of the card's Oracle text that the compiled card has no counterpart for. What
/// the card says outright is compared with what the compiled card says outright; what it
/// gives to others in quotes, with the abilities the compiled card gives. (The quoted
/// abilities of tokens it makes are not compared: tokens are compiled on their own.)
///
/// This function reads `card_model::describe::rules_text`, so it depends on how that
/// text is worded. The phrases it relies on (pinned by `guard_phrases_are_still_written`
/// below; a wording change in `describe.rs` that breaks one fails that test instead of
/// silently changing which cards compile): the word "may" and the substring "up to"; the
/// word "unless"; the word "damage"; the words "another", "other" and "targets" (a
/// group of targets of one instruction, "each of one to two targets that are …");
/// "{t}" in costs; "attach this <type> to target creature you control" (Equip);
/// "its controller", "its owner", "that player", "target player", "target opponent",
/// "each player", "each opponent", "their"; "it deals"; "battlefield under your
/// control"; "you own" / "an opponent owns"; "can't be countered"; "an additional time".
fn oracle_words_missing(oracle: &str, def: &CardDef) -> Vec<&'static str> {
    let (plain, quoted) = outright_and_quoted(oracle);
    // CR 702.124j. Partner with always reveals, even where reminder text
    // abbreviates the search. Verify the exact named keyword, then compare
    // the rest without its expansion so other reveals and "may"s still count.
    let mut unexpanded = None;
    for a in &def.abilities {
        // CR 702.56a. The copy trigger's retargeting permission
        // may be omitted from a spell's reminder text.
        if let AbilityDef::OptionalCost {
            kind: card_model::OptionalCostKind::Replicate(0),
            cost,
        } = a
        {
            let Some(price) = &cost.mana else {
                return vec!["replicate price"];
            };
            let keyword = format!("replicate {}", price.to_text().to_lowercase());
            if !plain.split("\\n").any(|line| line.trim() == keyword) {
                return vec!["replicate price"];
            }
            let card = unexpanded.get_or_insert_with(|| def.clone());
            let trigger = card_model::replicate_trigger();
            if let Some(i) = card.abilities.iter().position(|b| *b == trigger) {
                card.abilities.remove(i);
            }
        }
        // CR 702.153a. The retargeting permission is inherent in the
        // keyword even when its reminder is abbreviated. Check the
        // printed number and remove only this exact copy trigger.
        if let AbilityDef::OptionalCost {
            kind: card_model::OptionalCostKind::Casualty(n),
            ..
        } = a
        {
            let keyword = format!("casualty {n}");
            if !plain.split("\\n").any(|line| line.trim() == keyword) {
                return vec!["casualty number"];
            }
            let card = unexpanded.get_or_insert_with(|| def.clone());
            let trigger = card_model::casualty_trigger();
            if let Some(i) = card.abilities.iter().position(|b| *b == trigger) {
                card.abilities.remove(i);
            }
        }
        if let AbilityDef::Commander(card_model::CommanderRule::PartnerWith(name)) = a {
            let keyword = format!("partner with {}", name.to_lowercase());
            if !plain.split("\\n").any(|line| line.trim() == keyword) {
                return vec!["partner with name"];
            }
            let card = unexpanded.get_or_insert_with(|| def.clone());
            let search = card_model::partner_search(name);
            if let Some(i) = card.abilities.iter().position(|b| *b == search) {
                card.abilities.remove(i);
            }
        }
    }
    let text = card_model::describe::rules_text(unexpanded.as_ref().unwrap_or(def)).join(" / ");
    let (compiled, compiled_quoted) = outright_and_quoted(&text);
    let has_word = |text: &str, word: &str| {
        text.split(|c: char| !c.is_ascii_alphabetic())
            .any(|w| w == word)
    };
    let mut missing = Vec::new();
    if plain.contains("plot booster") {
        // A separate instruction some Forge scripts put only in text.
        missing.push("opens a plot booster");
    }
    // D-501. Some scripts mention a permission only in
    // rules text. A separate permission must not cover it.
    if ["color", "type"].into_iter().any(|kind| {
        let text = format!("as though it were mana of any {kind}");
        // D-2236, D-2733. Count a typed emblem or combat grant once,
        // only inside the matched quote. It cannot account for a
        // separate spending clause outside that ability.
        let grant = usize::from(
            kind == "color"
                && quoted.matches(&text).count() == 1
                && compiled_quoted.matches(&text).count() == 1
                && (def
                    .abilities
                    .iter()
                    .any(crate::validation::links::entry_emblem)
                    || exile_casting::granted_private_spending(def)),
        );
        oracle.matches(&text).count() > compiled.matches(&text).count() + grant
    }) {
        missing.push("spend mana as though");
    }
    let mut compare = |plain: &str, compiled: &str| {
        // "You may": an optional instruction, or "up to" some number of things. "That
        // player may pay {2}. If they don't, …" is the same as "… unless that player pays
        // {2}" (CR 118.12a).
        let unless = compiled
            .split(|c: char| !c.is_ascii_alphabetic())
            .filter(|w| *w == "unless")
            .count();
        let plain_rest = plain.replacen("may pay", "pays", unless);
        // CR 207.2c–d. A hyphenated word in a flavor label
        // isn't an optional instruction. Still check the rule
        // after the dash and each other line independently.
        let optional = plain_rest.split("\\n").any(|line| {
            let Some((label, rule)) = line.split_once(" — ") else {
                return has_word(line, "may");
            };
            label
                .split(|c: char| !c.is_ascii_alphabetic() && c != '-')
                .any(|word| word.trim_matches('-') == "may")
                || has_word(rule, "may")
        });
        if optional && !has_word(compiled, "may") && !compiled.contains("up to") {
            missing.push("says may");
        }
        // "Unless": a condition or a payment that lets it not happen ("enters tapped
        // unless you control an Island", "counter target spell unless its controller pays").
        if has_word(plain, "unless") && !has_word(compiled, "unless") {
            missing.push("says unless");
        }
        // "Deals 1 damage": not life loss, which some scripts write instead (no lifelink,
        // no prevention, no damage triggers).
        if has_word(plain, "damage") && !has_word(compiled, "damage") {
            missing.push("says damage");
        }
        // "You get an emblem with …" (CR 114): an object of its own in the command zone, not
        // an effect that ends — which a script could make with the same Forge `Effect`.
        if has_word(plain, "emblem") && !has_word(compiled, "emblem") {
            missing.push("says emblem");
        }
        // "A copy of …, except it has haste": the exceptions of a copy effect (CR 707.9)
        // are part of what the copy is.
        let sentences = |text: &str, all: &[&str]| {
            text.split(['.', '/', '•'])
                .filter(|s| all.iter().all(|w| s.contains(w)))
                .count()
        };
        if sentences(plain, &["copy", "except"]) > 0 && !has_word(compiled, "except") {
            missing.push("says except");
        }
        // "Tap two other untapped creatures you control": a script may let the source
        // itself be tapped (Tidal Terror). (With `{T}` in the same cost it can't be.)
        let other_untapped =
            |t: &str| t.contains("other untapped") || t.contains("another untapped");
        if other_untapped(plain) && !other_untapped(compiled) && !compiled.contains("{t}, tap ") {
            missing.push("says other untapped");
        }
        // Revealing is an action other players see (CR 701.20): never one the card doesn't
        // take.
        // (Reminder text counts: "Plainscycling {2} (… reveal it …)".)
        if has_word(compiled, "reveal") && !oracle.to_lowercase().contains("reveal") {
            missing.push("reveals");
        }
        // "You may choose new targets for the copy": some scripts allow it where the card
        // doesn't (Reflections of Littjara).
        if compiled.contains("you may choose new targets for the cop")
            && !plain.contains("new target")
        {
            missing.push("says new targets");
        }
        // "[The token] gains haste until end of turn": an effect that ends, which a script
        // of a token copy may leave lasting ("that token gains haste").
        let token_gains = compiled.contains("token gains") || compiled.contains("tokens gain");
        if token_gains
            && sentences(plain, &["gain", "until end of turn"])
                > sentences(compiled, &["gain", "until end of turn"])
        {
            missing.push("says gains until end of turn");
        }
        // D-112: "Whenever one or more creatures die" triggers once for an event, "whenever a
        // creature dies" once for each creature (CR 603.2c): a script that writes one as the
        // other changes how often it triggers.
        // (Only zone changes: "whenever one or more creatures you control attack" is
        // "whenever you attack", "… deal noncombat damage to an opponent" is "whenever an
        // opponent is dealt noncombat damage".)
        let one_or_more = |t: &str| {
            t.match_indices("whenever one or more")
                // D-1134. “Whenever [this] and/or one or more other”
                // describes one group too. Start at the conjunction
                // so a comma in the source's name cannot end it.
                .chain(
                    t.match_indices(" and/or one or more other ")
                        .filter(|(i, _)| {
                            t[..*i]
                                .rsplit(['.', '\n'])
                                .next()
                                .is_some_and(|p| p.contains("whenever "))
                        }),
                )
                .filter(|(i, _)| {
                    let clause = &t[*i..];
                    // The comma between "noncreature, nonland" and
                    // similar adjectives is inside the event.
                    let end = clause.match_indices(',').find(|(at, _)| {
                        let adjective = clause[..*at].split_whitespace().next_back();
                        !(adjective.is_some_and(|word| word.starts_with("non"))
                            && clause[*at + 1..].trim_start().starts_with("non"))
                    });
                    let event = end.map_or(clause, |(at, _)| &clause[..at]);
                    // A source name can start with "Enter" in a trigger about
                    // counters. Only count the verb as a zone change.
                    has_word(event, "enter")
                        || has_word(event, "enters")
                        || has_word(event, "entering")
                        || [
                            " die",
                            " leave",
                            " put into",
                            " put onto",
                            " exiled",
                            " returned",
                            " milled",
                            " discarded",
                        ]
                        .iter()
                        .any(|v| event.contains(v))
                })
                .count()
        };
        if one_or_more(plain) != one_or_more(compiled) {
            missing.push("says one or more");
        }
        // "Another target creature": the ability's source can't be chosen.
        if (plain.contains("another target") || plain.contains("other target"))
            && !has_word(compiled, "another")
            && !has_word(compiled, "other")
            // (Several targets of one instruction are different objects anyway: CR 115.3.)
            && !has_word(compiled, "targets")
        {
            missing.push("another target");
        }
    };
    compare(&plain, &compiled);
    // D-175. Rebound stores a delayed trigger here (CR 702.88a),
    // suspend its two exile triggers (CR 702.62a), warp its delayed
    // trigger and the permission that creates (CR 702.185a),
    // never an ability in quotes. A token made by the spell has
    // its own quoted rules text, checked when compiling the token.
    if def.granted.iter().enumerate().any(|(i, _)| {
        !def.abilities.iter().any(|a| match a {
            AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Warp { end, permission },
                ..
            }) => usize::from(*end) == i || usize::from(*permission) == i,
            AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Madness { trigger } | AltKind::Miracle { trigger },
                ..
            }) => usize::from(*trigger) == i,
            AbilityDef::FlashWithSacrifice { cleanup } => usize::from(*cleanup) == i,
            AbilityDef::Cipher { trigger } | AbilityDef::Paradigm { trigger } => {
                usize::from(*trigger) == i
            }
            AbilityDef::Rebound { upkeep } => usize::from(*upkeep) == i,
            AbilityDef::Suspend { upkeep, last, .. } => {
                usize::from(*upkeep) == i || usize::from(*last) == i
            }
            _ => false,
        })
    }) {
        compare(&quoted, &compiled_quoted);
    }
    // D-109: a rule about casting or activating holds when the card says — "during your
    // turn", "this turn", "each turn" ("more than one … each turn"), "only any time …" —
    // which a script can leave out (a `Condition$` or a duration dropped would make it hold
    // all the time).
    let rule_sentences = |text: &str| -> Vec<String> {
        text.split(['.', '/', '•'])
            .filter(|s| {
                [
                    "can't cast",
                    "can't activate",
                    "can't be activated",
                    "as though",
                ]
                .iter()
                .any(|k| s.contains(k))
            })
            .map(str::to_string)
            .collect()
    };
    let (said, made) = (rule_sentences(&plain), rule_sentences(&compiled));
    for phrase in [
        "during your turn",
        "this turn",
        "each turn",
        "only any time",
    ] {
        // ("Each player who has cast a nonartifact spell this turn can't cast additional
        // nonartifact spells" is "… can't cast more than one nonartifact spell each turn".)
        let limit = |s: &String| s.contains("more than") && s.contains("each turn");
        if said.iter().any(|s| s.contains(phrase))
            && !made
                .iter()
                .any(|s| s.contains(phrase) || (phrase == "this turn" && limit(s)))
        {
            missing.push("says when a rule holds");
            break;
        }
    }
    // "Choose a creature type" / "of the chosen type": a choice, and what refers to it, are
    // said by the card exactly where the compiled card says them (D-076).
    // D-708. In both texts this refers to the current type of
    // the iteration, not a previous creature type choice.
    let per_type = "for each card type, you may put a card of that type";
    // D-957. Only the matching clause is iterative. Any other
    // reference to a chosen type must still be accounted for.
    let per_spell = "for each nonland card type, you may cast a spell of that type";
    let adjusted;
    let choices = if compiled.contains(per_spell) {
        adjusted = plain.replace(
            per_spell,
            "for each nonland card type, you may cast a matching spell",
        );
        &adjusted
    } else if compiled.contains(per_type) {
        adjusted = plain.replace(per_type, "for each card type, you may put a matching card");
        &adjusted
    } else {
        &plain
    };
    // ("Choose a creature type. Draw a card for each permanent you control of that
    // type": the type just chosen. "Gains protection from the color of your choice" is
    // "choose a color. … gains protection from the chosen color", D-108.)
    let said = choices
        .replace(
            "of the creature type of your choice",
            "choose a creature type. of the chosen type",
        )
        .replace("of that type", "of the chosen type")
        .replace(
            "protection from the color of your choice",
            "protection from the chosen color",
        );
    // CR 608.2d. A color of your choice is selected on resolution.
    // Require an actual choice in the compiled instruction.
    let said = if compiled.contains("choose a color") {
        said.replace("of the color of your choice", "of the chosen color")
    } else {
        said
    };
    for phrase in [
        "chosen type",
        "chosen color",
        "choose a creature type",
        "choose a basic land type",
    ] {
        if said.contains(phrase) != compiled.contains(phrase) {
            missing.push("says chosen");
            break;
        }
    }
    // "{T}" in a cost: a script can leave it out (Lotus Ring's given "{T}, Sacrifice this
    // creature: …" is scripted as "Sacrifice this"), and a mana ability without it can be
    // activated again and again (D-066).
    let taps = |t: &str| t.matches("{t}").count();
    if taps(&plain) > taps(&compiled)
        || (!def.granted.is_empty() && taps(&quoted) > taps(&compiled_quoted))
    {
        missing.push("{T}");
    }
    // "Target creature you control" where the card says "target creature": some scripts
    // narrow a target to what Forge's AI should pick. (Equip is a keyword: its "target
    // creature you control" is reminder text.)
    // ("attach this Equipment to …": the card's own type, whatever `describe` calls it.)
    // ("Equip legendary creature {3}" (CR 702.6c) is "attach this Equipment to target
    // legendary creature you control. Activate only as a sorcery.")
    // CR 702.151a. Only the generated reconfigure activations
    // get this label. Keep checking any other targets on the card.
    let mut aimed = compiled
        .split(" / ")
        .filter(|line| !line.starts_with("reconfigure — "))
        .collect::<Vec<_>>()
        .join(" / ");
    while let Some(i) = aimed.find("attach this ") {
        let rest = &aimed[i + "attach this ".len()..];
        // CR 702.6e. The expanded planeswalker variant includes
        // an as-though clause before the timing restriction.
        let walker = " to target planeswalker you control as though it were a creature. activate only as a sorcery";
        if let Some(j) = rest.find(walker)
            && !rest[..j].contains([' ', '.', '/', ':'])
        {
            aimed.replace_range(i..i + "attach this ".len() + j + walker.len(), "");
            continue;
        }
        let tail = " to target creature you control";
        let equip_tail = " you control. activate only as a sorcery";
        let quality = rest.find(" to target ").and_then(|j| {
            let phrase = &rest[j..];
            let k = phrase.find(equip_tail)?;
            (!rest[..j].contains([' ', '.', '/', ':']) && !phrase[..k].contains(['.', '/', ':']))
                .then_some(j + k + equip_tail.len())
        });
        if let Some(len) = quality {
            aimed.replace_range(i..i + "attach this ".len() + len, "");
            continue;
        }
        match rest.find(tail) {
            Some(j) if !rest[..j].contains([' ', '.', '/', ':']) => {
                let end = i + "attach this ".len() + j + tail.len();
                aimed.replace_range(i..end, "");
            }
            _ => {
                // Not Equip: keep the rest of the text to be looked at.
                aimed.replace_range(i..i + "attach this ".len(), "");
            }
        }
    }
    let narrowed = aimed.split("target ").skip(1).any(|rest| {
        rest.split(['.', ':', '•', '/'])
            .next()
            .is_some_and(|phrase| phrase.contains("you control"))
    });
    if narrowed && !plain.contains("you control") && !plain.contains("your") {
        missing.push("target you control");
    }
    // Some scripts omit "you control" from a color-qualified
    // damage source. A restriction on what receives damage cannot
    // serve in its place (D-265).
    for color in ["white", "blue", "black", "red", "green"] {
        if plain.contains(&format!("{color} source you control would deal"))
            && compiled.contains(&format!("{color} source would deal"))
        {
            missing.push("damage source you control");
            break;
        }
    }
    // "Its controller gains life", "that player discards a card": the card names a player
    // other than "you", and the compiled card must too (a script that writes `Defined$
    // You` there would give it to the wrong player).
    let other_player = [
        "its controller",
        "its owner ",
        "that player",
        "defending player",
        "that creature's controller",
        "that spell's controller",
        "that permanent's controller",
    ];
    let named = [
        "its controller",
        "its owner",
        "that permanent's controller creates",
        "that creature's controller sacrifices it",
        "excess damage is dealt to the second creature's controller instead",
        "excess damage is dealt to that creature's controller instead",
        "that player",
        "target player",
        "target opponent",
        "each player",
        "each opponent",
        "their",
        "defending player",
    ];
    // D-2211. A matching explicit spell controller accounts for
    // that reference alone. It cannot cover a different player.
    if other_player
        .iter()
        .any(|&w| plain.contains(w) && !(w == "that spell's controller" && compiled.contains(w)))
        && !named.iter().any(|w| compiled.contains(w))
    {
        missing.push("another player");
    }
    // "That artifact deals damage equal to its mana value to …": the other object is the
    // source of the damage (its color, lifelink and deathtouch count), which some scripts
    // make the card itself.
    // D-594. The watched creature in a delayed trigger is
    // described as that permanent (CR 603.7c). Match the
    // whole trigger clause once per compiled counterpart.
    // Keep checking any other dealer in the text.
    let dealers = plain.replacen(
        "choose target creature you control. whenever that creature deals combat damage to a player or planeswalker this turn,",
        "",
        compiled.matches("choose target creature you control. whenever that permanent deals combat damage to a player or a planeswalker this turn,").count(),
    );
    // D-1347. The player-only watch can follow a targeted
    // modifier. Match one such clause per compiled watch.
    let dealers = dealers.replacen(
        "whenever that creature deals combat damage to a player this turn,",
        "",
        compiled
            .matches("whenever that permanent deals combat damage to a player this turn,")
            .count(),
    );
    // D-2149. An unqualified combat damage event watches the
    // same dealer without requiring a player recipient.
    let dealers = dealers.replacen(
        "whenever that creature deals combat damage this turn,",
        "",
        compiled
            .matches("whenever that permanent deals combat damage this turn,")
            .count(),
    );
    // D-1575. A condition watching the actual dealer, not a damage effect.
    let combat = "whenever that creature deals combat damage to a player this combat,";
    let dealers = dealers.replacen(combat, "", compiled.matches(combat).count());
    for noun in [
        "artifact",
        "creature",
        "permanent",
        "land",
        "enchantment",
        "planeswalker",
        "spell",
        "source",
    ] {
        if dealers.contains(&format!("that {noun} deals")) && !compiled.contains("it deals") {
            missing.push("that one deals damage");
        }
    }
    // "Return it to the battlefield under your control" against "… under its owner's
    // control": some scripts give control where the card doesn't (or the other way).
    // ("Enters the battlefield under your control" is old wording for "you control".)
    // ("… onto the battlefield tapped under your control" counts too.)
    // D-2563. "Put that card on" also specifies the controller.
    let under = |t: &str| {
        t.replace("battlefield tapped under", "battlefield under")
            .replace(
                "put that card on the battlefield under your control",
                "put that card onto the battlefield under your control",
            )
    };
    // D-618. The shorter wording still specifies both the
    // controller and a finality counter on the returned card.
    let short = "return that card under your control with a finality counter on it";
    let explicitly_controlled = under(&plain).replace(
        short,
        "return that card to the battlefield under your control with a finality counter on it",
    );
    // CR 110.2a. A player instructed to return the Aura
    // without a specified controller puts it under their control.
    let explicitly_controlled = if explicitly_controlled
        .contains("to the battlefield at the beginning of the next end step")
        && def
            .granted
            .iter()
            .enumerate()
            .any(|(i, a)| crate::validation::links::delayed_aura_choice(def, i, a))
    {
        explicitly_controlled.replace(
            "to the battlefield at the beginning of the next end step",
            "to the battlefield under your control at the beginning of the next end step",
        )
    } else {
        explicitly_controlled
    };
    // D-1129, CR 110.2a. An unqualified instruction to return a
    // card is performed by the resolving object's controller.
    // Keep explicit owner wording distinct, and only accept the
    // bare clause for a death, an individual arrival in your
    // graveyard, your own graveyard target or a chapter blinking
    // its own Saga (D-1365).
    let controlled = under(&compiled);
    let implicit_return = plain.contains("to the battlefield")
        && def.abilities.iter().any(|a| {
            let death = matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Dies(ObjFilter::This | ObjFilter::ThisMatching(_)),
                    body: Body::Effect(Mode {
                        effect: Effect::PutInto {
                            what: ObjRef::TriggeringCard, to: CardDest::Battlefield { .. }, ..
                        } | Effect::ReturnToBattlefield { what: ObjRef::TriggeringCard },
                        ..
                    }),
                    ..
                }
            );
            let own_graveyard = matches!(a, AbilityDef::Spell(Body::Effect(m))
                if matches!(m.targets.as_slice(), [TargetFilter::CardInGraveyard { whose: Who::You, .. }])
                    && controlled.matches("battlefield under your control").count() == 1);
            let arrival = matches!(a, AbilityDef::Triggered {
                when, body:Body::Effect(Mode {effect:Effect::PutInto {
                    what:ObjRef::TriggeringCard, to:CardDest::Battlefield{..},controller:Some(PlayerRef::You),..
                },..}),..
            } if when.your_graveyard_permanent() && controlled.matches("battlefield under your control").count()==1);
            let saga = matches!(a, AbilityDef::Triggered {
                when: Trigger::Chapter(_), body:Body::Effect(Mode {effect:Effect::Seq(effects),..}),..
            } if matches!(effects.as_slice(), [..,Effect::Note(exile),Effect::PutInto {
                what:ObjRef::Noted, to:CardDest::Battlefield{ tapped:false }, controller:Some(PlayerRef::You),transformed:false,..
            }] if matches!(exile.as_ref(),Effect::Exile{what:ObjRef::This})));
            (death || own_graveyard || arrival || saga) && plain.split(['.', '\n']).map(str::trim).any(|line| {
                let line = line.strip_suffix(" tapped").unwrap_or(line);
                death && (line.contains(" dies,") || line.contains(" die,"))
                    && (line.ends_with(", return it to the battlefield")
                        || line.ends_with(", return them to the battlefield"))
                    || saga && line.ends_with("exile this saga, then return it to the battlefield")
                    || arrival && line.contains("your graveyard") && line.ends_with(", put it onto the battlefield")
                    || own_graveyard && line.starts_with("return target ")
                        && line.ends_with(" creature card from your graveyard to the battlefield")
            })
        });
    if controlled.contains("battlefield under your control")
        != (implicit_return
            || explicitly_controlled.contains("to the battlefield under your control"))
        || (plain.contains(short)
            && (compiled.matches("battlefield under your control").count()
                != explicitly_controlled
                    .matches("to the battlefield under your control")
                    .count()
                || compiled.matches("finality counter").count() < plain.matches(short).count()))
    {
        missing.push("under your control");
    }
    // Rules a script may leave out where Forge handles them elsewhere (D-073): "this spell
    // can't be countered", "… triggers an additional time".
    for phrase in ["can't be countered", "an additional time"] {
        if plain.contains(phrase) && !compiled.contains(phrase) {
            missing.push(if phrase == "an additional time" {
                "says an additional time"
            } else {
                "says can't be countered"
            });
        }
    }
    // "Is put into your graveyard from the battlefield" is about whose card it is; the
    // script may say whose creature it was.
    for (says, has, word) in [
        (
            "into your graveyard from the battlefield",
            "you own",
            "put into your graveyard",
        ),
        (
            "into an opponent's graveyard from the battlefield",
            "an opponent owns",
            "put into an opponent's graveyard",
        ),
    ] {
        // A graveyard watch can also state the exact destination.
        if plain.contains(says) && !compiled.contains(says) && !compiled.contains(has) {
            missing.push(word);
        }
    }
    missing.sort();
    missing.dedup();
    missing
}

/// Where each `A:`/`T:`/`S:`/`R:` line sits among the others, so abilities keep the
/// script's order.
struct LineOrder {
    abilities: Vec<usize>,
    triggers: Vec<usize>,
    statics: Vec<usize>,
    replacements: Vec<usize>,
}

fn line_order(face: &Face) -> LineOrder {
    let mut o = LineOrder {
        abilities: Vec::new(),
        triggers: Vec::new(),
        statics: Vec::new(),
        replacements: Vec::new(),
    };
    for (n, kind) in face.order.iter().filter(|&&k| k != 'K').enumerate() {
        match kind {
            'A' => o.abilities.push(n),
            'T' => o.triggers.push(n),
            'S' => o.statics.push(n),
            'R' => o.replacements.push(n),
            _ => {}
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::parse;

    fn known() -> Known {
        Known {
            sized_tokens: Default::default(),
            fixed_toughness_tokens: Default::default(),
            aura_tokens: Default::default(),
            quoted_tokens: Default::default(),
            subtypes: ["Elf", "Zombie", "Dragon", "Mountain", "Wizard"]
                .into_iter()
                .map(String::from)
                .collect(),
        }
    }

    fn compile_text(text: &str) -> Result<Compiled, Blockers> {
        compile(&parse(text).unwrap(), &known())
    }

    // Invented cards in Forge's format.
    #[test]
    fn a_simple_creature_compiles_with_its_abilities_in_script_order() {
        let c = compile_text(
            "Name:Test Chanter\nManaCost:1 B\nTypes:Legendary Creature Zombie Wizard\nPT:2/3\nK:Flying\n\
             T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self,Zombie.Other+YouCtrl | Execute$ TrigDraw | TriggerDescription$ text\n\
             SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ DBLose\n\
             SVar:DBLose:DB$ LoseLife | LifeAmount$ 1\n\
             S:Mode$ Continuous | Affected$ Creature.Zombie+Other+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ text\n\
             A:AB$ PumpAll | Cost$ 1 B T | ValidCards$ Zombie | KW$ Menace | SpellDescription$ text\n\
             Oracle:text",
        )
        .unwrap();
        let d = &c.def;
        assert_eq!(d.name, "Test Chanter");
        assert_eq!(d.mana_cost.as_ref().unwrap().to_text(), "{1}{B}");
        assert_eq!(d.supertypes, [Supertype::Legendary]);
        assert_eq!(d.card_types, [CardType::Creature]);
        assert_eq!(d.creature_types, ["Zombie", "Wizard"]);
        assert_eq!((d.power, d.toughness), (Some(2), Some(3)));
        assert_eq!(d.keywords, [Keyword::Flying]);
        assert_eq!(d.abilities.len(), 3);
        // In the order written: trigger, static, activated.
        let AbilityDef::Triggered { when, body, .. } = &d.abilities[0] else {
            panic!("{:?}", d.abilities[0]);
        };
        // "This or another Zombie you control dies."
        let Trigger::Dies(ObjFilter::ThisOr(sel)) = when else {
            panic!("{when:?}");
        };
        assert_eq!(sel.subtypes, ["Zombie"]);
        assert_eq!(sel.controller, Who::You);
        assert!(!sel.other);
        let Body::Effect(mode) = body else { panic!() };
        assert!(matches!(&mode.effect, Effect::Seq(v) if v.len() == 2));
        assert!(matches!(d.abilities[1], AbilityDef::Static { .. }));
        let AbilityDef::Activated { cost, .. } = &d.abilities[2] else {
            panic!();
        };
        assert!(cost.tap && cost.mana.as_ref().unwrap().to_text() == "{1}{B}");
    }

    #[test]
    fn anything_not_understood_blocks_the_card_and_is_named() {
        let blockers = |text: &str| compile_text(text).unwrap_err();
        let base = "Name:Test Card\nManaCost:1 R\nTypes:Sorcery\n";
        // An unknown effect API.
        let b = blockers(&format!("{base}A:SP$ UnknownAction | ValidTgts$ Creature"));
        assert!(b.contains("api:UnknownAction"), "{b:?}");
        // A known API with a parameter the compiler doesn't read.
        let b = blockers(&format!(
            "{base}A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | DivideEvenly$ True"
        ));
        assert_eq!(
            b.into_iter().collect::<Vec<_>>(),
            ["param:DealDamage.DivideEvenly"]
        );
        // A filter property that isn't a known subtype is not taken for one.
        let b = blockers(&format!(
            "{base}A:SP$ Destroy | ValidTgts$ Creature.DamagedBy"
        ));
        assert!(b.contains("filter:.DamagedBy"), "{b:?}");
        let b = blockers(&format!("{base}A:SP$ DestroyAll | ValidCards$ Gremlin"));
        assert!(b.contains("filter:Gremlin"), "{b:?}");
        // An expression form that isn't supported.
        let b = blockers(&format!(
            "{base}A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X\nSVar:X:Count$YourPoisonCounters/ThirdUp"
        ));
        assert!(b.iter().any(|x| x.starts_with("expr:")), "{b:?}");
        // A keyword the engine doesn't have, an unknown line, a second face.
        let b = blockers(
            "Name:Test Card\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nK:Banding\nMystery:1",
        );
        assert!(
            b.contains("kw:Banding") && b.contains("line:Mystery"),
            "{b:?}"
        );
        let b = blockers(
            "Name:A\nTypes:Creature Elf\nAlternateMode:Flip\nALTERNATE\nName:B\nTypes:Creature Elf",
        );
        assert!(b.contains("layout:Flip"), "{b:?}");
        // An ability variable nothing refers to.
        let b = blockers(&format!(
            "{base}A:SP$ Draw | NumCards$ 2\nSVar:DBExtra:DB$ GainLife | LifeAmount$ 3"
        ));
        assert!(b.contains("svar:unused-ability"), "{b:?}");
        // Descriptions and AI hints are not rules: they block nothing.
        assert!(compile_text(&format!(
            "{base}A:SP$ Draw | NumCards$ 2 | SpellDescription$ Draw two cards. | AILogic$ Whatever\nSVar:PlayMain1:TRUE\nDeckHas:Ability$Draw"
        ))
        .is_ok());
    }

    #[test]
    fn where_x_is_a_count_it_is_worked_out_once() {
        let c = compile_text(
            "Name:Test Blast\nManaCost:2 R\nTypes:Sorcery\nA:SP$ DamageAll | NumDmg$ X | ValidCards$ Creature\nSVar:X:Count$Valid Mountain.YouCtrl",
        )
        .unwrap();
        let AbilityDef::Spell(Body::Effect(mode)) = &c.def.abilities[0] else {
            panic!();
        };
        let Effect::Seq(v) = &mode.effect else {
            panic!()
        };
        assert!(matches!(&v[0], Effect::SetX(Amount::Count(s)) if s.subtypes == ["Mountain"]));
        assert!(matches!(
            &v[1],
            Effect::DamageEach {
                amount: Amount::X,
                ..
            }
        ));
    }

    #[test]
    fn mana_costs() {
        assert_eq!(mana_cost("no cost"), Ok(None));
        assert_eq!(
            mana_cost("X 2 G G").unwrap().unwrap().to_text(),
            "{X}{2}{G}{G}"
        );
        assert_eq!(
            mana_cost("1 WU WR").unwrap().unwrap().to_text(),
            "{1}{W/U}{R/W}"
        );
        assert_eq!(
            mana_cost("WP UP BP RP GP").unwrap().unwrap().to_text(),
            "{W/P}{U/P}{B/P}{R/P}{G/P}"
        );
        assert_eq!(
            mana_cost("CW CU CB CR CG").unwrap().unwrap().to_text(),
            "{C/W}{C/U}{C/B}{C/R}{C/G}"
        );
        for shard in ["2U", "WUP", "PU", "UWU", "CC", "GG"] {
            assert_eq!(mana_cost(shard), Err(format!("mana:{shard}")));
        }
    }

    /// `oracle_words_missing` reads `describe::rules_text`. Each phrase it depends on is
    /// rendered here from a small card, so a wording change in `describe.rs` fails this
    /// test instead of silently changing which cards compile.
    #[test]
    fn guard_phrases_are_still_written() {
        use card_model::{
            AbilityDef, Amount, Body, CardDef, CardType, Cost, DamageBy, Effect, Mode, ObjFilter,
            ObjRef, PlayerRef, Selector, TargetFilter, TargetGroup, TargetRef, Trigger, Who,
        };
        let spell =
            |targets: Vec<TargetFilter>, effect: Effect, groups: Vec<TargetGroup>| CardDef {
                name: "Test".into(),
                card_types: vec![CardType::Instant],
                abilities: vec![AbilityDef::Spell(Body::Effect(Mode {
                    targets,
                    effect,
                    groups,
                }))],
                ..CardDef::default()
            };
        let text = |def: &CardDef| {
            card_model::describe::rules_text(def)
                .join(" / ")
                .to_lowercase()
        };
        let has_word =
            |t: &str, w: &str| t.split(|c: char| !c.is_ascii_alphabetic()).any(|x| x == w);
        let draw = Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        };
        // "may"
        let t = text(&spell(vec![], Effect::May(Box::new(draw.clone())), vec![]));
        assert!(has_word(&t, "may"), "{t}");
        // "damage", "it deals"
        let t = text(&spell(
            vec![TargetFilter::AnyTarget],
            Effect::DealDamage {
                to: TargetRef::Target(0),
                amount: Amount::Fixed(2),
                by: DamageBy::Triggering,
            },
            vec![],
        ));
        assert!(has_word(&t, "damage") && t.contains("it deals"), "{t}");
        // "reveal" (a search that shows what it found)
        let t = text(&spell(
            vec![],
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: card_model::CardZone::Library,
                cards: vec![Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                }],
                count: Amount::Fixed(1),
                must: false,
                to: card_model::CardDest::Hand,
                reveal: true,
                shuffle: true,
                optional: false,
                share_land_type: false,
                selection: None,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
                by: Picker::Owner,
                shown: HandShown::No,
            },
            vec![],
        ));
        assert!(has_word(&t, "reveal"), "{t}");
        // "other untapped" (a cost that taps other permanents than its source)
        let t = text(&CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![AbilityDef::Activated {
                cost: Cost {
                    tap_others: Some(card_model::CostChoice {
                        count: 2,
                        what: vec![Selector {
                            types: vec![CardType::Creature],
                            other: true,
                            ..Selector::default()
                        }],
                    }),
                    ..Cost::default()
                },
                timing: card_model::Timing::Instant,
                only_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                from: card_model::ActivationZone::Battlefield,
                cycling: false,
                equip: false,
                reduce: None,
                limit: None,
            }],
            ..CardDef::default()
        });
        assert!(t.contains("other untapped"), "{t}");
        // "emblem"
        let t = text(&CardDef {
            granted: vec![AbilityDef::Triggered {
                when: Trigger::GainsLife(Who::You),
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                once_each_turn: false,
            }],
            ..spell(vec![], Effect::Emblem { abilities: vec![0] }, vec![])
        });
        assert!(
            has_word(&t, "emblem") && t.contains("you get an emblem with \"whenever you gain life"),
            "{t}"
        );
        // "you may choose new targets for the copy"
        let t = text(&spell(
            vec![TargetFilter::Spell],
            Effect::CopySpell {
                haste_and_sacrifice: None,
                uncopyable: false,
                copier: None,
                what: ObjRef::Target(0),
                count: Amount::Fixed(1),
                new_targets: true,
                except: Vec::new(),
            },
            vec![],
        ));
        assert!(t.contains("you may choose new targets for the copy"), "{t}");
        // "another" (a target that excludes the source)
        let another = Selector {
            types: vec![CardType::Creature],
            other: true,
            ..Selector::default()
        };
        let t = text(&spell(
            vec![TargetFilter::Permanent(vec![another])],
            Effect::Destroy {
                what: ObjRef::Target(0),
            },
            vec![],
        ));
        assert!(has_word(&t, "another"), "{t}");
        // "targets" (one word "target" for one to two targets)
        let t = text(&spell(
            vec![TargetFilter::Creature, TargetFilter::Creature],
            Effect::Together(vec![
                Effect::Destroy {
                    what: ObjRef::Target(0),
                },
                Effect::Destroy {
                    what: ObjRef::Target(1),
                },
            ]),
            vec![TargetGroup {
                pair: None,
                variable: None,
                one_graveyard: false,
                division: None,
                first: 0,
                count: 2,
                min: 1,
            }],
        ));
        assert!(has_word(&t, "targets"), "{t}");
        // "that player", "its controller", "target player", "their"
        for (who, phrase) in [
            (PlayerRef::TriggeringPlayer, "that player"),
            (PlayerRef::TriggeringController, "its controller"),
            (PlayerRef::EachOpponent, "each opponent"),
            (PlayerRef::Each, "each player"),
        ] {
            let t = text(&spell(
                vec![],
                Effect::Draw {
                    who,
                    amount: Amount::Fixed(1),
                },
                vec![],
            ));
            assert!(t.contains(phrase), "{t}");
        }
        let t = text(&spell(
            vec![TargetFilter::Player],
            Effect::Draw {
                who: PlayerRef::Target(0),
                amount: Amount::Fixed(1),
            },
            vec![],
        ));
        assert!(t.contains("target player"), "{t}");
        // "{t}" in a cost
        let tapper = CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Artifact],
            abilities: vec![AbilityDef::Activated {
                cost: Cost {
                    tap: true,
                    ..Cost::default()
                },
                timing: card_model::Timing::Instant,
                only_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                from: card_model::ActivationZone::Battlefield,
                cycling: false,
                equip: false,
                reduce: None,
                limit: None,
            }],
            ..CardDef::default()
        };
        assert!(text(&tapper).to_lowercase().contains("{t}"));
        // Equip: "attach this <type> to target creature you control" is not "narrowed".
        let equipment = CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Artifact],
            creature_types: vec!["Equipment".into()],
            abilities: vec![AbilityDef::Activated {
                cost: Cost::default(),
                timing: card_model::Timing::Sorcery,
                only_if: None,
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::Permanent(vec![Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        ..Selector::default()
                    }])],
                    effect: Effect::AttachThis {
                        to: ObjRef::Target(0),
                    },
                    groups: vec![],
                }),
                from: card_model::ActivationZone::Battlefield,
                cycling: false,
                equip: false,
                reduce: None,
                limit: None,
            }],
            ..CardDef::default()
        };
        let t = text(&equipment);
        assert!(
            t.contains("attach this equipment to target creature you control"),
            "{t}"
        );
        assert!(oracle_words_missing("equip {1}", &equipment).is_empty());
        // D-114: "equip legendary creature {1}" (CR 702.6c) is written "attach this
        // Equipment to target legendary creature you control. Activate only as a sorcery.",
        // which isn't "narrowed" either — but the same target without the sorcery timing is.
        let mut legendary = equipment.clone();
        if let AbilityDef::Activated {
            body: Body::Effect(m),
            ..
        } = &mut legendary.abilities[0]
            && let TargetFilter::Permanent(s) = &mut m.targets[0]
        {
            s[0].supertypes = vec![card_model::Supertype::Legendary];
        }
        let t = text(&legendary);
        assert!(
            t.contains(
                "attach this equipment to target legendary creature you control. activate only as a sorcery"
            ),
            "{t}"
        );
        assert!(oracle_words_missing("equip legendary creature {1}", &legendary).is_empty());
        if let AbilityDef::Activated { timing, .. } = &mut legendary.abilities[0] {
            *timing = card_model::Timing::Instant;
        }
        assert_eq!(
            oracle_words_missing("{1}: attach it to target legendary creature.", &legendary),
            ["target you control"]
        );
        // "says chosen" (D-076): "choose a creature type", "of the chosen type", "of the
        // chosen color" are written as the guard reads them.
        let banner = CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Artifact],
            abilities: vec![
                AbilityDef::Replacement {
                    replaces: card_model::Replaces::ThisEnters,
                    with: card_model::ReplaceWith::Choose(card_model::ChoiceOf::CreatureType),
                },
                AbilityDef::Static {
                    affected: card_model::Affected::All(Selector {
                        types: vec![CardType::Creature],
                        chosen: Some(card_model::OfChosen::Type),
                        ..Selector::default()
                    }),
                    effects: vec![card_model::ContinuousEffect::ModifyPT(1, 1)],
                    only_if: None,
                },
                AbilityDef::Static {
                    affected: card_model::Affected::All(Selector {
                        types: vec![CardType::Creature],
                        chosen: Some(card_model::OfChosen::Color),
                        ..Selector::default()
                    }),
                    effects: vec![card_model::ContinuousEffect::ModifyPT(1, 1)],
                    only_if: None,
                },
            ],
            ..CardDef::default()
        };
        let t = text(&banner);
        assert!(
            t.contains("choose a creature type")
                && t.contains("chosen type")
                && t.contains("chosen color"),
            "{t}"
        );
        // D-108: "the color of your choice" is a chosen color the guard sees; the compiled
        // "choose a color. … protection from the chosen color" says it.
        let ward = spell(
            vec![TargetFilter::Creature],
            Effect::Seq(vec![
                Effect::Choose(card_model::ChoiceOf::Color),
                Effect::Apply {
                    what: ObjRef::Target(0),
                    effects: vec![card_model::ContinuousEffect::AddKeywords(vec![
                        card_model::Keyword::Protection(card_model::Quality::ChosenColor),
                    ])],
                    until_end_of_turn: true,
                },
            ]),
            vec![],
        );
        let t = text(&ward);
        assert!(t.contains("protection from the chosen color"), "{t}");
        assert!(
            oracle_words_missing(
                "target creature gains protection from the color of your choice until end of turn.",
                &ward
            )
            .is_empty()
        );
        // ... but a narrowed target elsewhere still is.
        let narrowed = spell(
            vec![TargetFilter::Permanent(vec![Selector {
                types: vec![CardType::Creature],
                controller: Who::You,
                ..Selector::default()
            }])],
            Effect::Destroy {
                what: ObjRef::Target(0),
            },
            vec![],
        );
        assert_eq!(
            oracle_words_missing("destroy target creature.", &narrowed),
            ["target you control"]
        );
        // "you own": a creature put into your graveyard from the battlefield
        let dies = CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![AbilityDef::Triggered {
                when: Trigger::Dies(ObjFilter::Matching(Selector {
                    types: vec![CardType::Creature],
                    owner: Who::You,
                    ..Selector::default()
                })),
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                once_each_turn: false,
            }],
            ..CardDef::default()
        };
        assert!(text(&dies).contains("you own"), "{}", text(&dies));
        // "can't be countered", "an additional time"
        let t = text(&CardDef {
            abilities: vec![AbilityDef::CantBeCountered { spells: None }],
            ..CardDef::default()
        });
        assert!(t.contains("can't be countered"), "{t}");
        let t = text(&CardDef {
            abilities: vec![AbilityDef::AdditionalTrigger {
                sources: ObjFilter::This,
                cause: None,
                include_spells: false,
                requires_story: false,
                include_emblems: false,
            }],
            ..CardDef::default()
        });
        assert!(t.contains("an additional time"), "{t}");
        // "except" (copy exceptions) and "token gains … until end of turn" (D-074).
        let t = text(&spell(
            vec![TargetFilter::Creature],
            Effect::CopyPermanent {
                what: card_model::CopyWhat::Obj(ObjRef::Target(0)),
                count: Amount::Fixed(1),
                except: vec![card_model::CopyExcept::NotLegendary],
                gains: vec![card_model::Keyword::Haste],
                tapped: false,
                attacking: false,
            },
            vec![],
        ));
        assert!(
            has_word(&t, "except") && t.contains("copy") && t.contains("token gains"),
            "{t}"
        );
        // "unless" and "battlefield under your control" are pinned by the cards in
        // forge_features.rs (Pay unless; return under your control).
        // D-109: when a rule about casting or activating holds — "during your turn", "each
        // turn", "only any time", and "this turn" for a lasting one (and "unless they're
        // mana abilities" for the "unless" guard).
        let rule = |rule: card_model::PlayerRule, only_if| CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![AbilityDef::PlayerRule {
                who: Who::Opponent,
                rule,
                only_if,
            }],
            ..CardDef::default()
        };
        let cant = |more_than, unless_sorcery_timing| card_model::PlayerRule::CantCast {
            spells: vec![],
            from: vec![],
            more_than,
            unless_sorcery_timing,
        };
        let t = text(&rule(
            cant(None, false),
            Some(card_model::Condition::YourTurn),
        ));
        assert!(
            t.contains("can't cast") && t.contains("during your turn"),
            "{t}"
        );
        let t = text(&rule(cant(Some(1), false), None));
        assert!(t.contains("can't cast") && t.contains("each turn"), "{t}");
        let t = text(&rule(cant(None, true), None));
        assert!(
            t.contains("only any time") && t.contains("could cast"),
            "{t}"
        );
        let t = text(&rule(
            card_model::PlayerRule::CantActivate {
                sources: card_model::Affected::All(Selector::default()),
                zones: vec![],
                abilities: card_model::Activations::NotMana,
            },
            Some(card_model::Condition::YourTurn),
        ));
        assert!(
            t.contains("can't activate")
                && t.contains("during your turn")
                && has_word(&t, "unless"),
            "{t}"
        );
        let mut silence = spell(
            vec![],
            Effect::Lasting {
                abilities: vec![0],
                about: None,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
            vec![],
        );
        silence.granted = vec![AbilityDef::PlayerRule {
            who: Who::Opponent,
            rule: cant(None, false),
            only_if: None,
        }];
        let t = text(&silence);
        assert!(t.contains("can't cast") && t.contains("this turn"), "{t}");
        let t = text(&rule(
            card_model::PlayerRule::CastAsThoughFlash { spells: vec![] },
            None,
        ));
        assert!(t.contains("as though"), "{t}");
        // D-112: "whenever one or more … die / enter / leave" for a trigger on a batch, and
        // not for one on each object.
        let zone_trigger = |one_or_more: bool, to: Vec<card_model::AffectZone>| CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![AbilityDef::Triggered {
                when: Trigger::ChangesZone {
                    from: vec![card_model::AffectZone::Battlefield],
                    to,
                    what: ObjFilter::Matching(Selector {
                        types: vec![CardType::Creature],
                        ..Selector::default()
                    }),
                    one_or_more,
                },
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                once_each_turn: false,
            }],
            ..CardDef::default()
        };
        let t = text(&zone_trigger(true, vec![card_model::AffectZone::Graveyard]));
        assert!(t.contains("whenever one or more creatures die,"), "{t}");
        let t = text(&zone_trigger(true, vec![]));
        assert!(
            t.contains("whenever one or more creatures leave the battlefield,"),
            "{t}"
        );
        let t = text(&zone_trigger(false, vec![card_model::AffectZone::Exile]));
        assert!(
            !t.contains("one or more")
                && t.contains("whenever a creature is exiled from the battlefield,"),
            "{t}"
        );
        let together = "Whenever Test Guide, Forest Keeper and/or one or more other creatures enter, draw a card.";
        for grouped in [false, true] {
            let entering = zone_trigger(grouped, vec![card_model::AffectZone::Battlefield]);
            assert_eq!(
                oracle_words_missing(together, &entering).contains(&"says one or more"),
                !grouped
            );
        }
        let counter_event =
            "Whenever one or more charge counters are put on the Enterprising Flyer, draw a card.";
        assert!(
            !oracle_words_missing(counter_event, &CardDef::default()).contains(&"says one or more")
        );
        assert!(
            oracle_words_missing(
                "Whenever one or more lands enter, draw a card.",
                &CardDef::default()
            )
            .contains(&"says one or more")
        );
        let filtered = "Whenever one or more noncreature, nonland permanents enter, draw a card.";
        assert!(oracle_words_missing(filtered, &CardDef::default()).contains(&"says one or more"));
        let mut entering = zone_trigger(true, vec![card_model::AffectZone::Battlefield]);
        if let AbilityDef::Triggered {
            when: Trigger::ChangesZone { from, .. },
            ..
        } = &mut entering.abilities[0]
        {
            from.clear();
        }
        let t = text(&entering);
        assert!(t.contains("whenever one or more creatures enter,"), "{t}");
        assert!(!oracle_words_missing(filtered, &entering).contains(&"says one or more"));
        let missing = oracle_words_missing("Whenever a creature dies, draw a card.", &entering);
        assert!(missing.contains(&"says one or more"), "{missing:?}");
        // D-111 (`trigger_zone_missing`): a trigger condition is written "When …, " /
        // "Whenever …, ", an intervening "if you cast it" after its comma; "when you cast this
        // spell" says "cast" in the condition.
        let triggered = |when: Trigger| CardDef {
            name: "Test".into(),
            card_types: vec![CardType::Creature],
            abilities: vec![AbilityDef::Triggered {
                when,
                intervening_if: None,
                body: Body::Effect(Mode {
                    targets: vec![],
                    effect: draw.clone(),
                    groups: vec![],
                }),
                once_each_turn: false,
            }],
            ..CardDef::default()
        };
        let t = text(&triggered(Trigger::Enters(ObjFilter::ThisMatching(
            Selector {
                cast: Some(card_model::CastTest {
                    first_spell: false,
                    first_from: None,
                    artifact_mana: false,
                    first_treasure: false,
                    first_exile: false,
                    by: Who::You,
                    from: Some(card_model::AffectZone::Hand),
                    any_owner: false,
                    caster_zone: false,
                    card_only: false,
                    negated: false,
                }),
                ..Selector::default()
            },
        ))));
        assert!(
            t.starts_with("when this creature enters, if you cast it from your hand, "),
            "{t}"
        );
        let t = text(&triggered(Trigger::CastThis));
        assert!(t.starts_with("when you cast this spell, "), "{t}");
    }
}
