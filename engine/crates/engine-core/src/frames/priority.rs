//! Priority (CR 117 (2026-11-06)). Text: docs/rules-notes/117-priority-101.4-apnap.md.

use super::cast::{
    CastFrame, CastSource, Permission, can_begin, can_begin_with, castable_faces, sorcery_timing,
};
use super::resolve::ResolveFrame;
use super::{ApplyFrame, Flow, Frame, Input, StateCheckFrame};
use crate::actions::{GameAction, execute};
use crate::decision::PriceRoute;
use crate::decision::{ChoiceKind, OptionDesc};
use crate::events::Event;
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{abilities, chars};
use crate::replacement::{MoveCause, Proposed};
use crate::state::GameState;
use crate::zones::Zone;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{AbilityDef, CardType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityFrame {
    /// The player who would receive priority.
    pub player: PlayerId,
    /// Consecutive passes so far (CR 117.4 "pass in succession").
    pub passes: u32,
    /// The CR 117.5 state check has been done for this priority.
    pub checked: bool,
}

impl PriorityFrame {
    pub(crate) fn new(player: PlayerId, passes: u32) -> Self {
        PriorityFrame {
            player,
            passes,
            checked: false,
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        let Some(inp) = input else {
            // CR 117.5 / 704.3: before a player would receive priority, perform SBAs until
            // none are performed, put triggers on the stack, and repeat (StateCheckFrame).
            if !self.checked {
                self.checked = true;
                return Flow::Continue(vec![
                    Frame::Priority(self),
                    Frame::StateCheck(StateCheckFrame::new()),
                ]);
            }
            if st.is_over() {
                return Flow::done();
            }
            // CR 800.4a: if that player left the game, priority passes to the next player
            // in turn order who's still in the game.
            if !st.in_game(self.player) {
                self.player = st.next_in_turn_order(self.player);
            }
            let options = priority_options(st, self.player);
            let p = self.player;
            return Flow::ask_one(Frame::Priority(self), p, ChoiceKind::Priority, options);
        };
        let p = self.player;
        let again = Frame::Priority(PriorityFrame::new(p, 0));
        let option = inp.picked_one().cloned().expect("priority pick");
        let option = if let OptionDesc::LimitedCast {
            source,
            ability,
            card,
            face,
            route,
        } = option
        {
            execute(
                st,
                GameAction::UsePrice {
                    source,
                    ability,
                    player: p,
                },
            );
            let alt = Some(ability);
            match route {
                PriceRoute::Zone { source, ability } => OptionDesc::ZoneCast {
                    source,
                    ability,
                    card,
                    face,
                    alt,
                    face_down: None,
                },
                PriceRoute::Normal => OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                },
                PriceRoute::JumpStart => OptionDesc::CastJumpStart { card, face, alt },
                PriceRoute::Retrace => OptionDesc::CastRetrace { card, face, alt },
                PriceRoute::LifeAndDiscard { permission } => OptionDesc::CastWithLifeAndDiscard {
                    card,
                    permission,
                    alt,
                },
                PriceRoute::RemoveCounters { permission } => OptionDesc::CastRemovingCounters {
                    card,
                    permission,
                    alt,
                },
                PriceRoute::Graveyard {
                    source,
                    ability,
                    kind,
                } => OptionDesc::GraveyardPlay {
                    source,
                    ability,
                    kind,
                    card,
                    face,
                    alt,
                    face_down: None,
                },
            }
        } else {
            option
        };
        // CR 601.2a, 305.1. Announce the permission as play
        // begins. Losing the source while paying cannot undo it.
        if let OptionDesc::ZoneCast {
            source,
            ability,
            card,
            face,
            alt,
            face_down,
        } = option
        {
            execute(
                st,
                GameAction::UseZoneCast {
                    card,
                    source,
                    ability,
                    player: p,
                },
            );
            if let Some(how) = face_down {
                execute(st, GameAction::FaceDown { object: card, how });
            }
            let mut cast = CastFrame::new(p, spell_source(card, face));
            cast.alt = alt;
            cast.sacrifice_land = matches!(
                st.catalog.ability(ability),
                AbilityDef::PlayerRule {
                    rule: card_model::PlayerRule::ZoneSpell(
                        card_model::ZoneSpell::GraveyardForLand
                    ),
                    ..
                }
            );
            cast.any_type = st.catalog.ability(ability).cast_exiled_this_turn();
            cast.zone_permission = Some((source, ability));
            return Flow::Continue(vec![again, Frame::cast(cast)]);
        }
        let mut land_cause = MoveCause::PlayLand;
        let option = if let OptionDesc::ExileChoiceLand {
            card,
            face,
            ability,
        } = option
            && st.catalog.ability(ability).shared_exile()
        {
            let Some(crate::objects::SpecialExile::Linked { source, .. }) =
                st.object(card).special_exile
            else {
                unreachable!("validated linked land")
            };
            execute(st, GameAction::UseLinkedLand { source, ability });
            land_cause = MoveCause::PlayLinkedLand { source, ability };
            OptionDesc::PlayLandFace { card, face }
        } else if let OptionDesc::GraveyardPlay {
            source,
            ability,
            kind,
            card,
            face,
            alt,
            face_down,
        } = option
        {
            execute(
                st,
                GameAction::UseGraveyardPlay {
                    source,
                    ability,
                    kind,
                    player: p,
                    card,
                },
            );
            if let Some(how) = face_down {
                OptionDesc::CastFaceDown { card, how }
            } else if kind == CardType::Land {
                if let Some((_, grant)) = st.catalog.ability(ability).permanent_allowance() {
                    land_cause = MoveCause::PlayLandGranted {
                        source,
                        grant: card_model::AbilityId::granted(ability.card, grant),
                    };
                }
                OptionDesc::PlayLandFace { card, face }
            } else if let Some(ability) = alt {
                OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                }
            } else if face == 0 {
                OptionDesc::CastSpell { card }
            } else {
                OptionDesc::CastFace { card, face }
            }
        } else {
            option
        };
        // D-956. Spend this resolution's choice before moving the
        // chosen card. Legal casts cannot be cancelled once announced.
        if let OptionDesc::CastWith { card, ability, .. }
        | OptionDesc::ExileChoiceLand { card, ability, .. } = &option
            && matches!(
                super::altcost::alt_cost(st, *ability).kind,
                card_model::AltKind::ExileChoice(_)
            )
        {
            execute(
                st,
                GameAction::UseExileChoice {
                    player: p,
                    card: *card,
                    ability: *ability,
                },
            );
        }
        // D-1218. The permission covers an ordinary or alternative
        // cost on the chosen face. An immediate cast from a separate
        // resolving spell never comes through this priority choice.
        if let OptionDesc::CastSpell { card }
        | OptionDesc::CastWith { card, .. }
        | OptionDesc::CastFace { card, .. } = &option
            && let Some(ability) = crate::players::single_exile_cast(st, p, *card)
        {
            execute(
                st,
                GameAction::UseExileChoice {
                    player: p,
                    card: *card,
                    ability,
                },
            );
        }
        // CR 406.3a. Only the chosen face-up cast reveals the printing.
        // A card being cast face down stays concealed.
        if let OptionDesc::CastSpell { card }
        | OptionDesc::CastWith { card, .. }
        | OptionDesc::CastFace { card, .. }
        | OptionDesc::PlayLand { card }
        | OptionDesc::PlayLandFace { card, .. }
        | OptionDesc::ExileChoiceLand { card, .. } = &option
            && matches!(
                st.object(*card).face_down,
                Some(card_model::FaceDown::Foretell | card_model::FaceDown::Exiled)
            )
        {
            execute(st, GameAction::RevealInExile { object: *card });
        }
        match option {
            OptionDesc::Pass => {
                // CR 117.3d
                st.emit(Event::PriorityPassed { player: p });
                let passes = self.passes + 1;
                // CR 117.4: only players still in the game count.
                if passes as usize >= st.players_in_game() {
                    if st.stack.is_empty() {
                        // CR 500.2: the step or phase ends.
                        Flow::done()
                    } else {
                        // CR 117.4: the top object resolves; CR 117.3b: then the active
                        // player (CR 800.4j: or the next player) receives priority.
                        Flow::Continue(vec![
                            Frame::Priority(PriorityFrame::new(st.first_priority_player(), 0)),
                            Frame::Resolve(Box::new(ResolveFrame::new())),
                        ])
                    }
                } else {
                    Flow::then(Frame::Priority(PriorityFrame::new(
                        st.next_in_turn_order(p),
                        passes,
                    )))
                }
            }
            OptionDesc::PlayLand { card }
            | OptionDesc::PlayLandFace { card, .. }
            | OptionDesc::ExileChoiceLand { card, .. } => {
                // CR 116.2a / 305.1: a special action; the player receives priority again
                // (117.3c). Entering the battlefield is replaceable ("enters tapped").
                st.record_land_play(p, card);
                let mut mv = Proposed::moving(card, Zone::Battlefield, land_cause);
                if let Proposed::Move {
                    controller, face, ..
                } = &mut mv
                {
                    *controller = Some(p);
                    // CR 712.9: it enters with the chosen land face up.
                    if let OptionDesc::PlayLandFace { face: f, .. }
                    | OptionDesc::ExileChoiceLand { face: f, .. } = option
                    {
                        *face = f;
                    }
                }
                Flow::Continue(vec![again, Frame::Apply(ApplyFrame::new(st, vec![mv]))])
            }
            OptionDesc::IgnoreSearchBan {
                source,
                ability,
                cost,
            } => Flow::Continue(vec![
                again,
                Frame::IgnoreSearchBan {
                    player: p,
                    source,
                    ability,
                },
                Frame::cast(CastFrame::payment(
                    p,
                    ObjectId::NO_SOURCE,
                    generic_payment(cost),
                    None,
                )),
            ]),
            OptionDesc::TakeCompanion { .. } => Flow::Continue(vec![
                again,
                Frame::TakeCompanion { player: p },
                Frame::cast(CastFrame::payment(
                    p,
                    ObjectId::NO_SOURCE,
                    generic_payment(3),
                    None,
                )),
            ]),
            OptionDesc::Foretell { card } => {
                let mv = Proposed::moving(card, Zone::Exile, MoveCause::Foretell);
                Flow::Continue(vec![
                    again,
                    Frame::Apply(ApplyFrame::new(st, vec![mv])),
                    Frame::cast(CastFrame::payment(p, card, foretell_payment(), None)),
                ])
            }
            OptionDesc::UnlockDoor { object, door, cost } => Flow::Continue(vec![
                again,
                Frame::UnlockDoor {
                    player: p,
                    object,
                    door,
                },
                Frame::cast(CastFrame::payment(p, object, payment(cost), None)),
            ]),
            OptionDesc::Plot { card, cost } => {
                if st.object(card).zone == Zone::Library {
                    execute(st, GameAction::HideTopForPlot(p));
                }
                let mv = Proposed::moving(card, Zone::Exile, MoveCause::Rule);
                Flow::Continue(vec![
                    again,
                    Frame::PayPlot {
                        player: p,
                        card: st.object(card).card_instance,
                        cost,
                    },
                    Frame::Apply(ApplyFrame::new(st, vec![mv])),
                ])
            }
            // CR 702.62a, 117.3c. A special action. Pay first and
            // return priority after the entire move, with no stack item.
            OptionDesc::Suspend { card, ability } => {
                let AbilityDef::Suspend { n, mana, .. } = st.catalog.ability(ability) else {
                    unreachable!()
                };
                let cost = card_model::Cost {
                    mana: Some(mana.clone()),
                    ..Default::default()
                };
                let mv = Proposed::moving(card, Zone::Exile, MoveCause::Suspend { n: *n });
                Flow::Continue(vec![
                    again,
                    Frame::Apply(ApplyFrame::new(st, vec![mv])),
                    Frame::cast(CastFrame::payment(p, card, cost, None)),
                ])
            }
            // CR 117.3c: the caster/activator receives priority afterward.
            OptionDesc::CastSpell { card } => Flow::Continue(vec![
                again,
                Frame::cast(CastFrame::new(p, CastSource::Card(card))),
            ]),
            OptionDesc::CastFace { card, face } => Flow::Continue(vec![
                again,
                Frame::cast(CastFrame::new(p, CastSource::Face { card, face })),
            ]),
            OptionDesc::CastWith {
                card,
                face,
                ability,
            } => Flow::Continue(vec![
                again,
                Frame::cast(CastFrame::with_alt(p, spell_source(card, face), ability)),
            ]),
            OptionDesc::CastWithLifeAndDiscard {
                card,
                permission,
                alt,
            }
            | OptionDesc::CastRemovingCounters {
                card,
                permission,
                alt,
            } => {
                let mut cast = CastFrame::new(p, CastSource::Card(card));
                cast.alt = alt;
                // D-1026. Lock in only this permission's cost before
                // moving out of the graveyard.
                cast.additional = Some(alloc::boxed::Box::new(super::cast::graveyard_price(
                    st, permission,
                )));
                Flow::Continue(vec![again, Frame::cast(cast)])
            }
            OptionDesc::CastJumpStart { card, face, alt } => {
                let mut cast = CastFrame::new(p, spell_source(card, face));
                cast.alt = alt;
                cast.jump_start = true;
                Flow::Continue(vec![again, Frame::cast(cast)])
            }
            OptionDesc::CastRetrace { card, face, alt } => {
                let mut cast = CastFrame::new(p, spell_source(card, face));
                cast.alt = alt;
                cast.retrace = true;
                Flow::Continue(vec![again, Frame::cast(cast)])
            }
            OptionDesc::CastFaceDown { card, how } => {
                execute(st, GameAction::FaceDown { object: card, how });
                Flow::Continue(vec![
                    again,
                    Frame::cast(CastFrame::new(p, CastSource::Card(card))),
                ])
            }
            OptionDesc::MorphSacrifice { object, cost } => {
                // CR 702.37e. Show the cost while the card remains hidden.
                st.emit(Event::MorphSacrifice {
                    object,
                    cost: cost.clone(),
                });
                Flow::Continue(vec![
                    again,
                    Frame::TurnFaceUp {
                        object,
                        player: p,
                        kind: card_model::TurnUpKind::Morph,
                    },
                    Frame::cast(CastFrame::payment(p, object, *cost, None)),
                ])
            }
            OptionDesc::TurnFaceUp { object, kind, cost } => {
                // CR 702.37e, 702.168d. Show the cost, pay it, then turn
                // the permanent up. No player gets priority in between.
                if kind == card_model::TurnUpKind::ManaCost {
                    // CR 701.40b, 701.58b. Show the actual creature
                    // card before the payment, including to opponents.
                    st.emit(Event::Revealed {
                        player: p,
                        cards: vec![object],
                    });
                }
                st.emit(Event::TurnUpCost {
                    object,
                    cost: cost.clone(),
                });
                Flow::Continue(vec![
                    again,
                    Frame::TurnFaceUp {
                        object,
                        player: p,
                        kind,
                    },
                    Frame::cast(CastFrame::payment(p, object, payment(cost), None)),
                ])
            }
            // CR 605.2. A free limited ability with no available
            // output still consumes this turn's activation.
            OptionDesc::ActivateAbility { source, ability }
                if matches!(
                    st.catalog.ability(ability),
                    card_model::AbilityDef::Mana {
                        once_each_turn: true,
                        ..
                    }
                ) =>
            {
                execute(st, GameAction::NoteActivated { source, ability });
                Flow::then(again)
            }
            // D-1140–1142. No color is chosen. Pay the full cost
            // before determining the output, which can be empty.
            OptionDesc::ActivateAbility { source, ability }
                if matches!(
                    st.catalog.ability(ability),
                    AbilityDef::Mana {
                        cost: card_model::Cost {
                            remove_x_counters: Some(_),
                            ..
                        } | card_model::Cost {
                            choice_x: Some(_),
                            ..
                        },
                        ..
                    } | AbilityDef::Mana {
                        produce: card_model::ManaProduce::AnyForPlayer
                            | card_model::ManaProduce::DoublePool
                            | card_model::ManaProduce::StoredType
                            | card_model::ManaProduce::CounterThenMana(_)
                            | card_model::ManaProduce::RevealForColorless { .. },
                        ..
                    }
                ) =>
            {
                super::mana::activate(
                    st,
                    p,
                    again,
                    source,
                    Some(crate::mana::ManaType::Colorless),
                    Some(ability),
                    None,
                )
            }
            OptionDesc::ActivateAbility { source, ability }
                if matches!(
                    st.catalog.ability(ability),
                    card_model::AbilityDef::Mana {
                        produce: card_model::ManaProduce::SacrificedLand,
                        ..
                    }
                ) =>
            {
                super::mana::activate(st, p, again, source, None, Some(ability), None)
            }
            // CR 605.2. A mana ability with no available output can
            // still be activated with priority. The validated forms
            // have a plain tap cost and no other instructions.
            OptionDesc::ActivateAbility { source, ability }
                if matches!(
                    st.catalog.ability(ability),
                    card_model::AbilityDef::Mana { cost, .. } if cost.tap
                ) =>
            {
                execute(
                    st,
                    GameAction::Tap {
                        object: source,
                        cause: crate::events::TapCause::Mana,
                    },
                );
                Flow::then(again)
            }
            OptionDesc::EquipAlternative { source, ability }
            | OptionDesc::TapAlternative { source, ability }
            | OptionDesc::EnergyAlternative { source, ability } => {
                let mut frame = CastFrame::new(p, CastSource::Ability { source, ability });
                frame.alternate_activation = true;
                Flow::Continue(vec![again, Frame::cast(frame)])
            }
            OptionDesc::EquipForZero { source, ability } => {
                let mut frame = CastFrame::new(p, CastSource::Ability { source, ability });
                frame.free = true;
                Flow::Continue(vec![again, Frame::cast(frame)])
            }
            OptionDesc::ActivateAbility { source, ability } => Flow::Continue(vec![
                again,
                Frame::cast(CastFrame::new(p, CastSource::Ability { source, ability })),
            ]),
            // CR 117.1d / 605.3a: mana abilities with priority; the mana floats.
            OptionDesc::ExileForMana {
                source,
                mana,
                ability,
            } => super::mana::activate(st, p, again, source, Some(mana), Some(ability), None),
            OptionDesc::TapForMana {
                source,
                mana,
                ability,
            } => super::mana::activate(st, p, again, source, Some(mana), ability, None),
            o => unreachable!("not a priority option: {o:?}"),
        }
    }
}

