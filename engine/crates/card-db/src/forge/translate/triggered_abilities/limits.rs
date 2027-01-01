//! Activation limits, payment links and repeated lines of the same triggered ability.

use super::super::{Rd, TrigCtx, Tx};
use super::{TriggerLimits, TriggerPattern};
use card_model::{AbilityDef, Cmp, Condition, ObjFilter, Trigger, Who};

impl<'a> Tx<'a> {
    pub(super) fn trigger_limits(
        &mut self,
        rd: &Rd<'a>,
        pattern: &mut TriggerPattern<'a>,
        out: &mut [(usize, &'a str, AbilityDef)],
    ) -> Option<TriggerLimits<'a>> {
        let event = &pattern.event;
        let mut cond = pattern.cond.take();
        let decider = pattern.decider;
        let optional = decider.is_some();
        let secondary = pattern.secondary;
        // D-112: "This ability triggers only once each turn" (Forge's `ActivationLimit$`,
        // the times the trigger has run this turn, `Trigger.limitByActivations`).
        let once_each_turn = match rd.get("ActivationLimit") {
            None => false,
            Some("1") => true,
            Some(n) => {
                self.block(format!("trig:ActivationLimit {n}"));
                false
            }
        };
        if once_each_turn
            && (self.in_effect || self.in_delayed || (self.granting > 0 && !self.permanent()))
        {
            // D-492. Layer six records distinct permanent donors.
            // Temporary grants and delayed effects need separate identities.
            self.block("trig:ActivationLimit on a given ability");
        }
        // CR 603.2h. The choice, not the occurrence of this
        // trigger, is limited. Verify the single action below.
        let action_limit = rd.get("ResolvedLimit");
        // D-2123. The price already supplies the optional action.
        let priced_action = decider.is_none()
            && matches!(event, Some(Trigger::Cast { copies: false, .. }))
            && rd.rec.get("Execute").is_some_and(|exec| {
                self.records.iter().any(|(n, r)| {
                    n == exec
                        && r.head() == Some(("AB", "Token"))
                        && r.get("Cost") == Some("PayLife<X>")
                })
            });
        if action_limit.is_some()
            && (action_limit != Some("1")
                || once_each_turn
                || secondary
                || self.granting > 0
                || self.in_effect
                || self.in_delayed
                || (decider != Some("You") && !priced_action)
                || cond != Some(None)
                || !self.oracle_says("do this only once each turn"))
        {
            self.block("trig:ResolvedLimit requires one optional action per turn");
            return None;
        }
        if once_each_turn && secondary {
            self.block("trig:ActivationLimit on a second trigger line");
        }
        if secondary
            && matches!(
                event,
                Some(
                    Trigger::CountersPlaced { .. }
                        | Trigger::PlayerCountersAdded { .. }
                        | Trigger::YouPutCounters { .. }
                )
            )
        {
            // A second counter event could refer to a different kind in
            // the same batch. An object and an amount don't identify it.
            self.block("trig:Secondary on a counter placement");
        }
        // "When this enters, if you cast it" is said with the event (D-111): with an
        // intervening "if" of its own besides, the text would say two.
        if let (Some(ev), Some(Some(_))) = (event, &cond)
            && ev.events().iter().any(|t| {
                matches!(t, Trigger::Enters(ObjFilter::ThisMatching(s))
                    if s.cast.is_some() || s.token.is_some())
            })
        {
            self.block("trig:if it was cast and another condition");
        }
        let exec = rd.get("Execute").unwrap_or("");
        // D-291. Older scripts put the check on either the event or
        // its first instruction. The Oracle clause fixes timing.
        let (yes, no) = (rd.get("ManaSpent"), rd.get("ManaNotSpent"));
        let first = self
            .records
            .iter()
            .find(|(name, _)| name == exec)
            .map(|(_, r)| r);
        let (link_yes, link_no) = (
            first.and_then(|r| r.get("ConditionManaSpent")),
            first.and_then(|r| r.get("ConditionManaNotSpent")),
        );
        let linked = link_yes.is_some() || link_no.is_some();
        let mut sacrifice_if = None;
        let mut entry_payment = None;
        let mut entry_others = None;

        // D-387. Forge counts the entrant in the initial test
        // and explicitly excludes it in the resolving test.
        // Only matching filters and adjacent bounds say the
        // same thing at both times (CR 603.4, 608.2a).
        if let Some(Trigger::Enters(ObjFilter::Matching(entrant))) = event
            && rd.rec.get("NoResolvingCheck") == Some("True")
            && let Some(root) = first
            && let Some(filter) = root
                .get("ConditionPresent")
                .and_then(|v| v.strip_suffix("+!TriggeredCard"))
        {
            rd.get("NoResolvingCheck");
            let count = root.get("ConditionCompare").and_then(|v| self.compare(v));
            let Some((Cmp::AtLeast, n @ 1..)) = count else {
                self.block("trig:other entrants need a positive minimum");
                return None;
            };
            if secondary
                || self.in_effect
                || self.granting != 0
                || !matches!(root.head(), Some(("DB", _)))
                || root.get("SubAbility").is_some()
                || root.get("ConditionCheckSVar").is_some()
                || root.get("Condition").is_some()
                || rd.rec.get("ValidCard") != Some(filter)
                || rd.rec.get("IsPresent") != Some(filter)
                || entrant.controller != Who::You
                || entrant.other
                || !entrant.simple_branch()
                || !matches!(&cond, Some(Some(Condition::Control {what, at_least}))
                    if what == entrant && n.checked_add(1) == Some(*at_least))
            {
                self.block("trig:inconsistent count of other entrants");
                return None;
            }
            cond = Some(Some(Condition::ControlExceptEntering {
                what: entrant.clone(),
                at_least: n,
            }));
            entry_others = Some(root);
        }
        if yes.is_some() || no.is_some() || linked {
            let oracle = self.face.oracle.as_deref().unwrap_or("");
            if !matches!(event, Some(Trigger::Enters(ObjFilter::This)))
                || cond != Some(None)
                || optional
                || secondary
                || self.granting > 0
                || (linked && (yes.is_some() || no.is_some()))
                || !first.is_some_and(|r| {
                    matches!(r.head(), Some(("DB", _))) && r.get("SubAbility").is_none()
                })
            {
                self.block("trig:mana spent context");
                return None;
            }
            let test = self.payment_test(yes.or(link_yes), no.or(link_no))?;
            if linked {
                entry_payment = first
            }
            let symbols = yes
                .or(link_yes)
                .or(no)
                .or(link_no)
                .unwrap()
                .split_whitespace()
                .map(|word| format!("{{{word}}}"))
                .collect::<String>();
            let source = &self.face.name;
            if yes.or(link_yes).is_some()
                && oracle.contains(&format!(
                    "When {source} enters, if {symbols} was spent to cast it,"
                ))
            {
                cond = Some(Some(test));
            } else if no.or(link_no).is_some()
                && oracle.contains(&format!(
                    "When {source} enters, sacrifice it unless {symbols} was spent to cast it."
                ))
            {
                sacrifice_if = Some(test);
            } else {
                self.block("trig:mana spent Oracle timing");
                return None;
            }
        }
        rd.finish(&mut self.blockers);
        if secondary
            && let Some(event) = event
            && ((self.it_is_you.contains(exec) && !TrigCtx::of(event).it_is_this)
                || (self.player_is_you.contains(exec) && !TrigCtx::of(event).player_is_you))
        {
            self.block("trig:Secondary about another object");
            return None;
        }
        if secondary
            && let Some(event) = event
            && let Some((_, _, AbilityDef::Triggered { when, .. })) =
                out.iter_mut().find(|(_, e, _)| *e == exec)
        {
            let first = std::mem::replace(when, Trigger::Any(Vec::new()));
            *when = match first {
                Trigger::Any(mut v) => {
                    v.push(event.clone());
                    Trigger::Any(v)
                }
                one => Trigger::Any(vec![one, event.clone()]),
            };
            return None;
        }
        pattern.cond = cond;
        Some(TriggerLimits {
            exec,
            once_each_turn,
            action_limit,
            entry_payment,
            entry_others,
            sacrifice_if,
        })
    }
}
