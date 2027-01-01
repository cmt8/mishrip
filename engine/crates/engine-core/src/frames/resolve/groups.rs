//! CR 101.4, 608.2d. Participant order, available choices and the
//! permanents composing a group or pile.

use super::*;

impl ResolveFrame {
    /// CR 101.4, 701.21a. Use the ordinary optional sacrifice
    /// choices, simultaneous moves, replacements and LKI recording.
    pub(super) fn offer_sacrifices(&mut self, k: usize, who: PlayerRef, types: Vec<CardType>) {
        let choice = Effect::SacrificeChoice {
            who,
            greatest_mana_value: false,
            cards: vec![Selector {
                types,
                ..Selector::default()
            }],
            amount: Some(Amount::Fixed(1)),
            up_to: true,
        };
        self.queue_effect(k, Effect::Note(Box::new(choice)));
    }

    pub(super) fn lose_life_for(
        &mut self,
        st: &GameState,
        k: usize,
        players: Vec<PlayerId>,
        amount: &Amount,
    ) -> Vec<Proposed> {
        // CR 119.3. Record the entire set before the simultaneous
        // loss, including when replacements change the actual loss.
        self.work.push(Work::LifeLost {
            before: players.iter().map(|&p| (p, st.player(p).life)).collect(),
        });
        self.amounts_for(st, k, amount, players)
            .into_iter()
            .map(|(player, amount)| Proposed::LoseLife { player, amount })
            .collect()
    }
}

/// CR 700.3. Empty piles are legal, and the piles preserve battlefield order.
pub(super) fn permanent_piles(cards: &[ObjectId], first: &[ObjectId]) -> Vec<OptionDesc> {
    let second = cards
        .iter()
        .copied()
        .filter(|id| !first.contains(id))
        .collect();
    vec![
        OptionDesc::Pile {
            cards: first.to_vec(),
        },
        OptionDesc::Pile { cards: second },
    ]
}

/// The cards picked in a `PickN` over cards.
pub(super) fn picked_cards(inp: &Input) -> Vec<ObjectId> {
    inp.picked()
        .into_iter()
        .map(|o| match o {
            OptionDesc::Card { card } => *card,
            o => unreachable!("not a card: {o:?}"),
        })
        .collect()
}

/// D-1031. A candidate is possible if keeping every remaining
/// negative-power creature can bring the total back into range.
/// Negative candidates already count in that minimum (CR 107.1b).
pub(super) fn power_choices(
    st: &GameState,
    limit: u32,
    kept: &[ObjectId],
    pool: &mut Vec<ObjectId>,
) -> i64 {
    let power = |&id: &ObjectId| i64::from(chars(st, id).power.unwrap_or(0));
    pool.retain(|id| !kept.contains(id));
    let remaining = i64::from(limit) - kept.iter().map(power).sum::<i64>();
    let available = remaining - pool.iter().map(power).filter(|&n| n < 0).sum::<i64>();
    pool.retain(|id| power(id) <= available);
    remaining
}