/// The cast source for face `face` of `card` (0: as it is, its front face in a hand).
fn spell_source(card: crate::ids::ObjectId, face: u8) -> CastSource {
    match face {
        0 => CastSource::Card(card),
        face => CastSource::Face { card, face },
    }
}

/// CR 118.9, 601.2b: the ways to cast face `face` of `card` for one of that face's
/// alternative costs, in printed order, that `p` could begin and complete now.
fn cast_with(
    st: &GameState,
    p: PlayerId,
    card: crate::ids::ObjectId,
    face: u8,
    opts: &mut Vec<OptionDesc>,
) {
    // CR 702.81a, 601.3e. A permission distinct from any
    // ordinary graveyard cast, and from flashback or escape.
    let o = st.object(card);
    let jump_start = face == 0
        && o.zone == Zone::Graveyard
        && o.owner == p
        && st
            .card_def(card)
            .abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::JumpStart))
        && crate::layers::abilities(st, card)
            .iter()
            .any(|(_, a)| matches!(a, AbilityDef::JumpStart))
        && {
            let c = chars(st, card);
            c.is(CardType::Instant) || c.is(CardType::Sorcery)
        };
    let retrace = o.zone == Zone::Graveyard
        && o.owner == p
        && !(face == 1 && st.card_def(card).layout == card_model::Layout::Transform)
        && crate::layers::chars_as(st, card, face).has(card_model::Keyword::Retrace);
    // Only a printed ability can grant this permission. Check the
    // layered card too, since graveyard abilities can be removed.
    let priced = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::GraveyardCounterCost(_) | AbilityDef::GraveyardLifeDiscard { .. }
        )
    };
    let own_prices: Vec<_> = if face == 0
        && o.zone == Zone::Graveyard
        && o.owner == p
        && st.card_def(card).abilities.iter().any(priced)
    {
        crate::layers::abilities(st, card)
            .into_iter()
            .filter_map(|(id, ability)| {
                priced(ability).then_some((
                    id,
                    matches!(ability, AbilityDef::GraveyardLifeDiscard { .. }),
                ))
            })
            .collect()
    } else {
        Vec::new()
    };
    let offer = |alt, opts: &mut Vec<OptionDesc>| {
        for &(permission, life_and_discard) in &own_prices {
            if super::cast::can_begin_route(
                st,
                p,
                CastSource::Card(card),
                alt,
                Permission::PaidGraveyard(permission),
            ) {
                opts.push(if life_and_discard {
                    OptionDesc::CastWithLifeAndDiscard {
                        card,
                        permission,
                        alt,
                    }
                } else {
                    OptionDesc::CastRemovingCounters {
                        card,
                        permission,
                        alt,
                    }
                });
            }
        }
        if retrace
            && super::cast::can_begin_route(
                st,
                p,
                spell_source(card, face),
                alt,
                Permission::Retrace,
            )
        {
            opts.push(OptionDesc::CastRetrace { card, face, alt });
        }
        if jump_start
            && super::cast::can_begin_route(
                st,
                p,
                spell_source(card, face),
                alt,
                Permission::JumpStart,
            )
        {
            opts.push(OptionDesc::CastJumpStart { card, face, alt });
        }
    };
    offer(None, opts);
    for (source, ability) in crate::players::battlefield_prices(st, p, card, face) {
        let priced = |route| OptionDesc::LimitedCast {
            card,
            face,
            source,
            ability,
            route,
        };
        let alt = Some(ability);
        for &(permission, life_and_discard) in &own_prices {
            if super::cast::can_begin_route(
                st,
                p,
                CastSource::Card(card),
                alt,
                Permission::PaidGraveyard(permission),
            ) {
                opts.push(priced(if life_and_discard {
                    PriceRoute::LifeAndDiscard { permission }
                } else {
                    PriceRoute::RemoveCounters { permission }
                }));
            }
        }
        if retrace
            && super::cast::can_begin_route(
                st,
                p,
                spell_source(card, face),
                alt,
                Permission::Retrace,
            )
        {
            opts.push(priced(PriceRoute::Retrace));
        }
        if jump_start
            && super::cast::can_begin_route(
                st,
                p,
                spell_source(card, face),
                alt,
                Permission::JumpStart,
            )
        {
            opts.push(priced(PriceRoute::JumpStart));
        }
        if can_begin_with(st, p, spell_source(card, face), alt) {
            opts.push(priced(PriceRoute::Normal));
        }
    }
    for ability in super::altcost::alternatives(st, p, card, face)
        .into_iter()
        .chain(crate::players::library_life_cost(st, p, card))
        .chain(crate::players::linked_life_cost(st, p, card))
        .chain(crate::players::exile_choices(st, p, card, face))
        .chain(
            crate::players::free_cast_cost(st, p, card, face)
                .or_else(|| crate::players::matching_free_cost(st, p, card, face)),
        )
        .chain(
            (o.special_exile == Some(crate::objects::SpecialExile::Airbent))
                .then_some(card_model::AbilityId::AIRBEND),
        )
    {
        // Alternative costs with an independent zone authorization
        // or tied to another zone use their own casting permission.
        use card_model::AltKind;
        if (retrace || jump_start || !own_prices.is_empty())
            && matches!(
                super::altcost::alt_cost(st, ability).kind,
                AltKind::Rather
                    | AltKind::Prowl(None)
                    | AltKind::Sneak
                    | AltKind::Emerge(_)
                    | AltKind::WebSlinging
                    | AltKind::WithoutManaCost(
                        card_model::FreeCast::Subtype(_)
                            | card_model::FreeCast::CreatureSubtype(_)
                            | card_model::FreeCast::NextCreature(_)
                    )
                    | AltKind::Evoke
                    | AltKind::Overload(_)
                    | AltKind::Cleave(_)
                    | AltKind::Dash { .. }
                    | AltKind::Blitz { .. }
                    | AltKind::GrantedBlitz { .. }
                    | AltKind::Bestow { .. }
                    | AltKind::Mutate
            )
        {
            offer(Some(ability), opts);
        }
        if can_begin_with(st, p, spell_source(card, face), Some(ability)) {
            opts.push(OptionDesc::CastWith {
                card,
                face,
                ability,
            });
        }
    }
}

