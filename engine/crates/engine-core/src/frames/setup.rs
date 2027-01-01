//! Starting the game (CR 103 (2026-11-06)).

use super::{ApplyFrame, Flow, Frame, Input, StepStage};
use crate::actions::{GameAction, execute, move_object};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::events::Event;
use crate::ids::{ObjectId, PlayerId};
use crate::replacement::{MoveCause, Proposed};
use crate::state::GameState;
use crate::zones::{LibraryPosition, Zone};
use alloc::vec;
use alloc::vec::Vec;
use card_model::AbilityDef;
use serde::{Deserialize, Serialize};

/// D-1221. Private registration, discarded before the opening draw.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionSetup {
    pub(crate) registered: Vec<Option<card_model::CardDefId>>,
    pub(crate) commanders: Vec<ObjectId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetupFrame {
    Begin,
    /// CR 103.1: `chooser` decides who takes the first turn.
    AwaitStartingPlayer {
        chooser: PlayerId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        registration: Option<CompanionSetup>,
    },
    /// CR 103.6: after the last mulligan.
    StartFirstTurn,
    OpeningHand {
        player: PlayerId,
    },
    OpeningExile {
        player: PlayerId,
    },
    BeginWithCompanions(CompanionSetup),
    RevealCompanion {
        player: PlayerId,
        card: card_model::CardDefId,
        setup: CompanionSetup,
    },
    /// CR 728.4. Below the new game's opening decisions, above
    /// the first turn. Do not include cards exiled during setup.
    FinishRestart {
        cards: Vec<ObjectId>,
    },
    BeginAfterRestart,
}

impl SetupFrame {
    pub(super) fn restart(st: &mut GameState, starting: PlayerId, exempt: Vec<ObjectId>) -> Flow {
        execute(st, GameAction::Restart { starting, exempt });
        st.frames.push(Frame::Setup(Self::FinishRestart {
            cards: st.zones.exile.clone(),
        }));
        // CR 103.2b. An unused companion can be revealed again only
        // if the revised starting deck still meets its restriction.
        let mut registered = vec![None; st.num_players()];
        for seat in &st.players {
            let Some(card) = seat.outside_companion else {
                continue;
            };
            let player = seat.id;
            let library: Vec<_> = st.zones.libraries[player.index()]
                .iter()
                .map(|&id| st.object(id).card)
                .collect();
            let mut commanders = st
                .zones
                .command
                .iter()
                .map(|&id| st.object(id))
                .filter(|o| o.owner == player)
                .map(|o| o.card);
            let deck = card_model::deck::StartingDeck {
                library: &library,
                commander: commanders.next(),
                partner: commanders.next(),
                companion: Some(card),
            };
            if deck.can_reveal_companion(&st.catalog, st.config.format == crate::Format::Commander)
            {
                registered[player.index()] = Some(card);
            }
        }
        let registration = registered
            .iter()
            .any(Option::is_some)
            .then_some(CompanionSetup {
                registered,
                commanders: Vec::new(),
            });
        Self::reveal_or_deal(st, registration)
    }

    fn reveal_or_deal(st: &mut GameState, registration: Option<CompanionSetup>) -> Flow {
        let order = st.turn_order_from(st.turn.starting_player.expect("starting player"));
        if let Some(mut setup) = registration {
            // CR 101.4b, 101.4e, 103.2b. Only the chooser sees the
            // unconfirmed card. Earlier reveals are public.
            for &player in &order {
                if let Some(card) = setup
                    .registered
                    .get_mut(player.index())
                    .and_then(Option::take)
                {
                    return Flow::ask_one(
                        Frame::Setup(Self::RevealCompanion {
                            player,
                            card,
                            setup,
                        }),
                        player,
                        ChoiceKind::ChooseCompanion,
                        vec![
                            OptionDesc::RevealCompanion {
                                name: st.catalog.get(card).name.clone(),
                            },
                            OptionDesc::Decline,
                        ],
                    );
                }
            }
            if !setup.commanders.is_empty() {
                execute(st, GameAction::SetAsideCommanders(setup.commanders));
            }
        }
        // CR 103.2d. With no registered sheets the random stream is unchanged.
        for &player in &order {
            if st.config.name_sticker_sheets.contains_key(&player) {
                execute(st, GameAction::RevealStickerSheets { player });
            }
        }
        // CR 103.3: each player shuffles their deck.
        for &p in &order {
            execute(st, GameAction::Shuffle { player: p });
        }
        // CR 103.4: starting life was set by `new_game` from the config.
        // CR 103.5: each player draws their starting hand.
        for &p in &order {
            draw_n(st, p, st.config.starting_hand_size);
        }
        let n = st.num_players();
        Flow::Continue(vec![
            Frame::Setup(SetupFrame::StartFirstTurn),
            Frame::Mulligan(MulliganFrame {
                order,
                kept: vec![false; n],
                mulligans: vec![0; n],
                stage: MulliganStage::Declare {
                    next: 0,
                    taking: Vec::new(),
                },
            }),
        ])
    }

