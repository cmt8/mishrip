//! CR 702.48, 118.7, 601.2b,f–h (2026-11-06).
//! See docs/rules-notes/d1588-offering.md and d2158-emerge.md.
use super::*;
use card_model::{ManaSymbol, Offering};

/// CR 702.48 and 702.119 both announce and reserve a sacrifice.
/// Only offering can grant flash or reduce specific mana symbols.
#[derive(Clone, Copy)]
pub(super) enum Price {
    Offering(Offering),
    Emerge(CardType),
}
impl Price {
    pub(super) fn for_spell(
        st: &GameState,
        def: &card_model::CardDef,
        alt: Option<AbilityId>,
    ) -> Option<Self> {
        if let Some(id) = alt
            && let card_model::AltKind::Emerge(quality) =
                super::super::altcost::alt_cost(st, id).kind
        {
            return Some(Self::Emerge(quality));
        }
        def.offering().map(Self::Offering)
    }

    pub(super) fn discount(self, st: &GameState, card: ObjectId) -> u32 {
        match self {
            Self::Emerge(_) => chars(st, card).mana_value(),
            Self::Offering(_) => 0, // computed separately after color choices
        }
    }
}

impl CastFrame {
    /// A legal sacrifice is insufficient by itself. Reserve it while
    /// checking mana production and any other costs of this proposal.
    pub(super) fn offering_options(
        &self,
        st: &GameState,
        prop: &Proposal,
        kind: Price,
    ) -> (bool, Vec<OptionDesc>) {
        let mut filter = card_model::Selector::default();
        match kind {
            Price::Emerge(quality) => filter.types.push(quality),
            Price::Offering(Offering::Artifact) => filter.types.push(CardType::Artifact),
            Price::Offering(Offering::CreatureType(t)) => filter.subtypes.push(t.name().into()),
        }
        let one = card_model::CostChoice {
            count: 1,
            what: vec![filter],
        };
        let payable = |price: &Proposal, reduction: u32| {
            let discount = self.discount.saturating_add(reduction);
            if self.alt.is_some_and(|a| a.granted) && matches!(kind, Price::Emerge(_)) {
                // D-2402. Check the remaining announcement with
                // this specific creature reserved and its reduction.
                let spell = self.object.expect("announced spell");
                if let Some(price_choice) = PaymentDiscount::for_card(st.card_def(spell)) {
                    let mut quoted = self.clone();
                    quoted.discount = discount;
                    quoted.offering = price.sacrifice;
                    return quoted
                        .payment_prices(st, price, price_choice)
                        .next()
                        .is_some();
                }
                return price.can_begin(st, self.player, &self.priced_source(), self.tax, discount);
            }
            price.payable(st, self.player, &self.priced_source(), self.tax, discount)
        };
        let optional = matches!(kind, Price::Offering(_)) && !self.must_offer && payable(prop, 0);
        let options = sacrifice_candidates(
            st,
            self.player,
            &one,
            self.object.expect("spell"),
            None,
            true,
        )
        .into_iter()
        .filter_map(|card| {
            let mut offer = prop.clone();
            offer.sacrifice = Some(card);
            payable(&offer, kind.discount(st, card)).then_some(OptionDesc::Card { card })
        })
        .collect();
        (optional, options)
    }

    pub(super) fn offering_prices(&self, st: &GameState) -> Vec<ManaRequirement> {
        let prop = self.proposal(st);
        let g = goal(
            st,
            &self.source,
            &prop,
            self.payee(),
            &self.requirement(&prop),
            self.x,
        );
        let cut = ColorReductions::for_spell(st, self.player, self.payee(), &self.life_for_color);
        prices(
            st,
            self.player,
            &g,
            self.offering.expect("offering chosen"),
            &cut,
            ManaActivations::Allow,
        )
        .collect()
    }
}

/// CR 118.7a–g. Select the half of a hybrid symbol at reduction time.
/// Collapse equal remaining prices after each symbol so a repeated
/// hybrid does not require enumerating every ordering of its halves.
pub(super) fn prices<'a>(
    st: &'a GameState,
    p: PlayerId,
    g: &'a PayGoal,
    card: ObjectId,
    reductions: &ColorReductions,
    activations: ManaActivations,
) -> impl Iterator<Item = ManaRequirement> + 'a {
    let mut base = g.req;
    reductions.apply_to(&mut base);
    let minimum = reductions.minimum;
    let mut prices = vec![base];
    for symbol in chars(st, card).mana_cost.unwrap_or_default().symbols {
        use ManaSymbol::*;
        let typed = |mut r: ManaRequirement, t: ManaType| {
            let n = &mut r.specific[t.index()];
            if *n > 0 {
                *n -= 1;
            } else {
                r.generic = r.generic.saturating_sub(1);
            }
            r
        };
        let mut next = Vec::new();
        for mut r in prices {
            match symbol {
                Generic(n) => r.generic = r.generic.saturating_sub(n),
                X => {}
                Colorless => r = typed(r, ManaType::Colorless),
                Colored(c) | Phyrexian(c) => r = typed(r, ManaType::from_color(c)),
                Hybrid(a, b) | HybridPhyrexian(a, b) => {
                    next.push(typed(r, ManaType::from_color(a)));
                    r = typed(r, ManaType::from_color(b));
                }
                ColorlessHybrid(c) => {
                    next.push(typed(r, ManaType::from_color(c)));
                    r = typed(r, ManaType::Colorless);
                }
                MonocoloredHybrid(c) => {
                    next.push(typed(r, ManaType::from_color(c)));
                    r.generic = r.generic.saturating_sub(2);
                }
            }
            next.push(r);
        }
        next.sort_unstable_by_key(|r| (r.generic, r.specific));
        next.dedup();
        prices = next;
    }
    if minimum != 0 {
        // D-1738. Different offering reductions can leave the same
        // final price after a global spell minimum is applied.
        for price in &mut prices {
            apply_minimum(price, minimum);
        }
        prices.sort_unstable_by_key(|r| (r.generic, r.specific));
        prices.dedup();
    }
    prices.into_iter().filter(move |req| {
        let mut trial = g.clone();
        trial.req = *req;
        activations.feasible(st, p, &trial)
    })
}

pub(super) fn payment(r: ManaRequirement) -> OptionDesc {
    let mut symbols = Vec::new();
    if r.generic > 0 || r.total() == 0 {
        symbols.push(ManaSymbol::Generic(r.generic));
    }
    for t in ManaType::ALL {
        let symbol = match card_model::Color::ALL.get(t.index()).copied() {
            Some(c) => ManaSymbol::Colored(c),
            None => ManaSymbol::Colorless,
        };
        symbols.extend(core::iter::repeat_n(symbol, r.specific[t.index()] as usize));
    }
    OptionDesc::PayCost {
        cost: Box::new(Cost {
            mana: Some(ManaCost { symbols }),
            ..Default::default()
        }),
    }
}