fn spell_options(st: &GameState, p: PlayerId, card: ObjectId, opts: &mut Vec<OptionDesc>) {
    if can_begin(st, p, CastSource::Card(card)) {
        opts.push(OptionDesc::CastSpell { card });
    }
    cast_with(st, p, card, 0, opts);
    if let Some((how, preview)) = super::cast::face_down_preview(st, card)
        && can_begin(&preview, p, CastSource::Card(card))
    {
        opts.push(OptionDesc::CastFaceDown { card, how });
    }
    // CR 712.8b: the other faces of a modal double-faced card.
    for face in castable_faces(st, card) {
        if can_begin(st, p, CastSource::Face { card, face }) {
            opts.push(OptionDesc::CastFace { card, face });
        }
        cast_with(st, p, card, face, opts);
    }
}

/// CR 110.4, 305.2, 601.3e. Keep each printed permission
/// separate from ordinary play, from other sources and from
/// other permanent types of the card being played.
fn graveyard_plays(
    st: &GameState,
    p: PlayerId,
    available: &[(ObjectId, card_model::AbilityId, CardType)],
    opts: &mut Vec<OptionDesc>,
) {
    if available.is_empty() || st.zones.graveyards[p.index()].is_empty() {
        return;
    }
    let land = sorcery_timing(st, p) && crate::players::land_play_left(st, p);
    for &card in &st.zones.graveyards[p.index()] {
        // CR 708.4. The face-down spell uses a creature
        // permission even if the card is normally a land.
        if let Some((how, preview)) = super::cast::face_down_preview(st, card)
            && super::cast::can_begin_route(
                &preview,
                p,
                CastSource::Card(card),
                None,
                Permission::ZoneAllowance,
            )
        {
            for &(source, ability, kind) in available {
                if kind == CardType::Creature {
                    opts.push(OptionDesc::GraveyardPlay {
                        source,
                        ability,
                        kind,
                        card,
                        face: 0,
                        alt: None,
                        face_down: Some(how),
                    });
                }
            }
        }
        for face in core::iter::once(0).chain(castable_faces(st, card)) {
            let c = crate::layers::chars_as(st, card, face);
            for &(source, ability, kind) in available {
                if !c.is(kind) || c.is(CardType::Land) != (kind == CardType::Land) {
                    continue;
                }
                let offer = |alt| OptionDesc::GraveyardPlay {
                    source,
                    ability,
                    kind,
                    card,
                    face,
                    alt,
                    face_down: None,
                };
                if kind == CardType::Land {
                    if land {
                        opts.push(offer(None));
                    }
                    continue;
                }
                let route = PriceRoute::Graveyard {
                    source,
                    ability,
                    kind,
                };
                for (source, ability) in crate::players::battlefield_prices(st, p, card, face) {
                    if super::cast::can_begin_route(
                        st,
                        p,
                        spell_source(card, face),
                        Some(ability),
                        Permission::ZoneAllowance,
                    ) {
                        opts.push(OptionDesc::LimitedCast {
                            card,
                            face,
                            source,
                            ability,
                            route,
                        });
                    }
                }
                // Alternative costs granting their own zone
                // permission do not spend this allowance.
                let alts = super::altcost::alternatives(st, p, card, face)
                    .into_iter()
                    .chain(crate::players::matching_free_cost(st, p, card, face))
                    .filter(|&id| {
                        use card_model::AltKind;
                        matches!(
                            super::altcost::alt_cost(st, id).kind,
                            AltKind::Rather
                                | AltKind::Prowl(None)
                                | AltKind::Sneak
                                | AltKind::Emerge(_)
                                | AltKind::WebSlinging
                                | AltKind::MoreThanMeetsTheEye
                                | AltKind::WithoutManaCost(
                                    card_model::FreeCast::Subtype(_)
                                        | card_model::FreeCast::CreatureSubtype(_)
                                        | card_model::FreeCast::NextCreature(_)
                                )
                                | AltKind::Evoke
                                | AltKind::Overload(_)
                                | AltKind::Cleave(_)
                                | AltKind::Dash { .. }
                                | AltKind::Blitz { .. }
                                | AltKind::GrantedBlitz { .. }
                                | AltKind::Bestow { .. }
                                | AltKind::Mutate
                        )
                    });
                for alt in core::iter::once(None).chain(alts.map(Some)) {
                    // CR 702.103d. An enchantment allowance works for
                    // either route. A creature allowance excludes bestow.
                    if super::altcost::bestow(st, alt).is_some() && kind != CardType::Enchantment {
                        continue;
                    }
                    if super::cast::can_begin_route(
                        st,
                        p,
                        spell_source(card, face),
                        alt,
                        Permission::ZoneAllowance,
                    ) {
                        opts.push(offer(alt));
                    }
                }
            }
        }
    }
}

