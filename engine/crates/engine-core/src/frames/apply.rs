//! The replacement pipeline as a frame (D-024): a batch of proposed events goes through
//! CR 614–616, suspending for `ChooseReplacement` when the affected player must choose,
//! and is then performed simultaneously. Text: docs/rules-notes/614-616-replacement-prevention.md.

mod answers;
mod commit;
mod copy_pair;
mod draws;
mod entry;
mod graveyards;
mod orders;
mod perform;
mod prevention;
mod replacements;

use draws::dredge_options;
pub(super) use draws::reveal_first_draw;
use entry::{defender_options, no_host, place_attacker, set_host, token_entries};
pub(crate) use perform::perform;

use super::{Flow, Frame, Input};
use crate::actions::{GameAction, execute};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::events::DamageTarget;
use crate::events::Event;
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{chars, controller_of};
use crate::replacement::{
    MoveCause, Pending, Proposed, RepKey, affected_player, applicable, apply, apply_chosen,
    entry_choice, prevent, unpreventable,
};
use crate::stack::Target;
use crate::state::GameState;
use crate::triggers::{CounterPlacement, Departures, Lki, detect_events, snapshot};
use crate::turn::Step;
use crate::zones::Zone;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use card_model::CounterKind;
pub(super) use graveyards::order_arrivals;
use serde::{Deserialize, Serialize};

/// D-997, D-2467. Counter prohibitions on permanents don't
/// affect cards in exile. CR 111.6 excludes exiled tokens.
pub(super) fn can_place_counter(st: &GameState, object: ObjectId, kind: CounterKind) -> bool {
    if let Some(o) = st.objects.get(&object)
        && o.zone == Zone::Exile
    {
        return crate::copy::is_card(o);
    }
    crate::layers::can_put_counters(st, object, kind)
}