    pub(crate) fn run(self, st: &mut GameState, input: Option<Input>) -> Flow {
        match self {
            SetupFrame::Begin | SetupFrame::BeginWithCompanions(_) => {
                let registration = if let SetupFrame::BeginWithCompanions(setup) = self {
                    Some(setup)
                } else {
                    None
                };
                st.emit(Event::GameStarted {
                    seed: st.seed,
                    num_players: st.num_players() as u8,
                });
                // CR 103.1: "any mutually agreeable method (flipping a coin, rolling dice…)".
                let chooser = PlayerId(st.rng.below(st.num_players() as u64) as u8);
                let options = (0..st.num_players())
                    .map(|i| OptionDesc::Player {
                        player: PlayerId(i as u8),
                    })
                    .collect();
                Flow::ask_one(
                    Frame::Setup(SetupFrame::AwaitStartingPlayer {
                        chooser,
                        registration,
                    }),
                    chooser,
                    ChoiceKind::ChooseStartingPlayer,
                    options,
                )
            }
            SetupFrame::RevealCompanion {
                player,
                card,
                setup,
            } => {
                if matches!(
                    input.expect("companion choice").picked_one(),
                    Some(OptionDesc::RevealCompanion { .. })
                ) {
                    execute(st, GameAction::RevealCompanion { player, card });
                }
                Self::reveal_or_deal(st, Some(setup))
            }
            SetupFrame::AwaitStartingPlayer {
                chooser,
                registration,
            } => {
                let input = input.expect("starting player decision");
                let Some(OptionDesc::Player { player: starting }) = input.picked_one().cloned()
                else {
                    unreachable!()
                };
                st.turn.starting_player = Some(starting);
                st.emit(Event::StartingPlayerChosen { chooser, starting });
                Self::reveal_or_deal(st, registration)
            }
            SetupFrame::BeginAfterRestart => begin_turn(st),
            SetupFrame::FinishRestart { cards } => {
                // CR 728.4. It is still the original instruction.
                // Replacements may ask questions. No priority or state
                // checks intervene before the first turn.
                let moves: Vec<_> = cards
                    .into_iter()
                    .filter(|id| st.zones.exile.contains(id))
                    .map(|id| {
                        let mut event = Proposed::moving(id, Zone::Battlefield, MoveCause::Rule);
                        if let Proposed::Move { controller, .. } = &mut event {
                            *controller = st.turn.starting_player;
                        }
                        event
                    })
                    .collect();
                if moves.is_empty() {
                    return begin_turn(st);
                }
                Flow::Continue(vec![
                    Frame::Setup(Self::BeginAfterRestart),
                    Frame::Apply(ApplyFrame::new(st, moves)),
                ])
            }
            SetupFrame::StartFirstTurn => {
                // CR 103.6, 400.2. The catalog is public, the contents of
                // decks and hands aren't. If the format allows an action,
                // ask every seat, including seats that can only decline.
                if st
                    .catalog
                    .defs
                    .iter()
                    .any(|c| c.abilities.iter().any(AbilityDef::opening_action))
                {
                    Flow::then(Frame::Setup(SetupFrame::OpeningHand {
                        player: st.turn.starting_player.expect("starting player"),
                    }))
                } else {
                    begin(st)
                }
            }
            SetupFrame::OpeningHand { player } => {
                let Some(input) = input else {
                    let mut options: Vec<_> = st.zones.hands[player.index()]
                        .iter()
                        .copied()
                        .filter(|&card| opening_action(st, player, card).is_some())
                        .map(|card| OptionDesc::Card { card })
                        .collect();
                    options.push(OptionDesc::Decline);
                    return Flow::ask_one(
                        Frame::Setup(self),
                        player,
                        ChoiceKind::OpeningHand,
                        options,
                    );
                };
                let Some(&OptionDesc::Card { card }) = input.picked_one() else {
                    let next = st.next_in_turn_order(player);
                    return if Some(next) == st.turn.starting_player {
                        begin(st)
                    } else {
                        Flow::then(Frame::Setup(SetupFrame::OpeningHand { player: next }))
                    };
                };
                let mut frames = vec![Frame::Setup(self)];
                if let Some(&AbilityDef::RevealOpening { trigger }) =
                    opening_action(st, player, card)
                {
                    let source_card = st.object(card).card;
                    st.emit(Event::Revealed {
                        player,
                        cards: vec![card],
                    });
                    let delayed = crate::effects::Delayed {
                        subject_lki: None,
                        id: 0,
                        ability: card_model::AbilityId::granted(source_card, trigger),
                        source: card,
                        source_card,
                        source_lki: Some(crate::layers::chars(st, card)),
                        controller: player,
                        facts: Default::default(),
                        objects: Vec::new(),
                        every_time: false,
                        from_turn: st.turn.turn_number,
                        until_turn: None,
                        until_end_of_combat: false,
                        until_your_turn: false,
                        through_next_turn_of: None,
                    };
                    execute(st, GameAction::AddDelayed { delayed });
                    return Flow::Continue(frames);
                }
                let mut enter = Proposed::moving(card, Zone::Battlefield, MoveCause::Rule);
                if let Some(AbilityDef::BeginOnBattlefield {
                    counter_then_exile: Some(kind),
                    ..
                }) = opening_action(st, player, card)
                    && let Proposed::Move { counters, .. } = &mut enter
                {
                    // CR 122.6. This is part of entering. Only the exile
                    // waits until the entry has finished.
                    counters.push((*kind, 1));
                    frames.push(Frame::Setup(SetupFrame::OpeningExile { player }));
                }
                frames.push(Frame::Apply(ApplyFrame::new(st, vec![enter])));
                Flow::Continue(frames)
            }
            SetupFrame::OpeningExile { player } => {
                let Some(input) = input else {
                    let hand = &st.zones.hands[player.index()];
                    if hand.is_empty() {
                        return Flow::done();
                    }
                    let options = hand.iter().map(|&card| OptionDesc::Card { card }).collect();
                    return Flow::ask_one(
                        Frame::Setup(self),
                        player,
                        ChoiceKind::OpeningExile,
                        options,
                    );
                };
                let Some(&OptionDesc::Card { card }) = input.picked_one() else {
                    unreachable!()
                };
                Flow::then(Frame::Apply(ApplyFrame::new(
                    st,
                    vec![Proposed::moving(card, Zone::Exile, MoveCause::Rule)],
                )))
            }
        }
    }
}