/// CR 601.3e. Test each proposed spell independently:
/// a bestowed Aura, a face-down creature, a split half.
fn zone_spells(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    ability: card_model::AbilityId,
    scope: card_model::ZoneSpell,
    remembered: &[ObjectId],
    opts: &mut Vec<OptionDesc>,
) {
    use card_model::ZoneSpell::*;
    let fits = |c: &crate::layers::Characteristics| {
        !c.is(CardType::Land)
            && match scope {
                TopCreature { max_power } => {
                    c.is(CardType::Creature) && c.power.is_some_and(|n| n <= max_power)
                }
                TopCreatureHaste { min_power } => {
                    c.is(CardType::Creature) && c.power.is_some_and(|n| n >= min_power)
                }
                TopInstantOrSorcery
                | GraveyardInstantOrSorcery { .. }
                | AnyGraveyardSpellsThisTurn { .. } => {
                    c.is(CardType::Instant) || c.is(CardType::Sorcery)
                }
                TopArtifact | ExiledArtifactWithAffinity { .. } => c.is(CardType::Artifact),
                // Checked on each cast proposal, including bestow and X.
                TopManaValueMinimum { .. }
                | TopNoncreatureAsFlash
                | TopForNonland
                | TopForCreatureCounter => true,
                GraveyardSubtype(kind) => c.has_subtype(kind.name()),
                GraveyardCreature(kind) | LinkedCreatureFinality { kind, .. } => {
                    c.is(CardType::Creature) && c.has_subtype(kind.name())
                }
                GraveyardAuraOrEquipment => c.has_subtype("Aura") || c.has_subtype("Equipment"),
                GraveyardForLand | GraveyardPermanentFromLibrary => c.is_permanent_type(),
                AnyGraveyardFromLibrary { land } => !land,
                GraveyardPermanent { max_mana_value, .. }
                | GraveyardPermanentSpell { max_mana_value } => {
                    c.is_permanent_type() && c.mana_value() <= max_mana_value
                }
                GraveyardCreatureFromOutsideBattlefield
                | GraveyardCreatureThisTurn
                | GraveyardCreatureForage { .. }
                | GraveyardCreatureForExile { .. }
                | GraveyardCreatureFinality { .. }
                | LinkedCreatureCounters { .. } => c.is(CardType::Creature),
                MilledThisTurn
                | GraveyardMilled
                | GraveyardTargetThisTurn { .. }
                | RememberedGraveyardCard
                | ExiledThisTurn { .. }
                | SharedExile
                | OwnedExile { .. } => true,
            }
    };
    let permission = if let Some(max) = scope.permanent_limit() {
        Permission::ZoneLimited(max)
    } else if let TopManaValueMinimum { min_mana_value } = scope {
        Permission::ZoneMinimum(min_mana_value)
    } else if scope == TopNoncreatureAsFlash {
        Permission::TopNoncreatureAsFlash
    } else if scope == GraveyardForLand {
        Permission::SacrificeLand
    } else if matches!(
        scope,
        LinkedCreatureCounters { .. }
            | GraveyardCreatureForage { .. }
            | GraveyardCreatureForExile { .. }
            | TopForNonland
            | TopForCreatureCounter
    ) {
        Permission::ZonePayment(scope)
    } else if let OwnedExile { opponent_more } = scope {
        Permission::ZoneIncrease(opponent_more)
    } else if matches!(scope, ExiledArtifactWithAffinity { .. }) {
        Permission::ExileAffinity { source, ability }
    } else if matches!(scope, ExiledThisTurn { .. }) {
        Permission::ZoneAnyType
    } else {
        Permission::ZoneAllowance
    };
    let top = crate::players::library_top(st, p);
    let all: Vec<_>;
    let cards = if matches!(
        scope,
        LinkedCreatureFinality { .. } | LinkedCreatureCounters { .. }
    ) {
        // CR 607.2a. The caster must own the card. Verify type and
        // subtype separately on each prospective spell face.
        if ability.granted || ability.gained_from.is_some() {
            return;
        }
        all = st
            .linked_exile(source, ability.card)
            .filter(|&id| st.object(id).owner == p && crate::copy::is_face_up_card(st.object(id)))
            .collect();
        all.as_slice()
    } else if scope == SharedExile {
        all = st
            .linked_exile(source, ability.card)
            .filter(|&id| st.object(id).face_down.is_none())
            .collect();
        all.as_slice()
    } else if scope.library() {
        top.as_slice()
    } else if matches!(
        scope,
        AnyGraveyardSpellsThisTurn { .. } | AnyGraveyardFromLibrary { .. }
    ) {
        all = st.zones.graveyards.iter().flatten().copied().collect();
        all.as_slice()
    } else if matches!(
        scope,
        MilledThisTurn
            | GraveyardTargetThisTurn { .. }
            | RememberedGraveyardCard
            | ExiledThisTurn { .. }
            | ExiledArtifactWithAffinity { .. }
            | OwnedExile { .. }
    ) {
        remembered
    } else {
        &st.zones.graveyards[p.index()]
    };
    // CR 609.4b. Only a proposal through this permission may
    // convert colors. Share one isolated preview across its pool.
    let preview = if scope == SharedExile && !cards.is_empty() {
        let mut board = st.clone();
        for &card in cards {
            board.object_mut(card).special_exile =
                Some(crate::objects::SpecialExile::CastAnyColor { player: p });
        }
        Some(board)
    } else {
        None
    };
    let st = preview.as_ref().unwrap_or(st);
    let land_only = matches!(scope, AnyGraveyardFromLibrary { land: true });
    let land = (land_only || matches!(scope, SharedExile | GraveyardPermanentFromLibrary))
        && sorcery_timing(st, p)
        && crate::players::land_play_left(st, p);
    if land_only && !land {
        return;
    }
    for &card in cards {
        if matches!(
            scope,
            ExiledThisTurn { .. } | ExiledArtifactWithAffinity { .. }
        ) && !st
            .objects
            .get(&card)
            .is_some_and(|o| o.zone == Zone::Exile && o.face_down.is_none())
        {
            continue;
        }
        if matches!(scope, OwnedExile { .. })
            && !st.objects.get(&card).is_some_and(|o| {
                o.zone == Zone::Exile && o.owner == p && !o.spell_copy && o.face_down.is_none()
            })
        {
            continue;
        }
        if matches!(
            scope,
            GraveyardTargetThisTurn { .. } | RememberedGraveyardCard
        ) && !st.objects.get(&card).is_some_and(|o| {
            o.zone == Zone::Graveyard && (scope == RememberedGraveyardCard || o.owner == p)
        }) {
            continue;
        }
        if scope == GraveyardCreatureFromOutsideBattlefield {
            // CR 400.7. Use this object's actual arrival, including
            // moves before the permission source entered play.
            let arrival = st.object(card).arrived;
            if arrival.turn != st.turn.turn_number
                || matches!(arrival.from, None | Some(Zone::Battlefield))
            {
                continue;
            }
        }
        if matches!(
            scope,
            GraveyardPermanentFromLibrary | AnyGraveyardFromLibrary { .. }
        ) {
            // D-1882. Includes a surveil or a reveal followed by
            // a graveyard move. Earlier lives of the card do not count.
            let arrival = st.object(card).arrived;
            if arrival.turn != st.turn.turn_number || arrival.from != Some(Zone::Library) {
                continue;
            }
        }
        if scope == GraveyardMilled {
            // CR 701.17c. The graveyard pool is already the
            // caster's. Check this object's arrival before any
            // preview that would move it onto the stack.
            let arrival = st.object(card).arrived;
            if !arrival.milled || arrival.turn != st.turn.turn_number {
                continue;
            }
        }
        if scope == MilledThisTurn
            && !st
                .objects
                .get(&card)
                .is_some_and(|o| matches!(o.zone, Zone::Graveyard | Zone::Exile))
        {
            continue;
        }
        if !land_only
            && let Some((how, preview)) = super::cast::face_down_preview(st, card)
            && fits(&chars(&preview, card))
            && super::cast::can_begin_route(&preview, p, CastSource::Card(card), None, permission)
        {
            opts.push(OptionDesc::ZoneCast {
                source,
                ability,
                card,
                face: 0,
                alt: None,
                face_down: Some(how),
            });
        }
        for face in core::iter::once(0).chain(castable_faces(st, card)) {
            if land && crate::layers::chars_as(st, card, face).is(CardType::Land) {
                // Spend the printed permission that actually offered
                // this land, which can be separate from the cast.
                opts.push(if land_only || scope == GraveyardPermanentFromLibrary {
                    OptionDesc::GraveyardPlay {
                        source,
                        ability,
                        kind: CardType::Land,
                        card,
                        face,
                        alt: None,
                        face_down: None,
                    }
                } else {
                    OptionDesc::ExileChoiceLand {
                        card,
                        face,
                        ability,
                    }
                });
            }
            if land_only {
                continue;
            }
            let playable = |alt| {
                let preview = super::cast::bestow_preview(st, card, alt);
                let board = preview.as_ref().unwrap_or(st);
                let spell = crate::layers::chars_as(board, card, face);
                if let Some(max_mana_value) = scope.permanent_limit()
                    && spell.mana_value_with_x(
                        crate::players::x_requirements(st, p, card, face).next(0),
                    ) > max_mana_value
                {
                    return false;
                }
                fits(&spell)
                    && super::cast::can_begin_route(
                        st,
                        p,
                        spell_source(card, face),
                        alt,
                        permission,
                    )
            };
            // CR 702.185a. Warping from a graveyard requires its
            // own permission. Never consume a separate zone allowance.
            let alts = super::altcost::compatible_prices(st, p, card, face).filter(|&id| {
                !matches!(
                    super::altcost::alt_cost(st, id).kind,
                    card_model::AltKind::Warp { .. }
                )
            });
            for alt in core::iter::once(None).chain(alts.map(Some)) {
                if playable(alt) {
                    opts.push(OptionDesc::ZoneCast {
                        source,
                        ability,
                        card,
                        face,
                        alt,
                        face_down: None,
                    });
                }
            }
            let route = crate::decision::PriceRoute::Zone { source, ability };
            for (source, ability) in crate::players::battlefield_prices(st, p, card, face) {
                if playable(Some(ability)) {
                    opts.push(OptionDesc::LimitedCast {
                        source,
                        ability,
                        card,
                        face,
                        route,
                    });
                }
            }
        }
    }
}

