//! Recognize complete modes before attempting a generic effect chain.
//! Each recognizer checks the parameters and links of the whole mode.

mod bulk_moves;
mod choices;
mod combat;
mod control;
mod counters;
mod creation;
mod destruction;
mod drawing;
mod effects;
mod library;
mod modifiers;
mod moves;
mod piles;
mod players;
mod repetition;
mod reveal;
mod stack;
mod targets;

use super::{ModeInput, ModeMatch, Record, Tx};
use card_model::{
    AbilityDef, Amount, Body, CardDest, CardType, Cmp, Condition, CopyWhat, DelayWindow, Effect,
    Measure, Mode, ObjRef, PlayerRef, TargetFilter, Trigger, TriggerStep, Who,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn mode(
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
        if let Break(mode) = self.complete_mode(input) {
            return mode;
        }
        self.generic_mode(input)
    }

    // These whole-mode checks precede the API-specific forms.
    fn source_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode && !self.in_effect && !self.in_delayed && !self.memory && self.granting == 0
        {
            if root == "AB"
                && !triggered
                && first.head() == Some(("AB", "Animate"))
                && first.get("Planeswalker") == Some("True")
                && first.get("Duration") == Some("UntilYourNextTurn")
                && first.get("Triggers").is_some()
            {
                let mode = self.combat_damage_watch(first);
                if mode.is_none() {
                    self.block("Animate:unsupported loyalty damage watch");
                }
                return Break(mode);
            }
            if root == "SP"
                && self.in_spell
                && self.has_x_cost
                && !triggered
                && first.head() == Some(("SP", "Token"))
                && first.get("ValidTgts") == Some("Player")
                && first.get("TokenOwner") == Some("TargetedPlayer")
                && first.get("SubAbility").is_some_and(|next| {
                    self.records.iter().any(|(n, r)| {
                        n == next
                            && r.head() == Some(("DB", "Pump"))
                            && r.get("ValidTgts") == Some("Creature")
                    })
                })
            {
                let mode = self.tokens_then_shrink(first);
                if mode.is_none() {
                    self.block("Token:unsupported player count and creature penalty");
                }
                return Break(mode);
            }
            if root == "DB"
                && triggered
                && first.head() == Some(("DB", "Pump"))
                && first.get("ValidTgts") == Some("Opponent")
                && let Some(mode) = self.give_and_goad(first)
            {
                return Break(Some(mode));
            }
            if root == "DB"
                && triggered
                && first.head() == Some(("DB", "RepeatEach"))
                && first.get("RepeatPlayers") == Some("Player")
                && let Some(mode) = self.choose_survivors_before_destruction(first)
            {
                return Break(Some(mode));
            }
            if root == "SP"
                && self.in_spell
                && !triggered
                && first.head() == Some(("SP", "DamageAll"))
                && first.get("SubAbility").is_some_and(|next| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == next && r.head() == Some(("DB", "RepeatEach")))
                })
                && let Some(mode) = self.destroy_opposing_after_damage(first)
            {
                return Break(Some(mode));
            }
        }
        Continue(())
    }

    // Preserve precedence on both sides of each cross-instruction
    // check. Within a pass only the first instruction’s family can match.
    fn complete_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        self.source_mode(input)?;
        let api = input.first.head().map_or("", |(_, api)| api);
        match api {
            "ChangeZone" => self.initial_moves(input),
            "Shuffle" | "Play" => self.initial_bulk_moves(input),
            "Dig" => self.initial_library(input),
            "DigMultiple" | "DigUntil" | "Surveil" => self.initial_reveal(input),
            "Draw" | "Discard" => self.initial_drawing(input),
            "Effect" => self.initial_effects(input),
            "ChooseCard" => self.initial_choices(input),
            "ChoosePlayer" | "ChooseNumber" | "ChooseEvenOdd" | "ChooseDirection"
            | "AssignGroup" | "GenericChoice" => self.initial_players(input),
            "RepeatEach" | "Repeat" => self.initial_repetition(input),
            "GainControl" | "Sacrifice" | "ExchangeLife" => self.initial_control(input),
            "Destroy" => self.initial_destruction(input),
            "Token" | "CopyPermanent" | "Clone" => self.initial_creation(input),
            "Pump" => self.initial_modifiers(input),
            "PutCounter" | "MoveCounter" => self.initial_counters(input),
            "SetState" | "Tap" => self.initial_combat(input),
            "PeekAndReveal" => self.initial_piles(input),
            _ => Continue(()),
        }?;
        // Accepts an exact field set, even when the DB key is not first.
        self.cast_target_control_mode(input)?;

        match api {
            "ChangeZone" => self.linked_moves(input),
            "ChangeZoneAll" => self.linked_bulk_moves(input),
            "Dig" => self.linked_library(input),
            "DigUntil" => self.linked_reveal(input),
            "Draw" | "Discard" | "RevealHand" => self.linked_drawing(input),
            "Effect" | "ImmediateTrigger" => self.linked_effects(input),
            "ChooseType" => self.linked_choices(input),
            "ChoosePlayer" | "Vote" => self.linked_players(input),
            "RepeatEach" => self.linked_repetition(input),
            "Sacrifice" | "SacrificeAll" => self.linked_control(input),
            "Destroy" | "DestroyAll" => self.linked_destruction(input),
            "Token" => self.linked_creation(input),
            "Pump" | "DealDamage" => self.linked_modifiers(input),
            "Phases" | "Untap" | "UntapAll" | "Tap" => self.linked_combat(input),
            "Counter" | "CopySpellAbility" => self.linked_stack(input),
            "TwoPiles" => self.linked_piles(input),
            _ => Continue(()),
        }?;
        // These guards include a per-player offer and a battlefield limit
        // selected by fields independently of the first instruction.
        self.offers_and_limits(input)?;

        match api {
            "ChangeZone" => self.remaining_moves(input),
            "ChangeZoneAll" | "Play" => self.remaining_bulk_moves(input),
            "Dig" => self.remaining_library(input),
            "DigUntil" | "Mill" => self.remaining_reveal(input),
            "Draw" | "Discard" => self.remaining_drawing(input),
            "Effect" => self.remaining_effects(input),
            "ChooseCard" | "ChooseSource" => self.remaining_choices(input),
            "ChoosePlayer" | "ChooseNumber" | "GenericChoice" | "VillainousChoice" => {
                self.remaining_players(input)
            }
            "RepeatEach" | "Repeat" => self.remaining_repetition(input),
            "GainControl" => self.remaining_control(input),
            "Destroy" => self.remaining_destruction(input),
            "Token" | "CopyPermanent" => self.remaining_creation(input),
            "Pump" | "DealDamage" => self.remaining_modifiers(input),
            "PutCounter" => self.remaining_counters(input),
            "Animate" | "Goad" | "RemoveFromCombat" => self.remaining_combat(input),
            "Counter" | "ControlSpell" | "FlipCoin" => self.remaining_stack(input),
            "PeekAndReveal" | "TwoPiles" | "NameCard" | "RollDice" => self.remaining_piles(input),
            _ => Continue(()),
        }
    }

    fn generic_mode(&mut self, input: ModeInput<'a, '_>) -> Option<Mode> {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        let (local, writes) = self.local_memory(first);
        if writes && !local && !self.copy_memory_only(first) {
            self.block("remember:not forgotten when the chain ends");
        }
        // A delayed ability's objects are its "those cards" (CR 603.7c), forgotten as it
        // finishes resolving.
        let local = local || (self.delayed_noted.is_some() && !writes);
        let was = std::mem::replace(&mut self.memory, local);
        let mut mode = self.chain_mode(first, triggered, root, priced_mode);
        self.memory = was;
        // D-589. A delayed ability about exactly the card exiled
        // here is created only if the move succeeded (CR 603.7c).
        // Its own object check already enforces Forge's guard.
        if let Some(Mode {
            effect: Effect::Seq(steps),
            ..
        }) = &mut mode
            && let [Effect::Note(moved), guarded] = steps.as_mut_slice()
            && matches!(**moved, Effect::Exile { what: ObjRef::This })
            && let Effect::If {
                test:
                    Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                then,
            } = guarded
            && cards.is_empty()
            && matches!(
                **then,
                Effect::DelayedTrigger {
                    objects: Some(ObjRef::Noted),
                    one: true,
                    ..
                }
            )
            && self.local_exile_return(first)
        {
            *guarded = (**then).clone();
        }
        // D-2308. CR 109.5, 603.7e. The return identifies the delayed
        // trigger's controller. The exiled source may have been borrowed.
        if first.head() == Some(("AB","ChangeZone"))
            && !triggered && !self.in_effect && !self.in_delayed && self.granting==0
            && first.get("Origin")==Some("Battlefield")
            && first.get("Destination")==Some("Exile")
            && first.get("RememberChanged")==Some("True")
            && self.oracle_says("return it to the battlefield under your control at the beginning of the next end step")
            && !self.oracle_says("under its owner's control")
            && let Some(Mode {targets, groups, effect:Effect::Seq(steps)}) = &mode
            && groups.is_empty()
            && let [Effect::Note(away),Effect::DelayedTrigger {
                ability, objects: Some(ObjRef::Noted), one:true, window:DelayWindow::Next,
                player:None, amount:None, every_time:false,
            }] = steps.as_slice()
            && match (away.as_ref(), targets.as_slice()) {
                (Effect::Exile{what:ObjRef::This},[]) => true,
                (Effect::Exile{what:ObjRef::Target(0)}, [TargetFilter::Permanent(filters)]) =>
                    !filters.is_empty() && filters.iter().all(|s| s.owner == Who::You),
                _ => false,
            }
            && let Some(AbilityDef::Triggered {
                when:Trigger::BeginningOf {step: TriggerStep::EndStep, whose: Who::Any},
                intervening_if:None, once_each_turn:false,
                body: Body::Effect(Mode { targets, groups, effect:Effect::PutInto {
                    what: ObjRef::Noted, to: CardDest::Battlefield { tapped:false },
                    controller,counters,entering,transformed:false,shuffle:false,below:0,
                }}),
            })=self.granted.get_mut(usize::from(*ability))
            && targets.is_empty() && groups.is_empty()
            && controller.is_none() && counters.is_empty() && entering.is_empty()
        {
            *controller=Some(PlayerRef::You);
        }
        // CR 108.3, 110.2a. The owned permanent is necessarily
        // returned to this spell's controller on an immediate return.
        // Use the explicit wording only where the target proves it.
        if self.in_spell
            && self.oracle_says("return it to the battlefield under your control")
            && let Some(Mode {
                targets,
                groups,
                effect: Effect::Seq(steps),
                ..
            }) = &mut mode
            && groups.is_empty()
            && matches!(targets.as_slice(), [TargetFilter::Permanent(filters)]
                if !filters.is_empty() && filters.iter().all(|s| s.owner == Who::You))
            && let [
                Effect::Note(away),
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { .. },
                    controller,
                    ..
                },
                ..,
            ] = steps.as_mut_slice()
            && matches!(
                **away,
                Effect::Exile {
                    what: ObjRef::Target(0)
                }
            )
            && controller.is_none()
        {
            *controller = Some(PlayerRef::You);
        }
        // CR 608.2h. Destruction remembers the departed object's
        // values, not a card that may be moved by later links.
        if first.head().is_some_and(|(_, api)| api == "Destroy")
            && first.get("RememberLKI").is_some()
            && let Some(m) = &mode
        {
            let one_creature = match m.targets.as_slice() {
                [TargetFilter::Creature] => true,
                [TargetFilter::Permanent(filters)] => {
                    !filters.is_empty() && filters.iter().all(|s| s.types == [CardType::Creature])
                }
                _ => false,
            };
            if !one_creature
                || !matches!(&m.effect, Effect::Seq(steps)
                if matches!(steps.as_slice(), [Effect::Note(destroyed),
                    Effect::GainLife {who: PlayerRef::You, amount: Amount::NotedTotal(Measure::Toughness)}
                    | Effect::CopyPermanent {what:CopyWhat::DeadWithHalfStats,..}]
                    if matches!(**destroyed,Effect::Destroy {what: ObjRef::Target(0)})))
            {
                self.block("Destroy:unsupported use of last known values");
                return None;
            }
        }
        mode
    }
}
