//! CR 303.4, 508.4, 614.12. Entry counters, attackers, tokens and Aura hosts.

use super::*;

impl ApplyFrame {
    /// CR 508.4: put the permanents that entered attacking into combat, asking their
    /// controller what each attacks when there is more than one choice.
    pub(super) fn enter_combat(&mut self, st: &mut GameState) -> Option<Flow> {
        while let Some(&id) = self.attackers.first() {
            let mut options = defender_options(st, id);
            if let Some((_, allowed)) = self.defenders.iter().find(|(o, _)| *o == id) {
                options.retain(|o| match *o {
                    OptionDesc::Attack { defender, .. } => allowed.contains(&defender),
                    OptionDesc::AttackBattle { battle, .. } => {
                        !self.players_only.contains(&id)
                            && !self.no_battles.contains(&id)
                            && st
                                .object(battle)
                                .protector
                                .is_some_and(|p| allowed.contains(&p))
                    }
                    OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
                        !self.players_only.contains(&id)
                            && allowed.contains(&controller_of(st, planeswalker))
                    }
                    _ => false,
                });
            }
            match options.as_slice() {
                [] => {
                    self.attackers.remove(0);
                }
                [only] => {
                    let only = only.clone();
                    self.attackers.remove(0);
                    place_attacker(st, &only);
                }
                _ => {
                    self.choosing_defender = true;
                    let player = controller_of(st, id);
                    return Some(Flow::ask_one(
                        self.suspend(),
                        player,
                        ChoiceKind::ChooseDefender { attacker: id },
                        options,
                    ));
                }
            }
        }
        None
    }

    // D-1869. Roll before adding counters, leaving the uncommitted
    // entry at the front of this batch. Both roll replacements and
    // counter replacements can require independent choices.
    pub(super) fn entry_roll(&mut self, st: &mut GameState, key: RepKey) -> Option<Flow> {
        use alloc::boxed::Box;
        use card_model::{AbilityDef, Amount, DiceRoll, Effect, ReplaceWith, Replaces};
        let RepKey::Static {
            source, ability, ..
        } = key
        else {
            return None;
        };
        let AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithRolledCounters { kind, sides },
        } = st.catalog.ability(ability)
        else {
            return None;
        };
        let (kind, sides) = (*kind, *sides);
        let p = &mut self.queue[0];
        let player = crate::replacement::entering_controller(st, &p.event)?;
        let count = p.event.entering_spell(st).map_or(0, |spell| spell.x);
        p.applied.push(key);
        st.emit(Event::Replaced { source });
        if count == 0 {
            return Some(Flow::then(self.suspend()));
        }
        let roll = DiceRoll {
            highest_only: false,
            each_with_doubles: false,
            count: 0,
            tally: Some(Box::new(Amount::Fixed(count))),
            sides,
            modifier: Amount::Fixed(0),
            subtract: false,
            difference: false,
            choose: false,
            rows: Vec::new(),
            otherwise: None,
            then: None,
        };
        let mut action = crate::frames::resolve::ResolveFrame::without_stack(
            player,
            source,
            ability.card,
            Effect::RollDice(Box::new(roll)),
            None,
        );
        action.work.insert(
            0,
            crate::frames::resolve::Work::EntryCounters { kind, total: 0 },
        );
        Some(Flow::Continue(vec![
            self.suspend(),
            Frame::Resolve(Box::new(action)),
        ]))
    }
}

/// CR 508.4: what a creature that has just entered the battlefield attacking may attack —
/// each opponent still in the game (CR 802.2: all of them are defending players; 508.4a),
/// then the planeswalkers they control (as for a declared attacker), judged as it is put
/// into combat. Nothing outside the combat phase (CR 506.2: only then is there an attacking
/// player), if it is gone, if it is not a creature (CR 506.3a), or if it isn't under the
/// attacking player's control (CR 506.3b): it enters, but is never an attacking creature.
pub(super) fn defender_options(st: &GameState, id: ObjectId) -> Vec<OptionDesc> {
    let on_battlefield = st
        .objects
        .get(&id)
        .is_some_and(|o| o.zone == Zone::Battlefield);
    let ap = st.turn.active;
    // The combat phase: its state exists from the declaration of attackers to the end of
    // combat; before the declaration, in the beginning of combat step, there is none yet.
    let in_combat_phase = st.combat.is_some() || st.turn.step == Step::BeginningOfCombat;
    if !in_combat_phase
        || !on_battlefield
        || !chars(st, id).is(card_model::CardType::Creature)
        || chars(st, id).is(card_model::CardType::Battle)
        || controller_of(st, id) != ap
    {
        return Vec::new();
    }
    crate::frames::combat::attack_options(st, ap, id)
}

