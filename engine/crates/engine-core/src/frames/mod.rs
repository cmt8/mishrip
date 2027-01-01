//! The continuation stack (D-002). Every point at which the engine can stop for a decision
//! is a variant here, holding its progress as plain serializable data. The driver pops the
//! top frame and runs it; a frame either continues (pushing follow-up frames, last = top)
//! or suspends (re-pushing itself with updated progress and returning a `PendingDecision`).
//!
//! Rules for frame code:
//! - A frame receives `Some(input)` only if it is the frame that suspended.
//! - All game mutation goes through `actions::execute`.
//! - Nothing that is needed after a suspension may live in a Rust local; put it in the frame.

pub(crate) mod altcost;
mod apply;
mod attachment;
pub use attachment::AttachmentFrame;
pub(crate) mod cast;
mod check;
mod combat;
mod mana;
mod priority;
mod put_triggers;
mod resolve;
mod setup;
mod sticker_split;
pub use sticker_split::StickerSplitFrame;
mod turn;

pub use apply::ApplyFrame;
#[cfg(feature = "test-support")]
pub(crate) use apply::perform;
pub use check::{CheckStage, StateCheckFrame};
pub use put_triggers::PutTriggersFrame;

pub use cast::{CastFrame, CastSource, CastStage};
pub use combat::{
    CombatDamageFrame, DeclarationAsk, DeclareAttackersFrame, DeclareBlockersFrame, InProgress,
};
pub(crate) use combat::{
    declaration_preview, in_progress, is_goaded, is_goaded_by, show_combat_rules,
};
pub use mana::{ManaFrame, ManaStage, PayGoal};
pub use priority::PriorityFrame;
pub(crate) use resolve::tracks_graveyard_partner;
pub use resolve::{ResolveFrame, Work};
pub use setup::{CompanionSetup, MulliganFrame, MulliganStage, SetupFrame};
pub use turn::{LimitedUntap, StepStage};

use crate::decision::{ChoiceKind, OptionDesc, PendingDecision, Primitive, Response};
use crate::ids::PlayerId;
use crate::state::GameState;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    /// CR 103: starting the game.
    Setup(SetupFrame),
    /// CR 103.5: mulligans.
    Mulligan(MulliganFrame),
    /// The turn driver for the current step (`GameState::turn.step`).
    Step(StepStage),
    /// CR 117: a player would receive priority.
    Priority(PriorityFrame),
    /// CR 601.2 / 602.2: casting a spell or activating an ability.
    Cast(Box<CastFrame>),
    /// CR 608: resolve the top object of the stack.
    Resolve(Box<ResolveFrame>),
    /// CR 508.1
    DeclareAttackers(DeclareAttackersFrame),
    /// CR 509.1
    DeclareBlockers(DeclareBlockersFrame),
    /// CR 510.1–510.2
    CombatDamage(CombatDamageFrame),
    /// CR 514.1
    CleanupDiscard {
        player: PlayerId,
    },
    /// CR 614–616: a batch of events through the replacement pipeline, then performed.
    Apply(ApplyFrame),
    /// CR 117.5 / 704.3: SBAs and triggers until neither happens.
    StateCheck(StateCheckFrame),
    /// CR 603.3: put waiting triggered abilities on the stack.
    PutTriggers(PutTriggersFrame),
    /// CR 605.3: activating a mana ability that needs more than a tap (D-066).
    Mana(Box<ManaFrame>),
    /// CR 605.4a: the types of mana triggered mana abilities add (D-102).
    ManaExtras(mana::ManaExtrasFrame),
    /// CR 116.2b. Resume the special action once payment finishes.
    TurnFaceUp {
        object: crate::ids::ObjectId,
        player: PlayerId,
        kind: card_model::TurnUpKind,
    },
    /// CR 708.11. The counter replacement, if any, has finished.
    TurnedFaceUp {
        object: crate::ids::ObjectId,
    },
    /// CR 116.2m. Finish the special action after mana payment.
    UnlockDoor {
        player: PlayerId,
        object: crate::ObjectId,
        door: crate::rooms::Door,
    },
    /// CR 702.170a. Resume on the new object after the zone change,
    /// then on that same object after any mana abilities.
    PayPlot {
        player: PlayerId,
        card: crate::CardInstanceId,
        cost: card_model::ManaCost,
    },
    BecomePlotted {
        object: crate::ObjectId,
    },
    /// CR 702.94a. Before another draw or instruction.
    RevealFirstDraw {
        player: PlayerId,
        card: crate::ObjectId,
    },
    /// CR 614.5. Replacements already fixed this count.
    Proliferate {
        player: PlayerId,
        times: u32,
    },
    /// CR 701.34a. The choice and any counter placements are complete.
    Proliferated {
        player: PlayerId,
        remaining: u32,
    },
    /// CR 404.3. Cards reaching this player's graveyard together.
    OrderMilled {
        player: PlayerId,
        cards: Vec<crate::ids::CardInstanceId>,
    },
    /// CR 502.3. Select the set without repeating phasing.
    LimitedUntap(Box<LimitedUntap>),
    /// CR 116.2g. After completing the payment.
    TakeCompanion {
        player: PlayerId,
    },
    /// CR 701.27i. Finish a transformation before offering a new
    /// decision (including an implicit, day/night transformation).
    AsTransforms {
        resume: Option<Box<(Frame, PendingDecision)>>,
    },
    /// CR 607.2d, 701.3. As an Equipment becomes attached.
    AsAttached(Box<AttachmentFrame>),
    /// CR 123.5c. Leave the stickers on just one component.
    SeparateStickers(Box<StickerSplitFrame>),
    /// CR 601.2h. Resume with the next independent cost only after
    /// completing every replacement for the previous sacrifice.
    SacrificeCosts {
        player: PlayerId,
        groups: Vec<Vec<crate::ids::ObjectId>>,
        order: bool,
    },
    /// CR 116.2d. Finish the special action after its payment.
    IgnoreSearchBan {
        player: PlayerId,
        source: crate::ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 708.11. The new face is visible, with its turn-up
    /// replacements and triggers still pending.
    CopyWhileTurningUp {
        object: crate::ObjectId,
        megamorph: Option<PlayerId>,
        ability: card_model::AbilityId,
    },
}

