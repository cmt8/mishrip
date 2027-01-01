//! CR 601.2g–h, 700.6, 701.59. Exile a group by mana value, leaving
//! disjoint cards for any independent delve or escape payment.
use super::*;

/// The smallest number of cards that can cover the threshold.
/// Use the live graveyard for each mana activation simulation.
pub(in crate::frames) fn mana_value_reserve(
    st: &GameState,
    cards: &[ObjectId],
    minimum: u32,
) -> Option<usize> {
    let mut values: Vec<_> = cards.iter().map(|&id| chars(st, id).mana_value()).collect();
    values.sort_unstable_by(|a, b| b.cmp(a));
    let mut left = minimum;
    for (i, value) in values.into_iter().enumerate() {
        left = left.saturating_sub(value);
        if left == 0 {
            return Some(i + 1);
        }
    }
    None
}

/// CR 118.10. A delve choice must leave enough total value for
/// evidence. An evidence choice contributes its own value instead.
/// In either case reserve room for the other mandatory exiles.
pub(super) fn viable_picks(
    st: &GameState,
    cards: &[ObjectId],
    minimum: u32,
    reserve: usize,
    collecting: bool,
) -> Vec<OptionDesc> {
    let room = cards.len().checked_sub(reserve + 1).expect("payable group");
    let values: Vec<_> = cards.iter().map(|&id| chars(st, id).mana_value()).collect();
    let mut ranked = values.clone();
    ranked.sort_unstable_by(|a, b| b.cmp(a));
    let best: u64 = ranked[..room].iter().map(|&mv| u64::from(mv)).sum();
    let substitute = ranked[room];
    // If a picked card was among the highest values, the next one
    // takes its place. Return the choices in original graveyard order.
    cards
        .iter()
        .zip(values)
        .filter_map(|(&card, mv)| {
            let left = best - u64::from(mv.saturating_sub(substitute));
            let total = if collecting {
                left + u64::from(mv)
            } else {
                left
            };
            (total >= u64::from(minimum)).then_some(OptionDesc::Card { card })
        })
        .collect()
}

impl CastFrame {
    /// Keep partial picks on the cast frame. All the cards move
    /// together once the remaining costs have also been chosen.
    pub(super) fn exile_to_minimum(
        &mut self,
        st: &GameState,
        input: Option<Input>,
        minimum: u32,
        reserve: usize,
        historic_only: bool,
    ) -> Option<(ChoiceKind, Primitive, Vec<OptionDesc>)> {
        let cards = graveyard_cost_cards(st, self.player, self.payee());
        GraveyardGroup {
            minimum,
            skip: self.delved.unwrap_or(0) as usize,
            reserve,
            historic_only,
        }
        .pick(st, input, cards, &mut self.pay_exile)
    }
}

/// CR 701.59. The same selection at announcement or on resolution.
/// Only a casting cost needs to exclude delve or reserve other cards.
pub(in crate::frames) struct GraveyardGroup {
    minimum: u32,
    skip: usize,
    reserve: usize,
    historic_only: bool,
}

impl GraveyardGroup {
    pub(in crate::frames) fn evidence(minimum: u32) -> Self {
        Self {
            minimum,
            skip: 0,
            reserve: 0,
            historic_only: false,
        }
    }

    pub(in crate::frames) fn pick(
        self,
        st: &GameState,
        input: Option<Input>,
        mut cards: Vec<ObjectId>,
        selected: &mut Vec<ObjectId>,
    ) -> Option<(ChoiceKind, Primitive, Vec<OptionDesc>)> {
        let Self {
            minimum,
            skip,
            reserve,
            historic_only,
        } = self;
        // Delve is chosen earlier. Other entries can be hand cards.
        let mut remaining = selected
            .iter()
            .skip(skip)
            .filter(|&&id| st.object(id).zone == Zone::Graveyard)
            .fold(minimum, |n, &id| {
                n.saturating_sub(chars(st, id).mana_value())
            });
        if let Some(input) = input {
            let last = remaining == 0;
            for option in input.picked() {
                let OptionDesc::Card { card } = option else {
                    unreachable!("graveyard card")
                };
                remaining = remaining.saturating_sub(chars(st, *card).mana_value());
                selected.push(*card);
            }
            if last {
                return None;
            }
        }
        cards.retain(|id| !selected.contains(id));
        let kind = if historic_only {
            cards.retain(|&id| chars(st, id).is_historic());
            ChoiceKind::ExileHistoric { remaining }
        } else {
            ChoiceKind::CollectEvidence { remaining }
        };
        if remaining == 0 {
            let max = cards.len().saturating_sub(reserve);
            if max == 0 {
                return None;
            }
            return Some((
                kind,
                Primitive::PickN { min: 0, max },
                cards
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect(),
            ));
        }
        let options = viable_picks(st, &cards, remaining, reserve, true);
        debug_assert!(!options.is_empty());
        Some((kind, Primitive::PickN { min: 1, max: 1 }, options))
    }
}
