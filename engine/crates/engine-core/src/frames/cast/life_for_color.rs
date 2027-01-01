//! CR 118.7–8, 601.2b,f (2026-11-06). Colored reductions with and
//! without additional life costs. See docs/rules-notes/d863-life-color-cost.md.
use super::*;
use card_model::Color;

#[derive(Default)]
pub(super) struct ColorReductions {
    cut: [u32; 5],
    /// CR 118.7b–c. Reduce generic mana only after the
    /// matching component has been reduced to zero.
    flexible: [u32; 5],
    offers: [u32; 5],
    /// D-1738. The largest active minimum applies after reductions.
    pub(super) minimum: u32,
}

impl ColorReductions {
    pub(super) fn for_spell(
        st: &GameState,
        p: PlayerId,
        payee: Option<Payee>,
        announced: &[(Color, u32)],
    ) -> Self {
        let mut result = Self::default();
        let (card, face) = match payee {
            Some(Payee::Spell(card)) => (card, st.object(card).face),
            Some(Payee::SpellFace(card, face)) => (card, face),
            _ => return result,
        };
        let view = crate::layers::view(st);
        for &id in &st.zones.battlefield {
            let source = &view[&id];
            for &ability in &source.abilities {
                match st.catalog.ability(ability) {
                    AbilityDef::UntappedSpellMinimum(n) if !st.object(id).tapped => {
                        result.minimum = result.minimum.max(*n);
                    }
                    _ if source.controller != p => continue,
                    AbilityDef::ColoredReduction { spells, colors }
                        if crate::layers::matches(
                            st,
                            &crate::chosen::bind_for(st, spells, id),
                            &crate::layers::chars_as(st, card, face),
                            st.object(card),
                            id,
                            p,
                        ) =>
                    {
                        for &color in colors {
                            result.cut[ManaType::from_color(color).index()] += 1;
                        }
                    }
                    AbilityDef::FlexibleSpellReduction(colors) => {
                        for &color in colors {
                            result.flexible[ManaType::from_color(color).index()] += 1;
                        }
                    }
                    AbilityDef::FirstInstantSorceryReduction { color, for_each } => {
                        let matches = |c: &crate::layers::Characteristics| {
                            c.is(CardType::Instant) || c.is(CardType::Sorcery)
                        };
                        // CR 601.2f,i. Only completed casts count, using
                        // their characteristics when they were cast.
                        if matches(&crate::layers::chars_as(st, card, face))
                            && !st
                                .player(p)
                                .cast_this_turn
                                .iter()
                                .any(|cast| matches(&cast.chars))
                        {
                            let n = crate::layers::count_matching(st, for_each, id, p, None);
                            let cut = &mut result.flexible[ManaType::from_color(*color).index()];
                            *cut = cut.saturating_add(n);
                        }
                    }
                    AbilityDef::LifeForColor(color) => {
                        let spell = crate::layers::chars_as(st, card, face);
                        if spell.is_permanent_type() && spell.colors.contains(color) {
                            result.offers[ManaType::from_color(*color).index()] += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        // Zero is a decision too. Do not make the same offer again.
        for &(color, n) in announced {
            let i = ManaType::from_color(color).index();
            result.offers[i] = 0;
            result.cut[i] += n;
        }
        result
    }

    pub(super) fn combined(&self) -> [u32; 5] {
        core::array::from_fn(|i| self.cut[i].saturating_add(self.flexible[i]))
    }

    /// CR 118.7b–c. The excess applies to generic mana only after
    /// any color-specific reduction has been taken.
    fn excess(&self, price: &ManaRequirement) -> u32 {
        self.flexible
            .iter()
            .enumerate()
            .map(|(i, &by)| by.saturating_sub(price.specific[i].saturating_sub(self.cut[i])))
            .fold(0, u32::saturating_add)
    }

    /// CR 118.7c. Once the colored components are known, apply
    /// these discounts before offering or a minimum total cost.
    pub(super) fn apply_to(&self, price: &mut ManaRequirement) {
        price.generic = price.generic.saturating_sub(self.excess(price));
        for (n, by) in price.specific.iter_mut().zip(self.combined()) {
            *n = n.saturating_sub(by);
        }
    }

    /// CR 601.2f. Every hybrid and Phyrexian choice is now
    /// known. Lock the unused part as an ordinary generic discount.
    pub(super) fn lock(&self, frame: &mut CastFrame, st: &GameState) {
        if self.flexible != [0; 5] {
            let price = frame.requirement(&frame.proposal(st));
            frame.discount = frame.discount.saturating_add(self.excess(&price));
        }
        let cut = self.combined();
        frame.colored_cut = (cut != [0; 5]).then_some(cut);
        frame.minimum_mana = core::num::NonZeroU32::new(self.minimum);
    }

    pub(super) fn upper_bound(&self) -> u32 {
        self.cut
            .iter()
            .chain(&self.flexible)
            .chain(&self.offers)
            .copied()
            .fold(0, u32::saturating_add)
    }

    /// D-1738. A reduction that removes a hybrid symbol can also
    /// change how much generic mana must be added. In that case use
    /// the same grouped color announcements as the cast frame.
    fn with_minimum(
        &self,
        st: &GameState,
        p: PlayerId,
        goal: &PayGoal,
        mut price: ManaRequirement,
        activations: ManaActivations,
    ) -> bool {
        let cut = self.combined();
        if price.hybrid_units() != 0 && cut.iter().enumerate().any(|(i, &n)| n > price.specific[i])
        {
            return price.next_hybrid().any(|choice| {
                let mut chosen = price;
                chosen.announce(choice);
                self.with_minimum(st, p, goal, chosen, activations)
            });
        }
        self.apply_to(&mut price);
        apply_minimum(&mut price, self.minimum);
        let mut trial = goal.clone();
        trial.req = price;
        activations.feasible(st, p, &trial)
    }

    /// Before every color has been announced, check whether the
    /// remaining offers can finish the *same* mana and life payment.
    /// For feasibility only, ignore excess payments that cannot help.
    pub(super) fn feasible(
        mut self,
        st: &GameState,
        p: PlayerId,
        g: &PayGoal,
        activations: ManaActivations,
    ) -> bool {
        let Some(i) = self.offers.iter().position(|n| *n > 0) else {
            if let Some(card) = g.sacrifice
                && matches!(g.payee, Some(Payee::Spell(id)) if st.card_def(id).offering().is_some())
            {
                return super::offering::prices(st, p, g, card, &self, activations)
                    .next()
                    .is_some();
            }
            if self.minimum > 0 && g.req.total().saturating_sub(self.upper_bound()) < self.minimum {
                return self.with_minimum(st, p, g, g.req, activations);
            }
            if self.cut != [0; 5] || self.flexible != [0; 5] {
                let mut plan = activations.input(st, p, g);
                plan.colored_cut = self.cut;
                for (i, &by) in self.flexible.iter().enumerate() {
                    if by == 0 {
                        continue;
                    }
                    // Reserve the known colored component first. Only
                    // the excess can cover either an unannounced hybrid
                    // symbol of this color or one generic mana.
                    let specific = &mut plan.req.specific[i];
                    let need = specific.saturating_sub(self.cut[i]);
                    plan.colored_cut[i] = self.cut[i].saturating_sub(*specific);
                    *specific = need.saturating_sub(by);
                    plan.flexible_cut[i] = by.saturating_sub(need);
                }
                return super::super::mana::plan(&plan);
            }
            return activations.feasible(st, p, g);
        };
        let available = core::mem::take(&mut self.offers[i]);
        let useful = g.req.specific[i]
            .saturating_add(g.req.hybrid_units())
            .saturating_sub(self.cut[i]);
        for n in 0..=available.min(useful) {
            let mut next = g.clone();
            next.life = next.life.saturating_add(n.saturating_mul(2));
            if next.life > i32::MAX as u32 || !can_pay_price_life(st, p, next.life, next.payee) {
                break;
            }
            let mut cut = self.cut;
            cut[i] += n;
            if (Self {
                cut,
                flexible: self.flexible,
                offers: self.offers,
                minimum: self.minimum,
            })
            .feasible(st, p, &next, activations)
            {
                return true;
            }
        }
        false
    }
}

impl CastFrame {
    /// CR 601.2b. Group equivalent choices by color, in WUBRG order.
    /// Unlike a mana substitution an optional additional cost can be
    /// paid even if the matching symbol was already removed.
    pub(super) fn color_options(&self, st: &GameState) -> Vec<OptionDesc> {
        let reductions =
            ColorReductions::for_spell(st, self.player, self.payee(), &self.life_for_color);
        for color in Color::ALL {
            let n = reductions.offers[ManaType::from_color(color).index()];
            if n == 0 {
                continue;
            }
            let mut trial = self.clone();
            let options: Vec<_> = (0..=n)
                .filter(|&payments| {
                    trial.life_for_color.push((color, payments));
                    let ok = trial.remaining_payable(st);
                    trial.life_for_color.pop();
                    ok
                })
                .map(|payments| OptionDesc::LifeForColor { color, payments })
                .collect();
            debug_assert!(!options.is_empty(), "the proposed price was payable");
            return options;
        }
        Vec::new()
    }
}
