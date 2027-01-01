//! CR 111.2, 614.12. Resolve token entries and apply choices to incoming permanents.

use super::*;

/// CR 614.12a. Shared across all the card and token arrivals in this batch.
pub(super) struct Arrivals<'a> {
    pub(super) entries: EntryDecisions<'a>,
    copy_restores: &'a mut BTreeMap<u32, Option<alloc::boxed::Box<crate::copy::Copiable>>>,
    pub(super) entered_attacking: &'a mut Vec<(ObjectId, Vec<PlayerId>, DefenderLimit)>,
    pub(super) entering_blockers: Vec<(ObjectId, ObjectId)>,
    pub(super) prepare: Vec<ObjectId>,
    // CR 107.3m. Carry X just across this batch, indexed by the
    // new permanent. It is not a characteristic of the permanent.
    pub(super) entry_choices: BTreeMap<ObjectId, crate::triggers::EntryChoices>,
    // CR 704.5k (2026-11-06): every world entering together, including token
    // copies, has had the supertype for the same amount of time (D-127).
    first_world: Option<crate::ids::Timestamp>,
    pub(super) copy_triggers: Vec<(ObjectId, &'a CopyOrigin)>,
}

impl<'a> Arrivals<'a> {
    pub(super) fn new(
        entries: EntryDecisions<'a>,
        copy_restores: &'a mut BTreeMap<u32, Option<alloc::boxed::Box<crate::copy::Copiable>>>,
        entered_attacking: &'a mut Vec<(ObjectId, Vec<PlayerId>, DefenderLimit)>,
    ) -> Self {
        Self {
            entries,
            copy_restores,
            entered_attacking,
            entering_blockers: Vec::new(),
            prepare: Vec::new(),
            entry_choices: BTreeMap::new(),
            first_world: None,
            copy_triggers: Vec::new(),
        }
    }

    pub(super) fn choose_attachment(&self, st: &mut GameState, i: usize, new: ObjectId) {
        if let Some(&(_, player, choice)) =
            self.entries.attachments.iter().find(|c| c.0 as usize == i)
        {
            execute(
                st,
                GameAction::ChooseLinked {
                    source: new,
                    player,
                    choice,
                },
            );
        }
    }

    pub(super) fn apply_choices(&mut self, st: &mut GameState, i: usize, new: ObjectId) {
        for link in self
            .entries
            .copy_origins
            .iter()
            .filter(|link| link.place as usize == i)
        {
            self.copy_triggers.push((new, link));
        }
        if let Some(prior) = self.copy_restores.remove(&(i as u32)) {
            execute(st, GameAction::CopyUntilCleanup { object: new, prior });
        }
        for lifetime in self
            .entries
            .timed_entry_copies
            .iter()
            .filter(|entry| entry.place as usize == i)
        {
            execute(
                st,
                GameAction::RegisterEntryCopy {
                    object: new,
                    prior: lifetime.prior.clone(),
                    until_turned_down: lifetime.until_turned_down,
                },
            );
        }
        if let Some(since) = st.object(new).world_since {
            if let Some(first) = self.first_world {
                execute(
                    st,
                    GameAction::WorldEnteredTogether {
                        object: new,
                        since: first,
                    },
                );
            } else {
                self.first_world = Some(since);
            }
        }
        // CR 614.12a, 607.2d: the choice made as it entered is the new permanent's.
        if let Some(&(_, player)) = self.entries.protectors.iter().find(|c| c.0 as usize == i) {
            execute(
                st,
                GameAction::SetProtector {
                    battle: new,
                    player,
                },
            );
        }
        for &(_, player, chosen) in self.entries.chosen.iter().filter(|c| c.0 as usize == i) {
            execute(
                st,
                GameAction::SetChosen {
                    object: new,
                    player,
                    chosen,
                },
            );
        }
    }

    pub(super) fn create_token(&mut self, st: &mut GameState, i: usize, event: Proposed) {
        let Proposed::TokenEnters {
            creator,
            prepared,
            token_pt,
            entering,
            token,
            controller,
            tapped,
            attacking,
            blocking,
            counters,
            copy,
            attach_to,
        } = event
        else {
            unreachable!("dispatched by perform")
        };
        // CR 800.4b: no tokens for a player who has left the game.
        let creator = creator.unwrap_or(controller);
        if st.in_game(controller)
            && st.in_game(creator)
            && let crate::actions::ActionResult::Moved(new) = execute(
                st,
                GameAction::CreateToken {
                    creator,
                    token_pt,
                    entering,
                    token,
                    controller,
                    tapped,
                    counters,
                    copy: copy
                        .as_ref()
                        .and_then(|c| c.values.clone().map(alloc::boxed::Box::new)),
                },
            )
        {
            self.apply_choices(st, i, new);
            if prepared {
                self.prepare.push(new);
            }
            if let Some(attacker) = blocking {
                self.entering_blockers.push((new, attacker));
            }
            if attacking {
                let batch = copy.as_ref().and_then(|c| c.per_opponent.as_ref());
                let players = batch.map_or_else(Vec::new, |m| m.opponents.clone());
                self.entered_attacking.push((
                    new,
                    players,
                    if batch.is_some_and(|m| m.players_only) {
                        DefenderLimit::Players
                    } else {
                        DefenderLimit::Any
                    },
                ));
            }
            // What the instruction says about each token it made.
            if let Some(c) = &copy {
                crate::copy::token_extras(st, c, new);
            }
            // CR 303.4f, i: an Aura already has a legal host.
            // CR 701.3b: also try to attach an additional token,
            // but only if that object can be attached.
            if let Some(Target::Player(player)) = attach_to {
                execute(st, GameAction::AttachToPlayer { aura: new, player });
            } else if let Some(Target::Object(to)) = attach_to
                && st
                    .objects
                    .get(&to)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            {
                let c = chars(st, new);
                if crate::attach::kind(&c) == crate::attach::Kind::Aura
                    || crate::attach::may_equip(st, new, &c, to)
                {
                    self.choose_attachment(st, i, new);
                    execute(st, GameAction::Attach { aura: new, to });
                }
            }
        }
    }
}
