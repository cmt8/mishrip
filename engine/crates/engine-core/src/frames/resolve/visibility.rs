//! CR 101.4, 400.2, 608.2d. Project only the choices, payment categories
//! and revealed cards visible during a suspended resolution.

use super::*;

impl ResolveFrame {
    /// D-2327. A mixed group is already represented by a choice option.
    pub(crate) fn public_coin_faces(&self) -> Vec<(ObjectId, bool)> {
        let Some(Work::FlipForDestruction { faces, .. }) = self.work.last() else {
            return Vec::new();
        };
        faces
            .iter()
            .filter_map(|(id, face)| face.map(|heads| (*id, heads)))
            .collect()
    }

    /// Reveal the category of each earlier payment but no hand IDs.
    pub fn public_payments(&self, st: &GameState) -> Vec<(PlayerId, crate::view::PublicPayment)> {
        use crate::view::PublicPayment;
        let Some(Work::EachPlayerChoose {
            choice: PlayerChoice::PayOrLose { .. } | PlayerChoice::DiscardOrLose { .. },
            chosen,
            ..
        }) = self.work.last()
        else {
            return Vec::new();
        };
        chosen
            .iter()
            .map(|(player, cards)| {
                let payment = match cards.first().copied() {
                    None => PublicPayment::LoseLife,
                    Some(id)
                        if st
                            .objects
                            .get(&id)
                            .is_some_and(|o| o.zone == Zone::Battlefield) =>
                    {
                        PublicPayment::Sacrifice(id)
                    }
                    Some(_) if cards.len() > 1 => PublicPayment::DiscardMany(cards.len() as u32),
                    Some(_) => PublicPayment::Discard,
                };
                (*player, payment)
            })
            .collect()
    }