/// CR 508.4: the creature attacks what `answer` says. It "attacks" without ever having
/// "attacked": no attack trigger is looked at (CR 508.4), and no requirement or restriction
/// of declaring attackers applies (508.4c).
pub(super) fn place_attacker(st: &mut GameState, answer: &OptionDesc) {
    let (attacker, defender, planeswalker, battle) =
        crate::frames::combat::chosen_destination(st, answer);
    execute(
        st,
        GameAction::EnterCombat {
            attacker,
            defender,
            planeswalker,
            battle,
        },
    );
}

/// One `TokenEnters` event for each token a fully modified `CreateTokens` event creates,
/// kind by kind, in order (CR 111.2: each token enters the battlefield).
pub(super) fn token_entries(ev: &Proposed) -> Vec<Proposed> {
    let Proposed::CreateTokens {
        controller,
        copy,
        token: first,
        token_pt,
        initial_counters,
        attach_to,
        tapped,
        attacking,
        blocking,
        ..
    } = ev
    else {
        return Vec::new();
    };
    let controller = *controller;
    crate::replacement::token_kinds(ev)
        .into_iter()
        .enumerate()
        .flat_map(|(k, (token, count))| {
            // The first kind are the copies, if the event makes copies (CR 707.2).
            let mut copy = copy.clone();
            if k != 0
                && let Some(c) = &mut copy
            {
                c.values = None;
            }
            // A runaway doubling can't make more objects than a game can hold; the harness
            // abandons such a game long before this (D-073).
            (0..count.min(MAX_TOKENS_AT_ONCE)).map(move |i| {
                let mut copy = copy.clone();
                if let Some(m) = copy.as_mut().and_then(|c| c.per_opponent.as_mut()) {
                    // Each assigned token attacks its own opponent or
                    // their walker. Fixed additions inherit the batch's
                    // choices without being tied to one particular copy.
                    let n = m.opponents.len() as u32;
                    if n > 0 && i / n < m.assigned[k] {
                        m.opponents = alloc::vec![m.opponents[(i % n) as usize]];
                    }
                    m.assigned.clear();
                }
                Proposed::TokenEnters {
                    creator: None,
                    prepared: false,
                    token,
                    token_pt: token_pt.filter(|_| k == 0 && token == *first),
                    controller,
                    tapped: *tapped || copy.as_ref().is_some_and(|c| c.tapped),
                    attacking: *attacking || copy.as_ref().is_some_and(|c| c.attacking),
                    blocking: *blocking,
                    counters: initial_counters.clone(),
                    copy,
                    attach_to: *attach_to,
                    entering: None,
                }
            })
        })
        .collect()
}

pub(super) fn set_host(ev: &mut Proposed, host: Target) {
    match ev {
        Proposed::Move { attach_to, .. } | Proposed::TokenEnters { attach_to, .. } => {
            *attach_to = Some(host)
        }
        _ => {}
    }
}

/// CR 303.4g: an Aura with nothing to enchant stays in its zone — from the stack, it goes
/// to its owner's graveyard; a token isn't created.
pub(super) fn no_host(st: &GameState, ev: Proposed) -> Option<Proposed> {
    match ev {
        Proposed::Move { object, .. }
            if st
                .objects
                .get(&object)
                .is_some_and(|o| o.zone == Zone::Stack) =>
        {
            Some(Proposed::moving(object, Zone::Graveyard, MoveCause::Rule))
        }
        _ => None,
    }
}
