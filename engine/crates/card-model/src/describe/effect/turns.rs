//! Additional phases and turns.

use super::super::{player, quantity, verb};
use crate::{AddedPhase, Amount, ExtraTurnRule, Mode, PhaseBoundary, PlayerRef};
use alloc::format;
use alloc::string::String;

pub(super) fn extra_phases(
    phase: &AddedPhase,
    after: &PhaseBoundary,
    count: &Amount,
    followed_by_main: &bool,
    untap_trigger: &Option<u16>,
) -> String {
    use crate::{AddedPhase, PhaseBoundary};
    let start = match after {
        PhaseBoundary::Main => "after this main phase",
        PhaseBoundary::SecondMain => "after the second main phase this turn",
        PhaseBoundary::Combat => "after this combat phase",
        PhaseBoundary::FirstCombat => {
            "if it's the first combat phase of the turn, after this phase"
        }
        PhaseBoundary::FirstEnd => "if it's the first end step of the turn, after this step",
        PhaseBoundary::CurrentBeginningStep => "after this step",
        PhaseBoundary::Upkeep => "after this upkeep step",
    };
    let (one, many) = match phase {
        AddedPhase::Beginning => ("additional beginning phase", "additional beginning phases"),
        AddedPhase::LandCombat | AddedPhase::Combat => {
            ("additional combat phase", "additional combat phases")
        }
        AddedPhase::Main => ("additional main phase", "additional main phases"),
        AddedPhase::Upkeep => ("additional upkeep step", "additional upkeep steps"),
        AddedPhase::End => ("additional end step", "additional end steps"),
    };
    let n = quantity(count, one, many);
    if *after == PhaseBoundary::CurrentBeginningStep {
        return format!("you get {n} {start}");
    }
    if *after == PhaseBoundary::Upkeep {
        return format!("that player gets {n} {start}");
    }
    let verb = if matches!(count, Amount::Fixed(1)) {
        "is"
    } else {
        "are"
    };
    let then = if *followed_by_main {
        " followed by an additional main phase"
    } else {
        ""
    };
    let delayed = match (untap_trigger, after) {
        _ if *phase == AddedPhase::LandCombat => {
            ". Only land creatures can attack during that combat phase"
        }
        (Some(_), PhaseBoundary::SecondMain) => {
            ". At the beginning of that combat, untap all creatures that attacked this turn"
        }
        (Some(_), _) => ". At the beginning of that combat, untap all creatures you control",
        _ => "",
    };
    format!("{start}, there {verb} {n}{then}{delayed}")
}

pub(super) fn extra_turns(
    mode: &Mode,
    who: &PlayerRef,
    count: &Amount,
    special: &Option<ExtraTurnRule>,
) -> String {
    let act = verb(&player(mode, *who), "take", "takes");
    let n = quantity(count, "extra turn", "extra turns");
    let rule = match special {
        None => "",
        Some(crate::ExtraTurnRule::SkipUntap(_)) => ". Skip the untap step of that turn",
        Some(crate::ExtraTurnRule::LoseAtEnd(_)) => {
            ". At the beginning of that turn's end step, you lose the game"
        }
    };
    format!("{act} {n} after this one{rule}")
}