    /// CR 101.4a–b. Earlier choices are public while the later
    /// players are deciding, only for cards in public zones.
    pub fn public_choices(&self, st: &GameState) -> Vec<(PlayerId, Vec<ObjectId>)> {
        match self.work.last() {
            Some(Work::PayForStack { chosen, .. }) => chosen.clone(),
            Some(Work::NominateForDestruction { chosen, .. }) if !chosen.is_empty() => {
                vec![(self.controller, chosen.clone())]
            }
            Some(Work::OpposingPiles { first, chosen, .. }) => first
                .iter()
                .cloned()
                .chain(chosen.iter().map(|pile| (self.controller, pile.clone())))
                .collect(),
            Some(Work::DividePermanents {
                first: Some(first), ..
            }) => vec![(self.controller, first.clone())],
            Some(Work::Piles {
                step:
                    PileStep::Take { separator, first } | PileStep::BottomTake { separator, first },
                ..
            }) => vec![(*separator, first.clone())],
            Some(Work::Piles {
                step: PileStep::Order { rest, .. } | PileStep::BottomOrder { hand: rest, .. },
                ..
            }) => vec![(self.controller, rest.clone())],
            Some(Work::ChooseLibraryEnds { chosen, .. } | Work::KeepByType { chosen, .. }) => {
                chosen.clone()
            }
            Some(Work::EachPlayerChoose {
                choice:
                    PlayerChoice::ExileHandOrPermanent
                    | PlayerChoice::OfferLand
                    | PlayerChoice::DiscardOrSacrifice,
                chosen,
                ..
            }) => chosen
                .iter()
                .filter_map(|(player, cards)| {
                    // Empty selection means a private hand card here. Players
                    // with neither a hand nor permanents did not choose at all.
                    cards.first()?;
                    let public = cards
                        .iter()
                        .copied()
                        .filter(|&id| st.object(id).zone == Zone::Battlefield)
                        .collect();
                    Some((*player, public))
                })
                .collect(),
            Some(Work::EachPlayerChoose {
                choice:
                    PlayerChoice::KeepSome(_)
                    | PlayerChoice::PayLifeToKeep { .. }
                    | PlayerChoice::OfferTargetExile(_)
                    | PlayerChoice::MayChoose(_)
                    | PlayerChoice::Blight(_)
                    | PlayerChoice::Sacrifice(_)
                    | PlayerChoice::SacrificeByPlayer { .. }
                    | PlayerChoice::SacrificeStrongest
                    | PlayerChoice::SacrificeWeakest
                    | PlayerChoice::ExileStrongest
                    | PlayerChoice::ExileCreatureAndGraveyard
                    | PlayerChoice::ReturnGreatestManaCreature
                    | PlayerChoice::KeepUntapped
                    | PlayerChoice::CopyCreature
                    | PlayerChoice::ReturnCreature
                    | PlayerChoice::SacrificeForToken(_)
                    | PlayerChoice::SacrificeOrLose { .. }
                    | PlayerChoice::SacrificeFor { .. }
                    | PlayerChoice::SacrificeFrom { .. },
                chosen,
                ..
            }) => chosen.clone(),
            Some(Work::ChooseCards { spec, chosen, .. })
                if matches!(
                    spec.from,
                    CardZone::Battlefield
                        | CardZone::Graveyard
                        | CardZone::Command
                        | CardZone::Exile
                ) =>
            {
                chosen
                    .iter()
                    .map(|(p, ids)| {
                        let chooser = match spec.by {
                            Chooser::Player(by) => by,
                            _ => *p,
                        };
                        (chooser, ids.clone())
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// CR 701.20a. Only reveal all hands for the simultaneous public
    /// reveal. Other choices may involve a single private look.
    pub fn revealed_hands(&self) -> &[ObjectId] {
        match self.work.as_slice() {
            [.., Work::EndShown { cards }, Work::ChooseCards { spec, .. }]
                if spec.from == CardZone::Hand
                    && spec.shown == card_model::HandShown::Revealed
                    && spec.selection
                        == Some(card_model::CardSelectionRule::ExileUntilSourceLeaves) =>
            {
                cards
            }
            _ => &[],
        }
    }

    /// CR 701.20a. Unlike a private look, everyone can see the cards
    /// while an opponent is chosen, piles are made and a pile is taken.
    pub fn revealed_piles(&self) -> &[ObjectId] {
        match self.work.last() {
            Some(Work::OfferTopForDamage { card, .. })
            | Some(Work::OfferExileByLife {
                revealed: Some(card),
                ..
            })
            | Some(Work::FoundDestination {
                card,
                revealed: true,
                ..
            }) => core::slice::from_ref(card),
            Some(Work::Dig { spec, looking, .. }) if spec.reveal => looking,
            Some(
                Work::Clash { cards, .. }
                | Work::RevealTypes { cards, .. }
                | Work::TakeRevealedPair(cards),
            ) => cards,
            Some(Work::PrivatePiles { face_up, .. }) => face_up,
            Some(Work::Piles { cards, .. } | Work::FinishPiles(cards)) => cards,
            Some(Work::PlayNow { .. } | Work::FinishLibraryCast { .. }) => self
                .work
                .iter()
                .rev()
                .find_map(|work| match work {
                    Work::FinishLibraryCast { kind, cards } if !kind.private() => {
                        Some(cards.as_slice())
                    }
                    _ => None,
                })
                .unwrap_or_default(),
            _ => self
                .work
                .iter()
                .rev()
                .find_map(|w| match w {
                    Work::RevealedForEntry(ids)
                    | Work::EnterRevealedEnchantments(ids)
                    | Work::OrderUnplacedCards { cards: ids, .. } => Some(ids.as_slice()),
                    _ => None,
                })
                .unwrap_or_default(),
        }
    }

    /// The cards in hidden zones that the player answering this frame's pending decision
    /// is looking at (CR 701.20e, 701.23a) beyond the ones offered as options: a library
    /// being searched, the cards a scry or a "look at the top N cards" shows.
    pub fn shown(&self, st: &GameState) -> Vec<ObjectId> {
        if matches!(
            self.work.last(),
            Some(Work::EachPlayerChoose { .. } | Work::AfterLookSacrifice { .. })
        ) && let Some(group) = self.work.iter().rev().find_map(|work| match work {
            Work::AfterLookSacrifice { looking, .. } => Some(looking),
            _ => None,
        }) {
            return group.clone();
        }
        match self.work.last() {
            Some(Work::EachPlayerChoose {
                choice: PlayerChoice::ManifestDread(piles),
                next,
                ..
            }) => piles[*next].1.clone(),
            Some(Work::FoundDestination { card, .. }) => vec![*card],
            // Only while searching: not while deciding whether to (CR 701.23a).
            Some(Work::ChooseCards {
                spec, order, next, ..
            }) if spec.from == CardZone::Library
                && st.pending.as_ref().is_some_and(|d| {
                    matches!(
                        d.kind,
                        ChoiceKind::SearchLibrary
                            | ChoiceKind::SearchNamedCards { .. }
                            | ChoiceKind::ChooseFrom {
                                zone: Zone::Library,
                                ..
                            }
                    )
                }) =>
            {
                let Some(&owner) = order.get(*next) else {
                    return Vec::new();
                };
                // CR 724.5. The player answering for a controlled turn
                // does not supply the searcher's restrictions.
                let Some(searcher) = spec.by.player_for(owner) else {
                    return Vec::new();
                };
                // D-2557. A single searcher may compare the still open
                // libraries before deciding. An answer closes one library.
                let compare = matches!(spec.by, Chooser::Player(_))
                    && !spec.optional
                    && spec.search_also.is_empty();
                let mut cards = Vec::new();
                for &p in &order[*next..] {
                    if p != owner && !compare {
                        break;
                    }
                    if !st.in_game(p)
                        || crate::players::search_prohibited(st, self.controller, searcher, p)
                        // A separately controlled search has its own view.
                        || (p == searcher && crate::players::search_controller(st, p).is_some())
                    {
                        continue;
                    }
                    cards.extend(crate::players::searched_library(st, searcher, p));
                }
                // CR 609.3. A named-card search may still expose a
                // hand even if its owner's library may not be searched.
                if spec.search_also.contains(&CardZone::Hand) && !spec.shown.is_no() {
                    cards.extend_from_slice(&st.zones.hands[owner.index()]);
                }
                cards
            }
            // D-117: another player's hand, revealed or looked at — all of it, the cards
            // that may not be chosen too (CR 701.20a/e).
            Some(Work::ChooseCards {
                spec, order, next, ..
            }) if spec.from == CardZone::Hand
                && !spec.shown.is_no()
                && st.pending.as_ref().is_some_and(|d| {
                    matches!(
                        d.kind,
                        ChoiceKind::DiscardFor { .. }
                            | ChoiceKind::ChooseFrom {
                                zone: Zone::Hand,
                                ..
                            }
                    )
                }) =>
            {
                order
                    .get(*next)
                    .map(|p| st.zones.hands[p.index()].clone())
                    .unwrap_or_default()
            }
            Some(Work::PlayNow { .. }) => self
                .work
                .iter()
                .rev()
                .find_map(|work| match work {
                    Work::FinishHandLook(cards) => Some(cards.clone()),
                    Work::FinishLibraryCast { kind, cards } if kind.private() => {
                        Some(cards.clone())
                    }
                    _ => None,
                })
                .unwrap_or_default(),
            Some(Work::ScryPlan {
                piles,
                player,
                step: ScryStep::Bottom,
                ..
            }) => piles[*player].taken.clone(),
            Some(Work::DigGroups { piles, player, .. })
                if st
                    .pending
                    .as_ref()
                    .is_some_and(|d| d.kind == ChoiceKind::ChooseGroupDestination) =>
            {
                piles[*player].taken.clone()
            }
            Some(Work::ScryPlan { piles, player, .. } | Work::DigGroups { piles, player, .. }) => {
                piles[*player].looking.clone()
            }
            Some(
                Work::RepeatLook { looking, .. }
                | Work::Scry { looking, .. }
                | Work::PeekDestination { looking, .. }
                | Work::Dig { looking, .. }
                | Work::DivideThree { looking, .. }
                | Work::Manifest { looking, .. },
            ) => looking.clone(),
            _ => Vec::new(),
        }
    }
}
