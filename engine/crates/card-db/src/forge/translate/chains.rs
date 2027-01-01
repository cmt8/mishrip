//! Follow sub-abilities in order and collect their effects and targets
//! into one mode.

mod assembly;
mod distribution;
mod links;
mod search;
mod sequences;
mod start;
mod targets;
mod walk;

use super::{Chain, ModeInput, ModeMatch, Record, Tx, combat_charm};
use card_model::{Amount, Cost, Mode, Selector};
use core::ops::ControlFlow::{Break, Continue};

/// A triggered AB carries one payment for the entire chain. A
/// reflexive instruction can instead own the cost internally.
enum ChainPayment {
    None,
    Pay(Cost),
    Draw(Amount),
    Tap(Vec<Selector>),
    TapSource,
}

impl ChainPayment {
    fn into_cost(self) -> Option<Cost> {
        match self {
            Self::Pay(cost) => Some(cost),
            _ => None,
        }
    }
}

struct PendingChain<'a, 'r> {
    kind: &'r str,
    next: Option<&'a Record>,
    payment: ChainPayment,
}

impl<'a> Tx<'a> {
    pub(super) fn continuation(rec: &Record) -> Option<&str> {
        if matches!(rec.head(), Some((_, "RollDice")))
            && (rec.get("ResultSVar").is_some()
                || rec.get("ChosenSVar").is_some()
                || rec.get("NoteDoubles") == Some("True")
                || rec.get("EvenOddResults") == Some("True"))
            || matches!(rec.head(), Some((_, "RemoveCounter")))
                && (rec.get("RememberAmount").is_some() || rec.get("RememberRemoved").is_some())
        {
            None
        } else {
            rec.get("SubAbility")
        }
    }

    pub(super) fn chain_mode(
        &mut self,
        first: &'a Record,
        triggered: bool,
        root: &str,
        priced_mode: bool,
    ) -> Option<Mode> {
        let input = ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        };
        if let Break(mode) = self.special_chain(input) {
            return mode;
        }
        let mut chain = Chain {
            combat_only: (!triggered && root == "DB" && self.in_spell && combat_charm(self.face))
                || !triggered
                    && matches!(root, "AB" | "SP")
                    && ((root == "AB"
                        && first.get("IsPresent") == Some("Card.Self+attacking")
                        && first.get("PresentCompare").is_none())
                        || matches!(
                            first.get("ActivationPhases"),
                            Some(
                                "BeginCombat->EndCombat"
                                    | "BeginCombat->Declare Attackers"
                                    | "Declare Attackers"
                                    | "Declare Blockers"
                                    | "EndCombat"
                            )
                        )),
            noted_at: self.delayed_noted.take(),
            ..Chain::default()
        };

        let PendingChain {
            kind,
            next,
            payment,
        } = match self.start_chain(input, &mut chain)? {
            Break(mode) => return Some(mode),
            Continue(pending) => pending,
        };
        self.read_chain(input, &mut chain, kind, next)?;
        self.link_chain(input, &mut chain)?;
        self.assemble_chain(first, chain, payment)
    }

    fn special_chain(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        self.linked_instructions(input)?;
        self.target_instructions(input)?;
        self.divided_instructions(input)?;
        self.search_instructions(input)
    }
}