fn opening_action(st: &GameState, player: PlayerId, card: ObjectId) -> Option<&AbilityDef> {
    crate::layers::abilities(st, card)
        .into_iter()
        .find_map(|(_, a)| match a {
            AbilityDef::RevealOpening { .. } if !st.opening_reveals().any(|c| c == card) => Some(a),
            AbilityDef::BeginOnBattlefield { not_first, .. }
                if !*not_first || Some(player) != st.turn.starting_player =>
            {
                Some(a)
            }
            _ => None,
        })
}

/// CR 103.8 (2026-11-06).
fn begin(st: &mut GameState) -> Flow {
    // CR 103.6b. The one-shot triggers outlive their public reveals.
    let cards: Vec<_> = st.opening_reveals().collect();
    if !cards.is_empty() {
        st.emit(Event::NoLongerRevealed { cards });
    }
    if matches!(
        st.frames.last(),
        Some(Frame::Setup(SetupFrame::FinishRestart { .. }))
    ) {
        return Flow::done();
    }
    begin_turn(st)
}

fn begin_turn(st: &mut GameState) -> Flow {
    let starting = st.turn.starting_player.expect("starting player");
    super::turn::begin_turn(st, starting);
    Flow::then(Frame::Step(StepStage::Begin))
}

fn draw_n(st: &mut GameState, p: PlayerId, n: u32) {
    for _ in 0..n {
        execute(st, GameAction::Draw { player: p });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganFrame {
    /// Turn order beginning with the starting player.
    pub order: Vec<PlayerId>,
    /// By seat.
    pub kept: Vec<bool>,
    /// Mulligans taken, by seat.
    pub mulligans: Vec<u32>,
    pub stage: MulliganStage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MulliganStage {
    /// Declarations in turn order; `taking` collects players who declared a mulligan.
    Declare { next: usize, taking: Vec<PlayerId> },
    /// Each mulliganing player (in turn order) chooses cards to put on the bottom.
    Bottom { taking: Vec<PlayerId>, next: usize },
    /// …and then orders them (only when two or more).
    BottomOrder {
        taking: Vec<PlayerId>,
        next: usize,
        cards: Vec<ObjectId>,
    },
}

impl MulliganFrame {
    /// Mulligans that count toward the bottom count / mulligan limit (CR 103.5c).
    fn counted(&self, st: &GameState, p: PlayerId) -> u32 {
        let m = self.mulligans[p.index()];
        if st.began_multiplayer() {
            m.saturating_sub(1)
        } else {
            m
        }
    }

    /// CR 103.5: "A player can take mulligans until their opening hand would be zero cards,
    /// after which they may not take further mulligans."
    fn may_mulligan(&self, st: &GameState, p: PlayerId) -> bool {
        self.counted(st, p) < st.config.starting_hand_size
    }

    pub(crate) fn run(mut self, st: &mut GameState, mut input: Option<Input>) -> Flow {
        loop {
            match core::mem::replace(
                &mut self.stage,
                MulliganStage::Declare {
                    next: 0,
                    taking: Vec::new(),
                },
            ) {
                MulliganStage::Declare {
                    mut next,
                    mut taking,
                } => {
                    if let Some(inp) = input.take() {
                        let p = self.order[next];
                        let mulligan = matches!(inp.picked_one(), Some(OptionDesc::Mulligan));
                        st.emit(Event::MulliganDeclared {
                            player: p,
                            mulligan,
                        });
                        if mulligan {
                            taking.push(p);
                        } else {
                            self.kept[p.index()] = true;
                        }
                        next += 1;
                    }
                    // First the starting player declares, then each other player in turn order.
                    while next < self.order.len() {
                        let p = self.order[next];
                        if self.kept[p.index()] {
                            next += 1;
                        } else if !self.may_mulligan(st, p) {
                            self.kept[p.index()] = true;
                            next += 1;
                        } else {
                            self.stage = MulliganStage::Declare { next, taking };
                            return Flow::ask_one(
                                Frame::Mulligan(self),
                                p,
                                ChoiceKind::Mulligan,
                                vec![OptionDesc::Keep, OptionDesc::Mulligan],
                            );
                        }
                    }
                    if taking.is_empty() {
                        // No player took a mulligan: the process is complete.
                        return Flow::done();
                    }
                    // All players who decided to take mulligans do so at the same time.
                    for &p in &taking {
                        for card in st.zones.hands[p.index()].clone() {
                            move_object(st, card, Zone::Library, LibraryPosition::Top, None);
                        }
                        execute(st, GameAction::Shuffle { player: p });
                        draw_n(st, p, st.config.starting_hand_size);
                        self.mulligans[p.index()] += 1;
                    }
                    self.stage = MulliganStage::Bottom { taking, next: 0 };
                }
                MulliganStage::Bottom { taking, mut next } => {
                    if let Some(inp) = input.take() {
                        let cards: Vec<ObjectId> = inp
                            .picked()
                            .into_iter()
                            .map(|o| match o {
                                OptionDesc::Card { card } => *card,
                                _ => unreachable!(),
                            })
                            .collect();
                        if cards.len() >= 2 {
                            let p = taking[next];
                            let options = cards
                                .iter()
                                .map(|&card| OptionDesc::Card { card })
                                .collect();
                            self.stage = MulliganStage::BottomOrder {
                                taking,
                                next,
                                cards,
                            };
                            return Flow::ask(
                                Frame::Mulligan(self),
                                p,
                                ChoiceKind::MulliganBottom,
                                Primitive::Order,
                                options,
                            );
                        }
                        put_on_bottom(st, &cards);
                        next += 1;
                    }
                    while next < taking.len() {
                        let p = taking[next];
                        let n = self.counted(st, p) as usize;
                        let hand = st.zones.hands[p.index()].clone();
                        let n = n.min(hand.len());
                        if n == 0 {
                            next += 1;
                            continue;
                        }
                        self.stage = MulliganStage::Bottom { taking, next };
                        let options = hand
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect();
                        return Flow::ask(
                            Frame::Mulligan(self),
                            p,
                            ChoiceKind::MulliganBottom,
                            Primitive::PickN { min: n, max: n },
                            options,
                        );
                    }
                    // Repeat the declaration round until no player takes a mulligan.
                    self.stage = MulliganStage::Declare {
                        next: 0,
                        taking: Vec::new(),
                    };
                }
                MulliganStage::BottomOrder {
                    taking,
                    next,
                    cards,
                } => {
                    let inp = input.take().expect("bottom order decision");
                    let ordered: Vec<ObjectId> = inp.order().iter().map(|&i| cards[i]).collect();
                    put_on_bottom(st, &ordered);
                    self.stage = MulliganStage::Bottom {
                        taking,
                        next: next + 1,
                    };
                }
            }
        }
    }
}

/// Put cards on the bottom one at a time in the given order: the last one ends up bottom-most.
fn put_on_bottom(st: &mut GameState, cards: &[ObjectId]) {
    for &c in cards {
        move_object(st, c, Zone::Library, LibraryPosition::Bottom, None);
    }
}
