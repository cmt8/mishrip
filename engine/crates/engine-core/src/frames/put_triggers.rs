//! Putting triggered abilities on the stack (CR 603.3 (2026-11-06)).
//!
//! CR 603.3b: each player, in APNAP order, puts the triggered abilities they control on the
//! stack in any order they choose (an `OrderTriggers` decision when they have two or more).
//! Abilities triggered by other abilities triggering go through a second APNAP pass
//! after all ordinary abilities have gone on the stack. Each ability goes through the
//! announce/modes/targets steps (603.3c–d) as a `CastFrame`.

use super::{CastFrame, Flow, Frame, Input};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::chars;
use crate::state::GameState;
use crate::triggers::{PendingTrigger, TriggerLink};
use alloc::vec;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, Body, CardType, CombatRelation, Effect, Mode, ObjFilter, ObjRef, Selector,
    TargetFilter, TargetingSource, Trigger, Who,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutTriggersFrame {
    pub started: bool,
    pub order: Vec<PlayerId>,
    pub next_player: usize,
    /// Triggers taken from the queue, not yet ordered.
    pub holding: Vec<PendingTrigger>,
    /// CR 603.3b. Captured at the same time, ordered separately.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deferred: Vec<PendingTrigger>,
    /// The triggers the current player is ordering, in option order.
    pub asking: Vec<PendingTrigger>,
    /// Ordered triggers left to put on the stack (front = next).
    pub ready: Vec<PendingTrigger>,
}

/// CR 603.3d, 733.4. A mandatory, single target on announcement.
/// No modal alternative, intervening condition or once-per-turn cap.
fn retaliation(ability: &AbilityDef) -> Option<&str> {
    let AbilityDef::Triggered {
        when:
            Trigger::PermanentTargeted {
                what: ObjFilter::Matching(watch),
                by: Who::Opponent,
                source: TargetingSource::SpellOrAbility,
            },
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::Destroy {
                        what: ObjRef::Target(0),
                    },
            }),
    } = ability
    else {
        return None;
    };
    let [TargetFilter::Permanent(choices)] = targets.as_slice() else {
        return None;
    };
    let [subtype] = watch.subtypes.as_slice() else {
        return None;
    };
    (groups.is_empty()
        && choices.as_slice()
            == [Selector {
                not_types: vec![CardType::Land],
                combat_relation: Some(CombatRelation::ControlledByTriggeringPlayer),
                ..Selector::default()
            }]
        && *watch
            == Selector {
                controller: Who::You,
                subtypes: vec![subtype.clone()],
                ..Selector::default()
            })
    .then_some(subtype.as_str())
}

/// A target must exist (otherwise the trigger is removed). A single
/// legal escape makes it an ordinary target decision. Substitute the
/// known opposing controller for the event-player binding before the
/// stack object exists. Use real targeting restrictions for the source.
fn every_target_triggers(
    st: &GameState,
    source: ObjectId,
    controller: PlayerId,
    opponent: PlayerId,
    subtype: &str,
) -> bool {
    let filter = TargetFilter::Permanent(vec![Selector {
        not_types: vec![CardType::Land],
        ..Selector::default()
    }]);
    let mut any = false;
    for &id in &st.zones.battlefield {
        let c = chars(st, id);
        if c.controller == opponent
            && crate::targeting::is_legal(
                st,
                &filter,
                crate::stack::Target::Object(id),
                controller,
                None,
                Some(source),
            )
        {
            if !c.has_subtype(subtype) {
                return false;
            }
            any = true;
        }
    }
    any
}

/// CR 104.4b. The same two live sources will repeatedly trigger each
/// other before priority. No resolution can change the board between
/// announcements. This proof has no history or stack-depth heuristic.
fn forced_target_loop(st: &GameState, t: &PendingTrigger) -> bool {
    let Some(by) = t.facts.player else {
        return false;
    };
    if by == t.controller
        || !st.in_game(by)
        || !st.in_game(t.controller)
        || !st
            .objects
            .get(&t.source)
            .is_some_and(|obj| obj.zone == crate::zones::Zone::Battlefield)
    {
        return false;
    }
    let Some(watch) = retaliation(st.catalog.ability(t.ability)) else {
        return false;
    };
    let current = chars(st, t.source);
    if current.controller != t.controller || !current.abilities.contains(&t.ability) {
        return false;
    }
    st.zones.battlefield.iter().any(|&id| {
        let c = chars(st, id);
        c.controller == by
            && c.abilities.iter().any(|&a| {
                retaliation(st.catalog.ability(a)).is_some_and(|reply| {
                    every_target_triggers(st, t.source, t.controller, by, reply)
                        && every_target_triggers(st, id, by, t.controller, watch)
                })
            })
    })
}