/// The decision kind, count, and choosable objects for one player's part of an
/// each-player choice.
pub(super) fn each_player_options(
    st: &GameState,
    choice: &PlayerChoice,
    p: PlayerId,
    frame: &ResolveFrame,
) -> (ChoiceKind, Vec<ObjectId>) {
    let creatures;
    let cards: &[Selector] = match choice {
        PlayerChoice::SacrificeForToken(_)
        | PlayerChoice::Exploit
        | PlayerChoice::SacrificeStrongest
        | PlayerChoice::SacrificeWeakest
        | PlayerChoice::ExileStrongest
        | PlayerChoice::ExileCreatureAndGraveyard
        | PlayerChoice::CopyCreature
        | PlayerChoice::KeepUntapped
        | PlayerChoice::ReturnCreature
        | PlayerChoice::ReturnGreatestManaCreature => {
            creatures = [Selector {
                types: vec![CardType::Creature],
                ..Selector::default()
            }];
            &creatures
        }
        PlayerChoice::ExileHandOrPermanent => {
            let mut pool = st.zones.hands[p.index()].clone();
            pool.extend(st.zones.battlefield.iter().copied().filter(|&id| {
                crate::layers::controller_of(st, id) == p && !frame.prohibited_move(st, id, true)
            }));
            return (ChoiceKind::ExileHandOrPermanent, pool);
        }
        PlayerChoice::OfferTargetExile(targets) => {
            let cards = targets
                .iter()
                .copied()
                .filter(|&id| {
                    crate::layers::controller_of(st, id) == p
                        && !frame.prohibited_move(st, id, true)
                })
                .collect();
            return (ChoiceKind::ChooseToExile, cards);
        }
        PlayerChoice::OfferLand => {
            let cards = st.zones.hands[p.index()]
                .iter()
                .copied()
                .filter(|&id| {
                    chars(st, id).is(CardType::Land) && can_enter_under(st, id, None, Some(p))
                })
                .collect();
            return (ChoiceKind::OfferLand, cards);
        }
        PlayerChoice::ManifestDread(piles) => {
            let cards = piles
                .iter()
                .find(|(owner, _)| *owner == p)
                .map(|(_, ids)| ids.clone())
                .unwrap_or_default();
            return (ChoiceKind::ChooseCards, cards);
        }
        PlayerChoice::ManifestHand => {
            return (ChoiceKind::ChooseCards, st.zones.hands[p.index()].clone());
        }
        PlayerChoice::Discard
        | PlayerChoice::DiscardOrLose { .. }
        | PlayerChoice::DiscardUnless { .. }
        | PlayerChoice::Connive(_)
        | PlayerChoice::Recruit(_) => {
            return (ChoiceKind::Discard, st.zones.hands[p.index()].clone());
        }
        PlayerChoice::PayOrLose { .. } | PlayerChoice::DiscardOrSacrifice => {
            let (kind, allow_lands) = if let PlayerChoice::PayOrLose { life, remaining } = choice {
                (
                    ChoiceKind::PayOrLose {
                        life: *life,
                        remaining: *remaining,
                    },
                    false,
                )
            } else {
                (ChoiceKind::DiscardOrSacrifice, true)
            };
            let mut pool = st.zones.hands[p.index()].clone();
            pool.extend(st.zones.battlefield.iter().copied().filter(|&id| {
                let c = chars(st, id);
                c.controller == p
                    && (allow_lands || !c.is(CardType::Land))
                    && crate::layers::can_sacrifice(st, id)
                    && !frame.prohibited_move(st, id, false)
            }));
            return (kind, pool);
        }
        PlayerChoice::PayLifeToKeep { kind, life } => {
            let pool = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.controller == p && c.is(*kind)
                })
                .collect();
            return (ChoiceKind::PayLifeToKeep { life: *life }, pool);
        }

        PlayerChoice::KeepSome(spec) => {
            let options = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    (!spec.each || c.controller == p) && spec.cards.includes(|kind| c.is(kind))
                })
                .collect();
            return (ChoiceKind::ChooseSurvivors, options);
        }
        PlayerChoice::Blight(count) => {
            let kind = card_model::CounterKind::MinusOne;
            return (
                ChoiceKind::ChooseForCounters {
                    kind,
                    count: *count,
                },
                crate::layers::creatures_for_counters(st, p, kind),
            );
        }
        PlayerChoice::MayChoose(rule) => match *rule {
            PermanentChoice::ExileOpposing { min_mana_value } => {
                // CR 109.5. "Your opponents" stays relative to the resolving
                // ability's controller, even when another player chooses.
                let options = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller != frame.controller && c.mana_value() >= min_mana_value
                    })
                    .collect();
                return (ChoiceKind::ChooseToExile, options);
            }
            PermanentChoice::DestroyOthers(ref types)
            | PermanentChoice::MustDestroyOthers(ref types) => {
                // "You" is the ability's controller for all players.
                let options = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller != frame.controller && types.iter().any(|&t| c.is(t))
                    })
                    .collect();
                let prompt = if matches!(rule, PermanentChoice::MustDestroyOthers(_)) {
                    ChoiceKind::ChooseOneToDestroy
                } else {
                    ChoiceKind::ChooseToDestroy
                };
                return (prompt, options);
            }
            PermanentChoice::PutCounters { kind, count }
            | PermanentChoice::CountersWithProtection { kind, count, .. }
            | PermanentChoice::CountersWithAttackRestriction { kind, count, .. } => {
                return (
                    ChoiceKind::ChooseForCounters { kind, count },
                    crate::layers::creatures_for_counters(st, p, kind),
                );
            }
        },
        PlayerChoice::SacrificeByPlayer { what: sel, .. }
        | PlayerChoice::SacrificeFor { what: sel, .. }
        | PlayerChoice::SacrificeOrLose { what: sel, .. }
        | PlayerChoice::Sacrifice(sel) => core::slice::from_ref(sel.as_ref()),
        PlayerChoice::SacrificeFrom { cards, .. } => cards,
    };
    // CR 701.21a. Apply each alternative, including its own relation
    // to remembered objects, only to what this chooser controls.
    let mut pool: Vec<_> = st
        .zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| crate::layers::controller_of(st, id) == p && frame.fits(st, id, cards))
        .collect();
    match choice {
        PlayerChoice::KeepUntapped => {
            pool.retain(|&id| !st.object(id).tapped);
            return (ChoiceKind::KeepUntapped, pool);
        }
        PlayerChoice::CopyCreature => return (ChoiceKind::ChooseCopyModel, pool),
        PlayerChoice::ReturnCreature => return (ChoiceKind::ReturnControlledCreature, pool),
        _ => {}
    }
    // CR 101.4, 202.3. Keep ties, including those at zero, in
    // battlefield order. This comparison is local to the chooser.
    if matches!(
        choice,
        PlayerChoice::ReturnGreatestManaCreature
            | PlayerChoice::SacrificeFrom {
                greatest_mana_value: true,
                ..
            }
    ) && let Some(high) = pool.iter().map(|&id| chars(st, id).mana_value()).max()
    {
        pool.retain(|&id| chars(st, id).mana_value() == high);
    }
    if matches!(choice, PlayerChoice::ReturnGreatestManaCreature) {
        return (ChoiceKind::ChooseCards, pool);
    }
    if matches!(
        choice,
        PlayerChoice::SacrificeStrongest
            | PlayerChoice::ExileStrongest
            | PlayerChoice::SacrificeWeakest
    ) {
        let powers = pool.iter().map(|&id| chars(st, id).power.unwrap_or(0));
        let limit = if matches!(choice, PlayerChoice::SacrificeWeakest) {
            powers.min()
        } else {
            powers.max()
        };
        if let Some(limit) = limit {
            pool.retain(|&id| chars(st, id).power.unwrap_or(0) == limit);
        }
    }
    if matches!(
        choice,
        PlayerChoice::ExileStrongest | PlayerChoice::ExileCreatureAndGraveyard
    ) {
        pool.retain(|&id| !frame.prohibited_move(st, id, true));
        return (ChoiceKind::ChooseCards, pool);
    }
    // D-773. A prohibition on sacrificing changes the legal
    // choices after determining the greatest or least value.
    pool.retain(|&id| {
        crate::layers::can_sacrifice(st, id) && !frame.prohibited_move(st, id, false)
    });
    (ChoiceKind::Sacrifice, pool)
}