fn foretell_payment() -> card_model::Cost {
    payment(card_model::ManaCost {
        symbols: vec![card_model::ManaSymbol::Generic(2)],
    })
}

fn land_options(st: &GameState, p: PlayerId, card: ObjectId, opts: &mut Vec<OptionDesc>) {
    for face in core::iter::once(0).chain(castable_faces(st, card)) {
        for ability in crate::players::exile_choices(st, p, card, face) {
            if crate::layers::chars_as(st, card, face).is(CardType::Land) {
                opts.push(OptionDesc::ExileChoiceLand {
                    card,
                    face,
                    ability,
                });
            }
        }
    }
    if chars(st, card).is(CardType::Land) && crate::players::may_play_face(st, p, card, 0) {
        opts.push(OptionDesc::PlayLand { card });
    }
    // CR 712.9: a land face of a modal double-faced card.
    for face in castable_faces(st, card) {
        if crate::layers::chars_as(st, card, face).is(CardType::Land)
            && crate::players::may_play_face(st, p, card, face)
        {
            opts.push(OptionDesc::PlayLandFace { card, face });
        }
    }
}

fn generic_payment(amount: u32) -> card_model::Cost {
    payment(card_model::ManaCost {
        symbols: vec![card_model::ManaSymbol::Generic(amount)],
    })
}

// CR 116.2d. Any player with priority can pay, including a permanent's
// controller. The permission is independent of any activated abilities.
fn ignore_search_option(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    ability: card_model::AbilityId,
    a: &AbilityDef,
    opts: &mut Vec<OptionDesc>,
) {
    if let AbilityDef::PlayerRule {
        rule: card_model::PlayerRule::SearchBanUntilPaid(cost),
        ..
    } = a
        && !st
            .turn
            .players_ignoring_search_ban(source, ability)
            .contains(&p)
        && super::cast::can_pay(st, p, ObjectId::NO_SOURCE, &generic_payment(*cost))
    {
        opts.push(OptionDesc::IgnoreSearchBan {
            source,
            ability,
            cost: *cost,
        });
    }
}