/// CR 101.4. Gather all simultaneous choices in APNAP order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Transforming {
    pub objects: Vec<crate::ids::ObjectId>,
    pub choices: Vec<(PlayerId, crate::ids::ObjectId, card_model::AbilityId)>,
    /// An as-transform choice can suspend an immediate day/night change.
    #[serde(default)]
    pub day_night_switch: bool,
}

crate::hash::serialize_with_extensions!(Transforming {
    fields: [objects, choices],
    added: [day_night_switch => *day_night_switch],
});

/// The validated answer to the decision a frame suspended on.
#[derive(Debug)]
pub(crate) struct Input {
    pub decision: PendingDecision,
    pub response: Response,
}

impl Input {
    /// Chosen options for a `PickN` decision, in the order given.
    pub fn picked(&self) -> Vec<&OptionDesc> {
        match &self.response {
            Response::Pick(idx) => idx.iter().map(|&i| &self.decision.options[i]).collect(),
            r => unreachable!("expected Pick, got {r:?} (validated earlier)"),
        }
    }

    /// The single chosen option of a `PickN { max: 1 }` decision, if any.
    pub fn picked_one(&self) -> Option<&OptionDesc> {
        self.picked().first().copied()
    }

    pub fn allocation(&self) -> &[u32] {
        match &self.response {
            Response::Allocate(v) => v,
            r => unreachable!("expected Allocate, got {r:?}"),
        }
    }

    pub fn order(&self) -> &[usize] {
        match &self.response {
            Response::Order(v) => v,
            r => unreachable!("expected Order, got {r:?}"),
        }
    }
}

pub(crate) enum Flow {
    /// Frame finished; push these (last = new top). Empty = just pop.
    Continue(Vec<Frame>),
    /// Re-push `Frame` and stop with this decision.
    Suspend(Box<Frame>, PendingDecision),
}

impl Flow {
    pub fn done() -> Flow {
        Flow::Continue(Vec::new())
    }

    pub fn then(f: Frame) -> Flow {
        Flow::Continue(vec![f])
    }

    pub fn ask(
        frame: Frame,
        player: PlayerId,
        kind: ChoiceKind,
        prim: Primitive,
        options: Vec<OptionDesc>,
    ) -> Flow {
        Flow::Suspend(
            Box::new(frame),
            PendingDecision {
                player,
                kind,
                prim,
                options,
            },
        )
    }

    /// Single-choice `PickN { min: 1, max: 1 }`.
    pub fn ask_one(
        frame: Frame,
        player: PlayerId,
        kind: ChoiceKind,
        options: Vec<OptionDesc>,
    ) -> Flow {
        Flow::ask(
            frame,
            player,
            kind,
            Primitive::PickN { min: 1, max: 1 },
            options,
        )
    }
}