impl PutTriggersFrame {
    pub(crate) fn new() -> Self {
        PutTriggersFrame {
            started: false,
            order: Vec::new(),
            next_player: 0,
            holding: Vec::new(),
            deferred: Vec::new(),
            asking: Vec::new(),
            ready: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if !self.started {
            self.started = true;
            (self.deferred, self.holding) = core::mem::take(&mut st.pending_triggers)
                .into_iter()
                .partition(|t| matches!(t.facts.trigger_link, Some(TriggerLink::Listener(_))));
            self.order = st.apnap_order();
        }
        if let Some(inp) = input {
            // First listed is put on the stack first (so it resolves last).
            let asking = core::mem::take(&mut self.asking);
            for &i in inp.order() {
                self.ready.push(asking[i].clone());
            }
            self.next_player += 1;
        }
        // Finish a player's announcements before the next player
        // orders their triggers, so earlier choices are visible.
        while self.ready.is_empty()
            && let Some(&p) = self.order.get(self.next_player)
        {
            let mine: Vec<PendingTrigger> = self
                .holding
                .iter()
                .filter(|t| t.controller == p)
                .cloned()
                .collect();
            self.holding.retain(|t| t.controller != p);
            if mine.len() >= 2 {
                let options = mine
                    .iter()
                    .map(|t| {
                        if t.ability == card_model::AbilityId::SPEED_TRIGGER {
                            OptionDesc::SpeedTrigger
                        } else if t.ability.card == card_model::CardDefId::INITIATIVE {
                            OptionDesc::InitiativeTrigger {
                                player: t.facts.player.unwrap_or(t.controller),
                                transfer: t.ability == card_model::AbilityId::INITIATIVE_TRANSFER,
                            }
                        } else if t.source == crate::ids::ObjectId::NO_SOURCE {
                            OptionDesc::MonarchTrigger {
                                creature: t.subject,
                            }
                        } else {
                            OptionDesc::Trigger {
                                source: t.source,
                                ability: t.ability,
                                attackers: crate::view::declared_attackers(
                                    st,
                                    t.ability,
                                    &t.remembered,
                                ),
                                observed: match t.facts.trigger_link {
                                    Some(TriggerLink::Listener(_)) => t.subject,
                                    _ => None,
                                },
                            }
                        }
                    })
                    .collect();
                self.asking = mine;
                return Flow::ask(
                    Frame::PutTriggers(self),
                    p,
                    ChoiceKind::OrderTriggers,
                    Primitive::Order,
                    options,
                );
            }
            self.ready.extend(mine);
            self.next_player += 1;
        }
        // Triggers controlled by players who left the game aren't put on the stack (800.4d).
        if self.ready.is_empty() {
            if self.deferred.is_empty() {
                // D-2137. A mandatory trigger ordered before an
                // unrelated one can already have produced its reply.
                // All targets and ordering for this batch are now set.
                if st
                    .pending_triggers
                    .iter()
                    .any(|t| forced_target_loop(st, t))
                {
                    crate::sba::finish(st, None);
                }
                return Flow::done();
            }
            self.next_player = 0;
            self.holding = core::mem::take(&mut self.deferred);
            for t in &mut self.holding {
                if let Some(TriggerLink::Listener(key)) = t.facts.trigger_link {
                    // CR 603.3d. An ability missing required targets
                    // may have been removed before this second pass.
                    t.subject = st
                        .stack
                        .iter()
                        .find(|so| so.facts.trigger_link == Some(TriggerLink::Original(key)))
                        .map(|so| so.id);
                }
            }
            return Flow::Continue(vec![Frame::PutTriggers(self)]);
        }
        let t = self.ready.remove(0);
        // D-2137. Finish the other APNAP announcements first. If
        // this trigger went on earlier, its reply will be next round.
        if self.ready.is_empty()
            && self.holding.is_empty()
            && self.deferred.is_empty()
            && forced_target_loop(st, &t)
        {
            crate::sba::finish(st, None);
            return Flow::done();
        }
        Flow::Continue(vec![
            Frame::PutTriggers(self),
            Frame::cast(CastFrame::trigger(t)),
        ])
    }
}