/// Legal priority actions in stable order: Pass, companion, lands, spells (hand order; each card's
/// alternative costs right after it), activated abilities, then mana abilities
/// (battlefield order).
fn priority_options(st: &GameState, p: PlayerId) -> Vec<OptionDesc> {
    let mut opts = vec![OptionDesc::Pass];
    // CR 116.2g, 903.11a. Deck construction checked the starting
    // names and identity. A token or spell copy is not a card.
    if let Some(&card) = st.companions.get(&p)
        && sorcery_timing(st, p)
        && (st.config.format != crate::Format::Commander
            || !st
                .objects
                .values()
                .any(|o| o.owner == p && !o.is_token && !o.spell_copy && o.card == card))
        && super::cast::can_pay(st, p, ObjectId::NO_SOURCE, &generic_payment(3))
    {
        opts.push(OptionDesc::TakeCompanion {
            name: st.catalog.get(card).name.clone(),
        });
    }
    let hand = &st.zones.hands[p.index()];
    // Cards a rule lets them play from another zone: their graveyard, the top of their
    // library (CR 601.3, 116.2a); and cards on an Adventure they may play from exile (CR
    // 716.3d).
    let mut elsewhere = crate::players::playable_elsewhere(st, p);
    // CR 406.3a–b. Face-down cards are checked separately using only
    // a private preview of the spell with its face up.
    elsewhere.retain(|id| st.object(*id).face_down.is_none());
    for &c in &st.zones.exile {
        if (st.object(c).adventure == Some(p) || crate::players::may_cast_prepared(st, p, c))
            && !elsewhere.contains(&c)
        {
            elsewhere.push(c);
        }
    }
    // CR 305.1–305.2: lands, as many as they may play this turn, sorcery timing — from the
    // hand, or from where a rule lets them.
    if sorcery_timing(st, p) && crate::players::land_play_left(st, p) {
        for &card in hand.iter().chain(&elsewhere) {
            land_options(st, p, card, &mut opts);
        }
    }
    // CR 903.8: a player may cast a commander they own from the command zone.
    let commanders = st
        .zones
        .command
        .iter()
        .filter(|&&c| st.object(c).owner == p);
    for &card in hand.iter().chain(commanders).chain(&elsewhere) {
        spell_options(st, p, card, &mut opts);
    }
    // Plotted cards allow just that cost, independent of any other
    // permission to play the exiled card.
    for &card in &st.zones.exile {
        let o = st.object(card);
        let private = o.private_exile_player();
        let player = private.unwrap_or(o.owner);
        if player != p || elsewhere.contains(&card) {
            continue;
        }
        match o.special_exile {
            Some(
                crate::objects::SpecialExile::Foretold { .. }
                | crate::objects::SpecialExile::ForetoldForLess { .. }
                | crate::objects::SpecialExile::PrivatePlay { .. }
                | crate::objects::SpecialExile::Linked { .. },
            ) => {
                let linked_price = crate::players::private_linked_price(st, p, card);
                if matches!(
                    o.special_exile,
                    Some(
                        crate::objects::SpecialExile::Linked { .. }
                            | crate::objects::SpecialExile::PrivatePlay { .. }
                    )
                ) && (private != Some(p)
                    || (crate::players::private_play(st, p, card).is_none()
                        && linked_price.is_none()))
                {
                    continue;
                }
                // A look at the prospective printing is private. Only
                // the play grant includes non-spell faces (CR 305.1).
                let mut preview = st.clone();
                execute(&mut preview, GameAction::RevealInExile { object: card });
                // D-2468. A face-up preview must not authorize
                // unrelated prices, normal play or a second card.
                if let Some(price) = linked_price {
                    let mut offered = Vec::new();
                    if sorcery_timing(st, p) && crate::players::land_play_left(st, p) {
                        land_options(&preview, p, card, &mut offered);
                    }
                    spell_options(&preview, p, card, &mut offered);
                    opts.extend(offered.into_iter().filter(|o| matches!(o,
                        OptionDesc::CastWith{ability,..}|OptionDesc::ExileChoiceLand{ability,..} if *ability==price)));
                    continue;
                }
                if private.is_some()
                    && sorcery_timing(st, p)
                    && crate::players::land_play_left(st, p)
                {
                    land_options(&preview, p, card, &mut opts);
                }
                spell_options(&preview, p, card, &mut opts);
            }
            Some(
                crate::objects::SpecialExile::Airbent
                | crate::objects::SpecialExile::Plotted { .. },
            ) => {
                // Castable faces only. This grants no ordinary
                // cost, land play, face-down or fused cast.
                cast_with(st, p, card, 0, &mut opts);
                for face in castable_faces(st, card) {
                    cast_with(st, p, card, face, &mut opts);
                }
            }
            None
            | Some(
                crate::objects::SpecialExile::UntilOpponentMonarch { .. }
                | crate::objects::SpecialExile::CastAnyColor { .. }
                | crate::objects::SpecialExile::CastColorlessAsColor { .. }
                | crate::objects::SpecialExile::SearchGrant { .. },
            ) => {}
        }
    }
    // CR 702.34a: flashback lets a card be cast from its owner's graveyard.
    for &card in &st.zones.graveyards[p.index()] {
        // CR 702.146a. Disturb permits only this back-face cast. It
        // remains independent of any permission to cast the front.
        if st.card_def(card).layout == card_model::Layout::Transform
            && !castable_faces(st, card).contains(&1)
        {
            cast_with(st, p, card, 1, &mut opts);
        }
        if !elsewhere.contains(&card) {
            cast_with(st, p, card, 0, &mut opts);
            for face in castable_faces(st, card) {
                cast_with(st, p, card, face, &mut opts);
            }
        }
    }
    let mut available = Vec::new();
    let mut zones = Vec::new();
    let mut plot_top = false;
    // Share the original face-down position across all payment previews.
    let mut turn_up_board = None;
    let battlefield = crate::layers::view(st);
    for &source in &st.zones.battlefield {
        let c = &battlefield[&source];
        if c.controller != p {
            // CR 602.2. Only a printed permission opens an ability of
            // another player's permanent. Use the current layer-six set.
            for &ability in &c.abilities {
                ignore_search_option(
                    st,
                    p,
                    source,
                    ability,
                    st.catalog.ability(ability),
                    &mut opts,
                );
                if st.turn.active == p
                    && st.catalog.ability(ability).shared_exile()
                    && !st
                        .used_play_rules
                        .contains(&(source, st.catalog.printed_ability(ability)))
                {
                    zones.push((source, ability, card_model::ZoneSpell::SharedExile));
                }
                if matches!(
                    st.catalog.ability(ability),
                    AbilityDef::Activated {
                        timing: card_model::Timing::AnyPlayer | card_model::Timing::OpponentSorcery,
                        ..
                    }
                ) {
                    let option = OptionDesc::ActivateAbility { source, ability };
                    if !opts.contains(&option)
                        && can_begin(st, p, CastSource::Ability { source, ability })
                    {
                        opts.push(option);
                    }
                }
            }
            continue;
        }
        if st.object(source).face_down.is_some() {
            turn_up_options(st, p, source, &mut opts, &mut turn_up_board);
        } else if sorcery_timing(st, p)
            && let Some(card) = st.object(source).room(&st.catalog)
        {
            use crate::rooms::Door;
            for door in [Door::Left, Door::Right] {
                if st.object(source).doors.unlocked(door) {
                    continue;
                }
                if let Some(mana) = &st.catalog.get(card).face(door.face()).mana_cost {
                    let cost = special_cost(st, p, mana.clone(), SpecialCost::Unlock);
                    if super::cast::can_pay(st, p, source, &payment(cost.clone())) {
                        opts.push(OptionDesc::UnlockDoor {
                            object: source,
                            door,
                            cost,
                        });
                    }
                }
            }
        }
        for (ability, a) in abilities(st, source) {
            ignore_search_option(st, p, source, ability, a, &mut opts);
            if matches!(
                a,
                AbilityDef::PlayerRule {
                    rule: card_model::PlayerRule::PlotTop,
                    ..
                }
            ) {
                plot_top = true;
            }
            if let AbilityDef::PlayerRule {
                rule: card_model::PlayerRule::GraveyardPlay(kind),
                only_if,
                ..
            } = a
                && crate::triggers::condition_holds(st, only_if.as_ref(), p, source)
                && !st
                    .used_play_rules
                    .contains(&(source, st.catalog.printed_ability(ability)))
            {
                available.push((source, ability, *kind));
            }
            if let AbilityDef::PlayerRule {
                rule: card_model::PlayerRule::ZoneSpell(scope),
                only_if,
                ..
            } = a
                && (!a.shared_exile() || st.turn.active == p)
                && crate::triggers::condition_holds(st, only_if.as_ref(), p, source)
                && !st
                    .used_play_rules
                    .contains(&(source, st.catalog.printed_ability(ability)))
            {
                if matches!(scope, card_model::ZoneSpell::GraveyardPermanent { .. }) {
                    // Both use records spend this one permission.
                    available.push((source, ability, CardType::Land));
                }
                zones.push((source, ability, *scope));
            }
            let option = OptionDesc::ActivateAbility { source, ability };
            // An ability it was given twice is one thing to do.
            if matches!(a, AbilityDef::Activated { .. })
                && !opts.contains(&option)
                && can_begin(st, p, CastSource::Ability { source, ability })
            {
                opts.push(option);
            }
            if let Some(price) = a.activation_alternative() {
                let option = if price.energy > 0 {
                    OptionDesc::EnergyAlternative { source, ability }
                } else if a.equip_alternative().is_some() {
                    OptionDesc::EquipAlternative { source, ability }
                } else {
                    OptionDesc::TapAlternative { source, ability }
                };
                if !opts.contains(&option)
                    && super::cast::can_begin_route(
                        st,
                        p,
                        CastSource::Ability { source, ability },
                        None,
                        Permission::AlternateActivation,
                    )
                {
                    opts.push(option);
                }
            }
            if matches!(a, AbilityDef::Activated { equip: true, .. }) {
                let option = OptionDesc::EquipForZero { source, ability };
                if !opts.contains(&option)
                    && super::cast::can_begin_route(
                        st,
                        p,
                        CastSource::Ability { source, ability },
                        None,
                        Permission::FirstEquip,
                    )
                {
                    opts.push(option);
                }
            }
        }
    }
    // CR 611.2a,c (2026-11-06). A resolved allowance is independent
    // of the source. Copies can have the same source and ability.
    // Offer identical choices once, consuming just the oldest grant.
    for (effect, index, rule) in crate::effects::lasting_abilities(st) {
        // D-2228. Keep an increase local to the chosen permission.
        // A different permission can offer a different price.
        if p != effect.controller
            && let Some(opponent_more @ 1..) = rule.owner_exile_increase()
        {
            zone_spells(
                st,
                p,
                effect.source,
                effect.abilities[index],
                card_model::ZoneSpell::OwnedExile { opponent_more },
                &effect.objects,
                &mut opts,
            );
        }
        if effect.controller == p
            && let AbilityDef::PlayerRule {
                rule:
                    card_model::PlayerRule::ZoneSpell(
                        scope @ (card_model::ZoneSpell::GraveyardCreatureThisTurn
                        | card_model::ZoneSpell::GraveyardCreatureForage { .. }
                        | card_model::ZoneSpell::GraveyardCreatureFinality { .. }
                        | card_model::ZoneSpell::GraveyardTargetThisTurn { .. }
                        | card_model::ZoneSpell::RememberedGraveyardCard
                        | card_model::ZoneSpell::MilledThisTurn
                        | card_model::ZoneSpell::ExiledThisTurn { .. }
                        | card_model::ZoneSpell::ExiledArtifactWithAffinity { .. }
                        | card_model::ZoneSpell::AnyGraveyardSpellsThisTurn { .. }),
                    ),
                ..
            } = rule
        {
            let grant = (effect.source, effect.abilities[index], *scope);
            if matches!(
                scope,
                card_model::ZoneSpell::MilledThisTurn
                    | card_model::ZoneSpell::GraveyardTargetThisTurn { .. }
                    | card_model::ZoneSpell::RememberedGraveyardCard
                    | card_model::ZoneSpell::ExiledThisTurn { .. }
                    | card_model::ZoneSpell::ExiledArtifactWithAffinity { .. }
            ) {
                // D-879. Distinct triggers of one source remember
                // distinct objects and never share a use.
                zone_spells(st, p, grant.0, grant.1, *scope, &effect.objects, &mut opts);
            } else if !zones.contains(&grant) {
                zones.push(grant);
            }
        }
    }
    if plot_top && sorcery_timing(st, p) {
        top_plot_options(st, p, &mut opts);
    }
    graveyard_plays(st, p, &available, &mut opts);
    for (source, ability, scope) in zones {
        zone_spells(st, p, source, ability, scope, &[], &mut opts);
    }
    // CR 113.6: abilities that work from the hand (cycling, CR 702.29a) or the graveyard.
    let graveyard = &st.zones.graveyards[p.index()];
    // CR 602.2, 702.49d. Command-zone activations, including ninjutsu,
    // are independent of permissions or restrictions on casting a commander.
    let command = st
        .zones
        .command
        .iter()
        .filter(|id| st.object(**id).owner == p);
    let grant = st.turn.active == p && !hand.is_empty() && crate::players::grants_foretell(st, p);
    for &source in hand.iter().chain(graveyard).chain(command) {
        // CR 116.2h, 702.143a. The printed action remains available below.
        if grant
            && st.object(source).zone == Zone::Hand
            && !st.card_def(source).has_foretell()
            && !crate::players::is_land(st, source)
            && super::cast::can_pay(st, p, source, &foretell_payment())
        {
            opts.push(OptionDesc::Foretell { card: source });
        }
        for (ability, a) in abilities(st, source) {
            // CR 116.2h. Any priority on the player's own turn.
            if matches!(
                a,
                AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: card_model::AltKind::Foretell,
                    ..
                })
            ) && st.object(source).zone == Zone::Hand
                && st.turn.active == p
                && super::cast::can_pay(st, p, source, &foretell_payment())
            {
                opts.push(OptionDesc::Foretell { card: source });
            }
            // CR 702.170a. Plotting is independent of spell timing,
            // targets and prohibitions on casting.
            if let AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::Plot { mana },
                ..
            }) = a
                && st.object(source).zone == Zone::Hand
                && sorcery_timing(st, p)
            {
                let cost = special_cost(st, p, mana.clone(), SpecialCost::Plot);
                if super::cast::can_pay(st, p, source, &payment(cost.clone())) {
                    opts.push(OptionDesc::Plot { card: source, cost });
                }
            }
            // CR 702.62a,c. Only whether casting could *begin*. No
            // spell costs, targets or modes are chosen at this point.
            if let AbilityDef::Suspend { mana, .. } = a
                && st.object(source).zone == Zone::Hand
                && crate::players::may_begin_to_cast(
                    st,
                    p,
                    source,
                    0,
                    crate::players::CastTime::Priority,
                )
                && super::cast::can_pay(
                    st,
                    p,
                    source,
                    &card_model::Cost {
                        mana: Some(mana.clone()),
                        ..Default::default()
                    },
                )
            {
                opts.push(OptionDesc::Suspend {
                    card: source,
                    ability,
                });
            }
            let option = OptionDesc::ActivateAbility { source, ability };
            // An ability it was given twice is one thing to do.
            if matches!(a, AbilityDef::Activated { .. })
                && !opts.contains(&option)
                && can_begin(st, p, CastSource::Ability { source, ability })
            {
                opts.push(option);
            }
        }
    }
    opts.extend(super::mana::priority_options(st, p));
    opts
}

