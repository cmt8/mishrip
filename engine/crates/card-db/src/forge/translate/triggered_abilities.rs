//! Translate one triggered ability and its actions using the event's
//! operand bindings.

mod action;
mod assembly;
mod attachments;
mod attacks;
mod cards;
mod copies;
mod counters;
mod damage;
mod departures;
mod dispatch;
mod limits;
mod pattern;
mod special;

use super::{Rd, Record, Tx};
use card_model::{AbilityDef, Body, Condition, PlayerRef, Trigger};
use core::ops::ControlFlow::{Break, Continue};

type TriggerRows<'a> = Vec<(usize, &'a str, AbilityDef)>;

/// Facts about the event needed to interpret the trigger's conditions.
struct EventScope {
    event: Option<Trigger>,
    more_lands: bool,
    defending: bool,
    your_main: bool,
}

/// An unreadable event or condition is kept until the body has also
/// reported its blockers. An absent intervening condition is valid.
struct TriggerPattern<'a> {
    before: usize,
    event: Option<Trigger>,
    cond: Option<Option<Condition>>,
    decider: Option<&'a str>,
    secondary: bool,
    entry_source: bool,
    infinity: bool,
    graveyard_source: bool,
    discard_return: bool,
}

struct TriggerLimits<'a> {
    exec: &'a str,
    once_each_turn: bool,
    action_limit: Option<&'a str>,
    entry_payment: Option<&'a Record>,
    entry_others: Option<&'a Record>,
    sacrifice_if: Option<Condition>,
}

struct TriggerAction<'a> {
    body: Option<Body>,
    decider: Option<Option<PlayerRef>>,
    granted_before: usize,
    instruction: Option<&'a Record>,
    draw_cost: bool,
}

impl<'a> Tx<'a> {
    pub(super) fn trigger(&mut self, line: usize, rec: &'a Record, out: &mut TriggerRows<'a>) {
        let command = match self.special_trigger(line, rec, out) {
            Break(()) => return,
            Continue(command) => command,
        };
        let before = self.blockers.len();
        let rd = Rd::new(rec, format!("trig {}", rec.get("Mode").unwrap_or("?")));
        let Some(mut pattern) = self.trigger_pattern(&rd, command, before) else {
            return;
        };
        let Some(limits) = self.trigger_limits(&rd, &mut pattern, out) else {
            return;
        };
        let action = self.trigger_action(rec, &pattern, &limits);
        self.finish_trigger(line, rec, out, pattern, limits, action);
    }
}