impl Frame {
    /// Keep the choices for a cast off the stack of every smaller frame.
    pub(crate) fn cast(frame: CastFrame) -> Self {
        Self::Cast(Box::new(frame))
    }

    pub(crate) fn run(self, st: &mut GameState, input: Option<Input>) -> Flow {
        match self {
            Frame::Setup(f) => f.run(st, input),
            Frame::Mulligan(f) => f.run(st, input),
            Frame::Step(s) => s.run(st, input),
            Frame::LimitedUntap(untap) => (*untap).run(st, input),
            Frame::AsTransforms { resume } => {
                if let Some(answer) = input {
                    let Some(OptionDesc::Player { player }) = answer.picked_one() else {
                        unreachable!("validated opponent")
                    };
                    crate::actions::execute(
                        st,
                        crate::actions::GameAction::ChooseTransformOpponent { opponent: *player },
                    );
                }
                if let Some(batch) = &st.transforming {
                    let (player, source, _) = batch.choices[0];
                    let options = st
                        .apnap_order()
                        .into_iter()
                        .filter(|&p| p != player)
                        .map(|player| OptionDesc::Player { player })
                        .collect();
                    Flow::ask_one(
                        Frame::AsTransforms { resume },
                        player,
                        ChoiceKind::AsTransformsOpponent { source },
                        options,
                    )
                } else if let Some(resume) = resume {
                    let (frame, decision) = *resume;
                    Flow::Suspend(Box::new(frame), decision)
                } else {
                    Flow::done()
                }
            }
            Frame::IgnoreSearchBan {
                player,
                source,
                ability,
            } => {
                crate::actions::execute(
                    st,
                    crate::actions::GameAction::IgnoreSearchBan {
                        player,
                        source,
                        ability,
                    },
                );
                Flow::done()
            }
            Frame::TakeCompanion { player } => {
                crate::actions::execute(st, crate::actions::GameAction::TakeCompanion { player });
                Flow::done()
            }
            Frame::Priority(f) => f.run(st, input),
            Frame::Cast(f) => f.run(st, input),
            Frame::SacrificeCosts {
                player,
                groups,
                order,
            } => cast::sacrifice_costs(st, player, groups, order, input),
            Frame::Resolve(f) => (*f).run(st, input),
            Frame::DeclareAttackers(f) => f.run(st, input),
            Frame::DeclareBlockers(f) => f.run(st, input),
            Frame::CombatDamage(f) => f.run(st, input),
            Frame::CleanupDiscard { player } => turn::cleanup_discard(st, player, input),
            Frame::Apply(f) => f.run(st, input),
            Frame::AsAttached(f) => f.run(st, input),
            Frame::SeparateStickers(f) => f.run(st, input),
            Frame::StateCheck(f) => f.run(st, input),
            Frame::PutTriggers(f) => f.run(st, input),
            Frame::Mana(f) => (*f).run(st, input),
            Frame::ManaExtras(f) => f.run(st, input),
            Frame::TurnFaceUp {
                object,
                player,
                kind,
            } => priority::turn_face_up(st, object, player, kind),
            Frame::UnlockDoor {
                player,
                object,
                door,
            } => {
                crate::actions::execute(
                    st,
                    crate::actions::GameAction::UnlockDoor {
                        player,
                        object,
                        door,
                    },
                );
                Flow::done()
            }
            Frame::PayPlot { player, card, cost } => priority::pay_plot(st, player, card, cost),
            Frame::BecomePlotted { object } => {
                if st.hidden_top.is_some() {
                    crate::actions::execute(st, crate::actions::GameAction::RevealChangedTop);
                }
                if st
                    .objects
                    .get(&object)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Exile)
                {
                    crate::actions::execute(st, crate::actions::GameAction::MarkPlotted { object });
                }
                Flow::done()
            }
            Frame::RevealFirstDraw { player, card } => {
                apply::reveal_first_draw(st, player, card, input)
            }
            Frame::OrderMilled { player, cards } => apply::order_arrivals(st, player, cards, input),
            Frame::Proliferate { player, times } => apply::proliferate(st, player, times, input),
            Frame::Proliferated { player, remaining } => {
                crate::triggers::detect_proliferated(st, player);
                if remaining == 0 {
                    Flow::done()
                } else {
                    Flow::Continue(alloc::vec![Frame::Proliferate {
                        player,
                        times: remaining
                    }])
                }
            }
            Frame::CopyWhileTurningUp {
                object,
                megamorph,
                ability,
            } => priority::copy_while_turning_up(st, object, megamorph, ability, input),
            Frame::TurnedFaceUp { object } => priority::turned_face_up(st, object, input),
        }
    }
}