/// CR 702.170f. A printed plot cost and a granted one are alternatives.
/// The hand-only discount applies to neither when used here.
fn top_plot_options(st: &GameState, p: PlayerId, opts: &mut Vec<OptionDesc>) {
    let Some(card) = crate::players::library_top(st, p) else {
        return;
    };
    if st.object(card).face_down.is_some() || !crate::players::sees_library_top(st, p, p) {
        return;
    }
    let c = chars(st, card);
    if c.is(CardType::Land) {
        return;
    }
    let mut costs = Vec::new();
    // CR 107.3h, 118.6. X is zero. Missing is unpayable.
    if let Some(mut cost) = c.mana_cost {
        cost.symbols.retain(|s| *s != card_model::ManaSymbol::X);
        if cost.symbols.is_empty() {
            cost.symbols.push(card_model::ManaSymbol::Generic(0));
        }
        costs.push(cost);
    }
    let mut grants_mana = false;
    for id in c.abilities {
        match st.catalog.ability(id) {
            AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::Plot { mana },
                ..
            }) if !costs.contains(mana) => costs.push(mana.clone()),
            AbilityDef::Mana { .. } => grants_mana = true,
            _ => {}
        }
    }
    // A permanent can have mana abilities of the top card. It will
    // lose those before payment and cannot borrow the next card's yet.
    let mut preview;
    let payment_state = if grants_mana {
        preview = st.clone();
        execute(&mut preview, GameAction::HideTopForPlot(p));
        &preview
    } else {
        st
    };
    for cost in costs {
        if super::cast::can_pay(payment_state, p, card, &payment(cost.clone())) {
            opts.push(OptionDesc::Plot { card, cost });
        }
    }
}

/// The special action exiles before paying. A replacement can change
/// where the physical card went. Only that object can become plotted.
pub(super) fn pay_plot(
    st: &mut GameState,
    player: PlayerId,
    card: crate::CardInstanceId,
    cost: card_model::ManaCost,
) -> Flow {
    let Some(object) = st
        .objects
        .values()
        .find(|o| o.card_instance == card)
        .map(|o| o.id)
    else {
        if st.hidden_top.is_some() {
            execute(st, GameAction::RevealChangedTop);
        }
        return Flow::done();
    };
    Flow::Continue(vec![
        Frame::BecomePlotted { object },
        Frame::cast(CastFrame::payment(player, object, payment(cost), None)),
    ])
}

#[derive(Clone, Copy)]
enum SpecialCost {
    Plot,
    Unlock,
}