/// CR 701.34a. Perform one selection and all its counter placements
/// before offering the next. No eligible objects means no subsequent
/// selection can have any effect either.
pub(super) fn proliferate(
    st: &GameState,
    player: PlayerId,
    times: u32,
    input: Option<Input>,
) -> Flow {
    if times == 0 || !st.in_game(player) {
        return Flow::done();
    }
    let done = Frame::Proliferated {
        player,
        remaining: times - 1,
    };
    if let Some(inp) = input {
        let controller = player;
        // One event: another counter of each kind on each one, at once
        // (CR 701.34a: permanents and players).
        let mut events: Vec<Proposed> = Vec::new();
        for o in inp.picked() {
            match *o {
                OptionDesc::Card { card: object } if st.objects.contains_key(&object) => {
                    events.extend(
                        st.object(object)
                            .counters
                            .iter()
                            .filter(|(_, n)| **n > 0)
                            .map(|(&kind, _)| Proposed::PutCounters {
                                from_effect: true,
                                by: Some(controller),
                                object,
                                kind,
                                count: 1,
                            }),
                    );
                }
                OptionDesc::Player { player } if st.in_game(player) => {
                    events.extend(
                        st.player(player)
                            .counters
                            .iter()
                            .filter(|(_, n)| **n > 0)
                            .map(|(&kind, _)| Proposed::PlayerCounters {
                                by: Some(controller),
                                player,
                                kind,
                                count: 1,
                            }),
                    );
                }
                _ => {}
            }
        }

        // D-1088. Detect the event after all counter replacements.
        let mut frames = vec![done];
        if !events.is_empty() {
            frames.push(Frame::Apply(ApplyFrame::new(st, events)));
        }
        return Flow::Continue(frames);
    }
    // Permanents in timestamp order, then players in seat order
    // (CLAUDE.md invariant 5).
    let options: Vec<OptionDesc> = st
        .zones
        .battlefield
        .iter()
        .copied()
        .filter(|o| st.object(*o).counters.values().any(|n| *n > 0))
        .map(|card| OptionDesc::Card { card })
        .chain(
            st.players
                .iter()
                .filter(|p| !p.has_lost && p.counters.values().any(|n| *n > 0))
                .map(|p| OptionDesc::Player { player: p.id }),
        )
        .collect();

    if options.is_empty() {
        return Flow::Continue(vec![done]);
    }
    let max = options.len();
    Flow::ask(
        Frame::Proliferate { player, times },
        player,
        ChoiceKind::Proliferate,
        Primitive::PickN { min: 0, max },
        options,
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ComponentOrder {
    object: ObjectId,
    zone: Zone,
    instances: Vec<crate::CardInstanceId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ApplyFrame {
    /// Events still being modified; the front one is in progress.
    pub queue: Vec<Pending>,
    /// Fully modified events, performed together at the end.
    pub ready: Vec<Proposed>,
    /// CR 120.4c. Damage events in ready whose life-loss result
    /// is prohibited or goes through its own replacements in this batch.
    #[serde(default)]
    pub damage_losses: Vec<u32>,
    /// CR 400.6. A simultaneous SBA may also move these permanents.
    #[serde(default)]
    loss_exiles: Vec<ObjectId>,
    /// CR 607.2b. Source and replacement ability for a move
    /// redirected to exile. Keep the move's cause intact.
    #[serde(default)]
    pub exile_links: Vec<(ObjectId, ObjectId, card_model::AbilityId)>,
    /// An effect applying to the front event that waits for its controller's choice
    /// (CR 614.12a: "as this enters, you may pay 2 life").
    #[serde(default)]
    pub choosing: Option<RepKey>,
    /// CR 707.9e. Additional counters for the front event only.
    #[serde(default)]
    pub copy_counters: Option<alloc::boxed::Box<card_model::CopyCounters>>,
    /// CR 614.5, 616.1c. All entrants in this batch share the
    /// replacement. Finish it before the next entry, even in one spell.
    #[serde(default)]
    entry_copies: Option<alloc::boxed::Box<[u32]>>,
    /// D-372. Each accepted temporary entry copy and the values it
    /// replaced, keyed by event position, just like entry choices below.
    #[serde(default)]
    pub copy_restores: BTreeMap<u32, Option<alloc::boxed::Box<crate::copy::Copiable>>>,
    /// D-1879. Retain the chosen permanent until its copy has
    /// entered. The reference belongs to the trigger alone.
    #[serde(default)]
    copy_origins: Vec<CopyOrigin>,
    /// What was chosen for the permanents entering in this batch ("as this enters, choose
    /// a creature type", CR 614.12a), by the place its event will have in `ready` (the front
    /// event is the next to be ready; a token has no object yet): each new permanent has its
    /// choice from the moment it is on the battlefield.
    #[serde(default)]
    pub chosen: Vec<(u32, PlayerId, card_model::Chosen)>,
    /// CR 310.9. Match each designation to its actual arrival.
    #[serde(default)]
    protectors: Vec<(u32, PlayerId)>,
    /// The front event puts a copy of an Aura onto the battlefield, and its controller is
    /// choosing what it enchants (CR 303.4f).
    #[serde(default)]
    pub aura_host: bool,
    /// Permanents that entered attacking in this batch (CR 508.4) and have not been put in
    /// combat yet: their controller chooses what each attacks, first to last.
    #[serde(default)]
    pub attackers: Vec<ObjectId>,
    /// CR 508.4. Restricted defenders for individual tokens.
    #[serde(default)]
    pub defenders: Vec<(ObjectId, Vec<PlayerId>)>,
    /// CR 508.4. These assignments exclude planeswalkers.
    #[serde(default)]
    pub players_only: Vec<ObjectId>,
    /// CR 508.4. These assignments may include planeswalkers
    /// but must exclude battles even when protected by the defender.
    #[serde(default)]
    no_battles: Vec<ObjectId>,
    /// The first of `attackers` is waiting for its controller's choice of defender.
    #[serde(default)]
    pub choosing_defender: bool,
    /// CR 615.6–7. Player totals survive replacement ordering and
    /// finite shield allocation decisions in the same damage batch.
    #[serde(default)]
    prevented: BTreeMap<PlayerId, u32>,
    /// CR 615.5. Do the rest of these prevention effects after the
    /// damage and its results, before priority or state-based actions.
    #[serde(default)]
    after: Vec<PreventionAction>,
    /// CR 404.3, 701.17. Graveyard candidates, in APNAP order.
    /// CR 401.4. Append the private orders of cards discarded
    /// onto libraries after all replacements finish. Only those
    /// cards came from a hand. Keep the existing save format.
    #[serde(default, rename = "mill_orders")]
    zone_orders: Vec<(PlayerId, Vec<crate::ids::CardInstanceId>)>,
    /// The spell or activation and the one card being discarded.
    /// A replacement choice can suspend before its destination is known.
    #[serde(default)]
    pub(super) discard_cost: Option<(ObjectId, ObjectId)>,
    /// CR 701.70. This discard alone can produce a recruit.
    #[serde(default)]
    pub(super) recruit: Option<alloc::boxed::Box<(ObjectId, usize)>>,
    /// D-1325. Only merged departures need these additional orders.
    #[serde(default)]
    component_orders: Option<alloc::boxed::Box<[ComponentOrder]>>,
    /// CR 120.4. Count only the damage in this batch.
    #[serde(default)]
    pub(super) gain_dealt: Option<PlayerId>,
    /// CR 120.4. Record only the permanents dealt damage in this batch.
    #[serde(default)]
    pub(super) note_damaged: bool,
    /// D-2100. An additional action on one unreplaced draw.
    #[serde(default)]
    pub(super) reveal_draw_for_attacker: bool,
    /// CR 121.6c. Track an original draw for the room trigger.
    #[serde(default)]
    pub(super) draw_for_room: bool,
    /// CR 120.10. Set only on the damage batch directly above a
    /// resolving instruction. Nested prevention events are separate.
    #[serde(default)]
    pub(super) excess: Option<ExcessFor>,
    /// CR 400.7. Paid cards awaiting their new exile identities.
    #[serde(default)]
    exiling_pair: Option<[crate::CardInstanceId; 2]>,
    /// CR 611.2a. Keep interleaved copy durations in application order.
    #[serde(default)]
    timed_entry_copies: Vec<TimedEntryCopy>,
}

// D-2569, D-2614. Only suspended new decisions need new fields. Preserve
// the original order, skipped-field markers and historical mill_orders key.
crate::hash::serialize_with_extensions!(ApplyFrame {
    fields: [
        queue,
        ready,
        damage_losses => !damage_losses.is_empty(),
        loss_exiles => !loss_exiles.is_empty(),
        exile_links => !exile_links.is_empty(),
        choosing => choosing.is_some(),
        copy_counters => copy_counters.is_some(),
        entry_copies => entry_copies.is_some(),
        copy_restores => !copy_restores.is_empty(),
        copy_origins => !copy_origins.is_empty(),
        chosen => !chosen.is_empty(),
        protectors => !protectors.is_empty(),
        aura_host => *aura_host,
        attackers => !attackers.is_empty(),
        defenders => !defenders.is_empty(),
        players_only => !players_only.is_empty(),
        no_battles => !no_battles.is_empty(),
        choosing_defender => *choosing_defender,
        prevented => !prevented.is_empty(),
        after => !after.is_empty(),
        zone_orders as "mill_orders" => !zone_orders.is_empty(),
        discard_cost => discard_cost.is_some(),
        recruit => recruit.is_some(),
        component_orders => component_orders.is_some(),
        gain_dealt => gain_dealt.is_some(),
        note_damaged => *note_damaged,
        reveal_draw_for_attacker => *reveal_draw_for_attacker,
        draw_for_room => *draw_for_room,
        excess => excess.is_some(),
    ],
    added: [
        exiling_pair => exiling_pair.is_some(),
        timed_entry_copies => !timed_entry_copies.is_empty(),
    ],
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum ExcessFor {
    All,
    Only(ObjectId),
}

impl ExcessFor {
    /// CR 120.4, 120.10. This is the final batch after replacements
    /// and prevention, before results alter toughness, marks or loyalty.
    fn amounts(
        self,
        st: &GameState,
        events: &[Proposed],
        mut record: impl FnMut(PlayerId),
    ) -> BTreeMap<ObjectId, u32> {
        let mut totals = BTreeMap::<ObjectId, (u32, bool)>::new();
        for event in events {
            if let Proposed::Damage {
                target: DamageTarget::Object(id),
                amount,
                deathtouch,
                ..
            } = event
                && *amount > 0
                && !matches!(self,Self::Only(other) if other!=*id)
            {
                let (total, touch) = totals.entry(*id).or_default();
                *total = total.saturating_add(*amount);
                *touch |= *deathtouch;
            }
        }
        totals
            .into_iter()
            .filter_map(|(id, (amount, touch))| {
                let (excess, player) = crate::actions::permanent_excess(st, id, amount, touch)?;
                if let Some(controller) = player {
                    record(controller);
                }
                Some((id, excess))
            })
            .collect()
    }
}

// D-491. Preserve prior saves of a queued prevention effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum PreventionAction {
    Other(AfterDamage),
    Reflected {
        damage: alloc::boxed::Box<Proposed>,
    },
    /// D-1663. A choice already made, before all transfers happen.
    Transfer {
        change: (ObjectId, PlayerId),
    },
    /// D-1702. Measure the actual removal once its batch completes.
    Radiate {
        object: ObjectId,
        kind: CounterKind,
        before: u32,
        controller: PlayerId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AfterDamage {
    key: RepKey,
    controller: PlayerId,
    dealer: ObjectId,
    target: DamageTarget,
    amount: u32,
    effect: card_model::AfterPrevention,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CopyOrigin {
    place: u32,
    original: ObjectId,
    controller: PlayerId,
    trigger: card_model::AbilityId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct TimedEntryCopy {
    place: u32,
    prior: Option<alloc::boxed::Box<crate::copy::Copiable>>,
    until_turned_down: bool,
}

/// Choices as permanents enter, indexed by their event in the batch.
#[derive(Default)]
pub(crate) struct EntryDecisions<'a> {
    attachments: &'a [(u32, PlayerId, crate::objects::LinkedChoice)],
    sticker_recipients: Option<&'a BTreeMap<ObjectId, crate::CardInstanceId>>,
    timed_entry_copies: &'a [TimedEntryCopy],
    copy_origins: &'a [CopyOrigin],
    chosen: &'a [(u32, PlayerId, card_model::Chosen)],
    protectors: &'a [(u32, PlayerId)],
    discard_order: &'a [(PlayerId, Vec<crate::CardInstanceId>)],
    component_orders: &'a [ComponentOrder],
}

/// CR 508.4. Which kinds of defenders the instruction permits.
pub(crate) enum DefenderLimit {
    Any,
    Players,
    PlayersOrWalkers,
}

fn replacement_option(key: RepKey) -> OptionDesc {
    match key {
        RepKey::Static {
            source,
            ability,
            nth,
        } => OptionDesc::Replacement {
            source,
            ability,
            nth,
        },
        RepKey::Shield(id) | RepKey::Reflect(id) => OptionDesc::Shield { id },
        RepKey::Lasting { id, index } => OptionDesc::Lasting { id, index },
        RepKey::CommanderReturn => OptionDesc::Accept,
        RepKey::ResolveAdventure { spell } => OptionDesc::ResolveAdventure { spell },
        RepKey::ResolveOmen { spell } => OptionDesc::ResolveOmen { spell },
        RepKey::ShieldCounter { object } => OptionDesc::CounterRule {
            object,
            kind: CounterKind::SHIELD,
        },
        RepKey::FinalityCounter { object } => OptionDesc::CounterRule {
            object,
            kind: CounterKind::FINALITY,
        },
        RepKey::Protection { target } => OptionDesc::Protection { target },
        RepKey::EntryBothCounters { object } => OptionDesc::EntryBothCounters { object },
        RepKey::EntryCounter { object, kind } => OptionDesc::EntryCounter { object, kind },
    }
}

/// CR 614.12a. A simultaneous batch acts before entry.
enum EntryBatch {
    SacrificeLands(u32),
    Devour(u32),
    RemoveCounters(u32),
}

impl EntryBatch {
    fn events(self, st: &GameState, picks: Vec<&OptionDesc>) -> (Vec<Proposed>, u32) {
        let mut events = Vec::new();
        let mut total = 0u32;
        for option in picks {
            let OptionDesc::Card { card } = *option else {
                unreachable!("entry batch offers permanents")
            };
            match self {
                Self::Devour(_) | Self::SacrificeLands(_) => {
                    events.push(Proposed::moving(
                        card,
                        Zone::Graveyard,
                        MoveCause::Sacrifice,
                    ));
                    if let Self::Devour(n) = self {
                        total = total.saturating_add(n);
                    }
                }
                Self::RemoveCounters(multiplier) => {
                    // CR 614.17. The removal batch can include multiple
                    // kinds, each subject to its own prohibitions.
                    for (&kind, &n) in &st.object(card).counters {
                        if n > 0 && crate::layers::can_remove_counters(st, card, kind) {
                            events.push(Proposed::RemoveCounters {
                                object: card,
                                kind,
                                n,
                            });
                            total = total.saturating_add(multiplier.saturating_mul(n));
                        }
                    }
                }
            }
        }
        (events, total)
    }
}

fn entry_batch(st: &GameState, key: RepKey) -> Option<(ObjectId, EntryBatch)> {
    let RepKey::Static {
        source, ability, ..
    } = key
    else {
        return None;
    };
    match st.catalog.ability(ability) {
        card_model::AbilityDef::Replacement {
            with:
                card_model::ReplaceWith::EntersOnlyIfYou(card_model::AsEnters::SacrificeLands {
                    count,
                    ..
                }),
            ..
        } => Some((source, EntryBatch::SacrificeLands(*count))),
        card_model::AbilityDef::Replacement {
            with: card_model::ReplaceWith::Devour { n, .. },
            ..
        } => Some((source, EntryBatch::Devour(*n))),
        card_model::AbilityDef::Replacement {
            with: card_model::ReplaceWith::EntersByRemovingCounters { n, .. },
            ..
        } => Some((source, EntryBatch::RemoveCounters(*n))),
        _ => None,
    }
}

type SplitParts = (
    Zone,
    Vec<(crate::CardInstanceId, Option<card_model::CardDefId>)>,
);

/// Check the catalog, independent of the hidden card's identity.
fn catalog_abilities(st: &GameState) -> impl Iterator<Item = &card_model::AbilityDef> {
    st.catalog
        .defs
        .iter()
        .flat_map(|d| d.abilities.iter().chain(&d.granted))
}

/// The most tokens of one kind one event creates. Doublers make numbers grow without
/// bound (CR 614.5 example: each applies once, but they multiply); counts saturate at
/// `u32::MAX`, and no game can hold that many objects. A deliberate limit (D-073): far
/// above any board a game is played to (the harness abandons a game at 1,000 permanents).
pub const MAX_TOKENS_AT_ONCE: u32 = 10_000;

pub(super) fn host_option(host: Target) -> OptionDesc {
    match host {
        Target::Object(card) => OptionDesc::Card { card },
        Target::Player(player) => OptionDesc::Player { player },
    }
}

pub(super) fn chosen_host(inp: &Input) -> Target {
    match inp.picked_one() {
        Some(OptionDesc::Card { card }) => Target::Object(*card),
        Some(OptionDesc::Player { player }) => Target::Player(*player),
        o => unreachable!("not an Aura host: {o:?}"),
    }
}

impl ApplyFrame {
    /// CR 616.1: when several players must choose at once, they do so in APNAP order — so
    /// events are processed grouped by affected player, in APNAP order (stable within a player).
    pub fn new(st: &GameState, events: Vec<Proposed>) -> Self {
        let order = st.apnap_order();
        let rank = |p| order.iter().position(|q| *q == p).unwrap_or(order.len());
        let mut queue: Vec<(usize, Pending)> = events
            .into_iter()
            // CR 614.17. Check every player before the batch
            // changes the permanents supplying these rules.
            .filter(|event| !matches!(event,Proposed::LoseGame{player,reason}
                if !crate::players::can_lose_game(st,*player,*reason)))
            // CR 614.17. A forbidden placement has no counter event,
            // even when the damage that would cause it was dealt.
            .filter(|event|!matches!(event,Proposed::PlayerCounters{player,kind,..}
                if !crate::players::can_get_counters(st,*player,*kind)))
            // CR 614.17. A prohibited sacrifice never enters
            // replacement processing, including in a mass sacrifice.
            .filter(|event|!matches!(event,Proposed::Move{object,cause:MoveCause::Sacrifice|MoveCause::Exploit{..},..}
                if !crate::layers::can_sacrifice(st,*object)))
            // CR 702.12b: a permanent with indestructible can't be destroyed — the event
            // doesn't happen (CR 614.17), so nothing can replace it either.
            .filter(|event| {
                !matches!(event, Proposed::Move { object, cause, .. } if cause.destroys()
                    && crate::layers::chars(st, *object).has(card_model::Keyword::Indestructible))
            })
            .map(|event| {
                (
                    rank(affected_player(st, &event)),
                    Pending {
                        event,
                        applied: Vec::new(),
                    },
                )
            })
            .collect();
        queue.sort_by_key(|(r, _)| *r);
        // D-2547. V1/V2 scheduled a separate order for a group
        // from exile. V3 collects the actual destinations below.
        let mut zone_orders = Vec::new();
        if !st.config.decision_version.orders_all_arrivals()
            && queue.len() > 1
            && queue.iter().all(|(_, p)| {
                matches!(
                    p.event,
                    Proposed::Move { object, to: Zone::Graveyard, .. }
                        if st.objects.get(&object).is_some_and(|o| o.zone == Zone::Exile)
                )
            })
        {
            for player in order {
                let cards: Vec<_> = queue
                    .iter()
                    .filter_map(|(_, p)| {
                        let Proposed::Move { object, .. } = p.event else {
                            return None;
                        };
                        let o = st.object(object);
                        (o.owner == player).then_some(o.card_instance)
                    })
                    .collect();
                if cards.len() > 1 {
                    zone_orders.push((player, cards));
                }
            }
        }
        Self {
            queue: queue.into_iter().map(|(_, p)| p).collect(),
            zone_orders,
            ..Self::default()
        }
    }

    /// Transfer the batch to its continuation instead of cloning every
    /// pending event. Call only on a path that immediately returns.
    fn suspend(&mut self) -> Frame {
        Frame::Apply(core::mem::take(self))
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if self.queue.is_empty()
            && self.ready.is_empty()
            && input
                .as_ref()
                .is_none_or(|i| matches!(i.decision.kind, ChoiceKind::GiveControl { .. }))
            && self.after.iter().any(|a| {
                matches!(
                    a,
                    PreventionAction::Other(AfterDamage {
                        effect: card_model::AfterPrevention::GiveControl,
                        ..
                    })
                )
            })
        {
            return self.give_control(st, input);
        }
        // Returning here after the damage and its results have
        // finished. Process each further instruction with its own
        // replacements, reading the current game state each time.
        if input.is_none()
            && self.queue.is_empty()
            && self.ready.is_empty()
            && !self.after.is_empty()
        {
            return self.after_prevention(st);
        }

        if let Some(cards) = self.exiling_pair.take()
            && let Some(flow) = self.choose_from_pair(st, cards)
        {
            return flow;
        }
        let shared = match input {
            None => None,
            Some(answer) => match self.resume_choice(st, answer) {
                core::ops::ControlFlow::Break(flow) => return flow,
                core::ops::ControlFlow::Continue(shared) => shared,
            },
        };
        if let Some(flow) = self.replace_pending(st, shared) {
            return flow;
        }
        self.finish_replacements(st)
    }
}