/// D-889, D-896. Quote and pay one adjusted price (CR 702.170a, 116.2m).
fn special_cost(
    st: &GameState,
    p: PlayerId,
    mut cost: card_model::ManaCost,
    action: SpecialCost,
) -> card_model::ManaCost {
    use card_model::ManaSymbol::Generic;
    let mut reduce = 0u32;
    let view = crate::layers::view(st);
    for id in &st.zones.battlefield {
        let c = &view[id];
        if c.controller != p {
            continue;
        }
        for ability in &c.abilities {
            if let (SpecialCost::Plot, AbilityDef::PlotReduction(n))
            | (SpecialCost::Unlock, AbilityDef::UnlockReduction(n)) =
                (action, st.catalog.ability(*ability))
            {
                reduce = reduce.saturating_add(*n);
            }
        }
    }
    if reduce > 0 {
        cost.symbols.retain_mut(|symbol| {
            if let Generic(n) = symbol {
                let take = reduce.min(*n);
                reduce -= take;
                *n -= take;
                *n != 0
            } else {
                true
            }
        });
        if cost.symbols.is_empty() {
            cost.symbols.push(Generic(0));
        }
    }
    cost
}

fn payment(cost: card_model::ManaCost) -> card_model::Cost {
    card_model::Cost {
        mana: Some(cost),
        ..Default::default()
    }
}

fn turn_up_options(
    st: &GameState,
    p: PlayerId,
    object: ObjectId,
    opts: &mut Vec<OptionDesc>,
    payment_board: &mut Option<Box<GameState>>,
) {
    if !crate::layers::can_turn_face_up(st, object) {
        return;
    }
    // CR 106.6. Price the special action in its original face-down
    // position, with the same continuation as an actual payment.
    let mut payable = |kind, cost: &card_model::Cost| {
        let board = payment_board.get_or_insert_with(|| Box::new(st.clone()));
        board.frames.push(Frame::TurnFaceUp {
            object,
            player: p,
            kind,
        });
        let ok = super::cast::can_pay(board, p, object, cost);
        board.frames.pop();
        ok
    };
    // CR 701.40b, 701.58b. This method inspects the physical card
    // independently of its abilities and any copy or type change.
    let o = st.object(object);
    if o.face_down
        .is_some_and(card_model::FaceDown::can_show_creature)
    {
        let card = st.catalog.get(o.card);
        if card.has_type(CardType::Instant) || card.has_type(CardType::Sorcery) {
            return;
        }
        if card.has_type(CardType::Creature)
            && let Some(mut cost) = card.mana_cost.clone()
        {
            // CR 107.3h. There is no choice of X here.
            for symbol in &mut cost.symbols {
                if *symbol == card_model::ManaSymbol::X {
                    *symbol = card_model::ManaSymbol::Generic(0);
                }
            }
            if payable(card_model::TurnUpKind::ManaCost, &payment(cost.clone())) {
                opts.push(OptionDesc::TurnFaceUp {
                    object,
                    kind: card_model::TurnUpKind::ManaCost,
                    cost,
                });
            }
        }
    }
    // CR 702.37e, 702.168d, 708.10. A copy or a continuous effect
    // removing abilities can change which cost the face-up object has.
    // Check payment in the real, still face-down position.
    let mut preview = st.clone();
    execute(&mut preview, GameAction::TurnFaceUp { object });
    for (_, a) in abilities(&preview, object) {
        if let AbilityDef::MorphSacrifice(cost) = a
            && payable(card_model::TurnUpKind::Morph, cost)
        {
            opts.push(OptionDesc::MorphSacrifice {
                object,
                cost: cost.clone(),
            });
        }
        if let AbilityDef::TurnUp { kind, cost } = a
            && payable(*kind, &payment(cost.clone()))
        {
            opts.push(OptionDesc::TurnFaceUp {
                object,
                kind: *kind,
                cost: cost.clone(),
            });
        }
    }
}

pub(super) fn turn_face_up(
    st: &mut GameState,
    object: ObjectId,
    player: PlayerId,
    kind: card_model::TurnUpKind,
) -> Flow {
    Flow::Continue(turn_up_frames(
        st,
        object,
        (kind == card_model::TurnUpKind::Megamorph).then_some(player),
    ))
}

/// CR 303.4k, 708.11. The restored face supplies the enchant
/// restriction and colors. Attaching this way does not target.
pub(super) fn turned_face_up(st: &mut GameState, object: ObjectId, input: Option<Input>) -> Flow {
    if let Some(answer) = input {
        if let Some(OptionDesc::Card { card }) = answer.picked_one()
            && let Some(frame) = super::AttachmentFrame::one(st, object, *card, false)
        {
            return Flow::then(frame);
        }
    } else if abilities(st, object).into_iter().any(|(_, a)| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: card_model::Replaces::ThisTurnsFaceUp,
                with: card_model::ReplaceWith::MayAttachOnTurnUp,
            }
        )
    }) {
        let options: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&card| {
                chars(st, card).is(CardType::Creature)
                    && crate::attach::may_attach(st, object, card)
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        if !options.is_empty() {
            return Flow::ask(
                Frame::TurnedFaceUp { object },
                crate::layers::controller_of(st, object),
                ChoiceKind::AuraHost,
                crate::decision::Primitive::PickN { min: 0, max: 1 },
                options,
            );
        }
    }
    crate::triggers::detect_turned_up(st, object);
    Flow::done()
}

/// CR 708.8, 708.11 (2026-11-06). Restore the visible face before
/// reading its replacement abilities. Complete the counter placement
/// before detecting turn-up triggers or resuming the parent effect.
pub(super) fn turn_up_frames(
    st: &mut GameState,
    object: ObjectId,
    megamorph: Option<PlayerId>,
) -> Vec<Frame> {
    if !crate::layers::can_turn_face_up(st, object) {
        return Vec::new();
    }
    execute(st, GameAction::TurnFaceUp { object });
    // CR 701.40g, 701.58g. Revealing an instant or sorcery leaves it face down.
    if st.object(object).face_down.is_some() {
        return Vec::new();
    }
    if let Some((ability, _)) = abilities(st, object).into_iter().find(|(_, a)| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: card_model::Replaces::ThisTurnsFaceUp,
                with: card_model::ReplaceWith::CopyUntilTurnedDown { .. }
            }
        )
    }) {
        return vec![Frame::CopyWhileTurningUp {
            object,
            megamorph,
            ability,
        }];
    }
    finish_turn_up(st, object, megamorph)
}

/// CR 708.11. Choose a model without targeting, then consider
/// turn-up effects of the copied permanent. No entry event occurs.
pub(super) fn copy_while_turning_up(
    st: &mut GameState,
    object: ObjectId,
    megamorph: Option<PlayerId>,
    ability: card_model::AbilityId,
    input: Option<Input>,
) -> Flow {
    let AbilityDef::Replacement {
        with: card_model::ReplaceWith::CopyUntilTurnedDown { of, except },
        ..
    } = st.catalog.ability(ability)
    else {
        unreachable!("turn-up copy replacement")
    };
    if let Some(answer) = input {
        if let Some(OptionDesc::Card { card }) = answer.picked_one() {
            let values = crate::copy::values(st, *card).with(ability.card, except);
            execute(st, GameAction::CopyWhileTurningUp { object, values });
        }
    } else {
        let player = crate::layers::controller_of(st, object);
        let options: Vec<_> = crate::layers::matching(st, of, object, player)
            .into_iter()
            .map(|card| OptionDesc::Card { card })
            .collect();
        if !options.is_empty() {
            return Flow::ask(
                Frame::CopyWhileTurningUp {
                    object,
                    megamorph,
                    ability,
                },
                player,
                ChoiceKind::ChooseCopyModel,
                crate::decision::Primitive::PickN { min: 0, max: 1 },
                options,
            );
        }
    }
    Flow::Continue(finish_turn_up(st, object, megamorph))
}

fn finish_turn_up(st: &mut GameState, object: ObjectId, megamorph: Option<PlayerId>) -> Vec<Frame> {
    let controller = crate::layers::controller_of(st, object);
    let mut count = u32::from(megamorph.is_some());
    for (_, ability) in abilities(st, object) {
        if let AbilityDef::Replacement {
            replaces: card_model::Replaces::ThisTurnsFaceUp,
            with: card_model::ReplaceWith::TurnUpCounters(n),
        } = ability
        {
            count = count.saturating_add(crate::layers::count_amount(st, n, object, controller));
        }
    }
    let mut frames = vec![Frame::TurnedFaceUp { object }];
    if count > 0 {
        frames.push(Frame::Apply(ApplyFrame::new(
            st,
            vec![Proposed::PutCounters {
                by: Some(megamorph.unwrap_or(controller)),
                from_effect: true,
                object,
                kind: card_model::CounterKind::PlusOne,
                count,
            }],
        )));
    }
    frames
}
