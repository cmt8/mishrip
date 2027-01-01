//! D-442. CR 115.3, 601.2b–h (2026-11-06). Which sets of
//! targets still permit paying a spell or activation's total cost?

use super::*;
use alloc::collections::BTreeMap;

#[derive(Clone, Copy, Default)]
struct Price {
    life: u32,
    mana: u32,
}

impl Price {
    fn dominates(self, other: Self) -> bool {
        self.life <= other.life && self.mana <= other.mana
    }
}

#[derive(Default)]
struct Charge {
    direct: Price,
    shared: Vec<usize>,
}

#[derive(Default)]
struct Charges {
    /// D-1430. Available once when any of your creatures is selected.
    creature_activation_cut: u32,
    targets: BTreeMap<Target, Charge>,
    /// CR 601.2h. Distinct additional costs even if the same
    /// permanent grants more than one such ability.
    life_prices: Vec<(Target, u32)>,
    groups: Vec<u32>,
}

impl Charges {
    fn add(&self, price: &mut Price, paid: &mut Vec<usize>, charge: &Charge) {
        price.life = price.life.saturating_add(charge.direct.life);
        price.mana = price.mana.saturating_add(charge.direct.mana);
        for &i in &charge.shared {
            if let Err(at) = paid.binary_search(&i) {
                paid.insert(at, i);
                price.mana = price.mana.saturating_add(self.groups[i]);
            }
        }
    }

    fn chosen(&self, targets: &[Target]) -> (Price, Vec<usize>) {
        let mut price = Price::default();
        let mut paid = Vec::new();
        for (target, charge) in &self.targets {
            if targets.contains(target) {
                self.add(&mut price, &mut paid, charge);
            }
        }
        (price, paid)
    }
}

/// CR 113.2c, 601.2f. Charge each layered ability once. Merge
/// groups protecting the same objects. A single protected object
/// requires no separate group state during the search.
fn charges(st: &GameState, p: PlayerId, activation: bool) -> Charges {
    use card_model::TaxTargets;
    let mut out = Charges::default();
    let view = crate::layers::view(st);
    let mut groups = BTreeMap::<Vec<Target>, u32>::new();
    let battlefield = |id| st.object(id).zone == Zone::Battlefield;
    for (&id, c) in view.iter() {
        if !battlefield(id) {
            continue;
        }
        if c.controller == p {
            if activation && first_creature_activation(st, p) {
                for &a in &c.abilities {
                    if let AbilityDef::ActivationReduction {
                        group: card_model::ActivationGroup::FirstTargetingYourCreature,
                        amount: Some(n),
                        ..
                    } = st.catalog.ability(a)
                    {
                        out.creature_activation_cut =
                            out.creature_activation_cut.saturating_add(*n);
                    }
                }
            }
            continue;
        }
        for &a in &c.abilities {
            match st.catalog.ability(a) {
                AbilityDef::TargetLife(n) if !activation => {
                    let cost = &mut out.targets.entry(Target::Object(id)).or_default().direct;
                    cost.life = cost.life.saturating_add(*n);
                    out.life_prices.push((Target::Object(id), *n));
                }
                AbilityDef::TargetTax {
                    targets,
                    amount,
                    activated,
                } if *activated == activation => {
                    let mut objects = if *targets == TaxTargets::This {
                        vec![Target::Object(id)]
                    } else {
                        view.iter()
                            .filter_map(|(&other, card)| {
                                (card.controller == c.controller
                                    && battlefield(other)
                                    && match targets {
                                        TaxTargets::YouOrYourPermanents => true,
                                        TaxTargets::This => false,
                                        TaxTargets::Commanders => st.is_commander(other),
                                        TaxTargets::Subtype(kind) => card.has_subtype(kind.name()),
                                        TaxTargets::CreaturesOrPlaneswalkers => {
                                            card.is(CardType::Creature)
                                                || card.is(CardType::Planeswalker)
                                        }
                                    })
                                .then_some(Target::Object(other))
                            })
                            .collect()
                    };
                    // CR 601.2f (2026-11-06). Keep the player in
                    // this same group so it can be charged only once.
                    if *targets == TaxTargets::YouOrYourPermanents {
                        objects.push(Target::Player(c.controller));
                    }
                    match objects.as_slice() {
                        [] => {}
                        [one] => {
                            let cost = &mut out.targets.entry(*one).or_default().direct;
                            cost.mana = cost.mana.saturating_add(*amount);
                        }
                        _ => {
                            let total = groups.entry(objects).or_default();
                            *total = total.saturating_add(*amount);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for (objects, amount) in groups {
        let index = out.groups.len();
        out.groups.push(amount);
        for target in objects {
            out.targets.entry(target).or_default().shared.push(index);
        }
    }
    out
}

/// D-895. Quote the largest reduction available on one creature.
/// Once the target is fixed, use only its own attached Auras.
pub(super) fn aura_discount(st: &GameState, p: PlayerId, chosen: Option<&[Target]>) -> u32 {
    let board = crate::layers::view(st);
    let mut savings = BTreeMap::<ObjectId, u32>::new();
    for id in &st.zones.battlefield {
        let c = &board[id];
        if c.controller == p
            && let Some(host) = c.attached_to
            && chosen.is_none_or(|targets| targets.contains(&Target::Object(host)))
            && board
                .get(&host)
                .is_some_and(|card| card.is(CardType::Creature))
        {
            for &a in &c.abilities {
                if let AbilityDef::EnchantedAuraDiscount(n) = st.catalog.ability(a) {
                    let sum = savings.entry(host).or_default();
                    *sum = sum.saturating_add(*n);
                }
            }
        }
    }
    savings.into_values().max().unwrap_or(0)
}

/// D-1119. The smallest X on the other side of each protection
/// threshold. Source mana values are monotone, eligibility need not be.
fn protection_starts(st: &GameState, card: ObjectId, face: u8) -> Vec<u32> {
    use card_model::Quality;
    let mut starts = Vec::new();
    // A normal fixed-value spell doesn't need a projected layer walk.
    let object = st.object(card);
    if object.copy.is_none()
        && !st
            .catalog
            .get(st.catalog.face(object.visible_card(), face))
            .mana_cost
            .as_ref()
            .is_some_and(ManaCost::has_x)
    {
        return starts;
    }
    let spell = crate::layers::chars_as(st, card, face);
    let base = spell.mana_value_with_x(0);
    let per = spell.mana_value_with_x(1).saturating_sub(base);
    if per == 0 {
        return starts;
    }
    let mut record = |quality| {
        let first = match quality {
            Quality::ManaValueAtMost(n) if n >= base && n < u32::MAX => n + 1,
            Quality::ManaValueAtLeast(n) if n > base => n,
            _ => return,
        };
        starts.push((first - base).div_ceil(per));
    };
    for &id in &st.zones.battlefield {
        for &keyword in &chars(st, id).keywords {
            if let Keyword::Protection(q) = keyword {
                record(q);
            }
        }
    }
    for p in &st.players {
        for q in crate::players::protections(st, p.id) {
            record(q);
        }
    }
    starts.sort_unstable();
    starts.dedup();
    starts
}

/// CR 601.2b. A pre-announcement feasibility bound. The price
/// check later asks for the full assignment at one particular X.
pub(super) fn before_x(
    st: &GameState,
    filter: &card_model::TargetFilter,
    player: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> Vec<Target> {
    let mut legal = candidates(st, filter, player, this, source);
    if source.is_none()
        && let Some(card) = this
        && st
            .stack_object(card)
            .is_some_and(|so| matches!(so.kind, crate::stack::StackKind::Spell))
    {
        for x in protection_starts(st, card, st.object(card).face) {
            for t in crate::targeting::candidates_at_x(st, filter, player, this, source, Some(x)) {
                if !legal.contains(&t) {
                    legal.push(t);
                }
            }
        }
    }
    legal
}

pub(super) fn applies(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    body: Option<&Body>,
    gift: Option<&Body>,
) -> bool {
    let mut targets = body
        .into_iter()
        .chain(gift)
        .flat_map(Body::modes)
        .flat_map(|m| &m.targets)
        .peekable();
    targets.peek().is_some()
        && (targets.any(|f| f.mana_ceiling_x() || f.mana_value_x_offset().is_some())
            || !protection_starts(st, card, face).is_empty()
            || !charges(st, p, false).targets.is_empty()
            || crate::players::creature_discount(st, p) > 0
            || crate::layers::chars_as(st, card, face).has_subtype("Aura")
                && aura_discount(st, p, None) > 0)
}

/// CR 602.2b. Equip only targets a creature you control, so
/// opponents' increases cannot apply to it.
/// Return the projected reduction if target-dependent pricing is needed.
pub(super) fn activation_price(st: &GameState, p: PlayerId, id: AbilityId) -> Option<u32> {
    let AbilityDef::Activated {
        cost,
        body,
        equip: false,
        ..
    } = st.catalog.ability(id)
    else {
        return None;
    };
    let mut targets = body.modes().iter().flat_map(|m| &m.targets).peekable();
    if targets.peek().is_none() {
        return cost.positive_x.then_some(0);
    }
    let taxes = charges(st, p, true);
    (cost.positive_x
        || targets.any(card_model::TargetFilter::ceiling_x)
        || !taxes.targets.is_empty()
        || taxes.creature_activation_cut > 0)
        .then_some(taxes.creature_activation_cut)
}

/// Each set requires a number of distinct targets. Separate
/// sets can reuse an object, paying for it only once.
#[derive(Clone)]
struct Need {
    choices: Vec<Target>,
    min: usize,
    // D-231 only permits independent, fixed groups for
    // the spell's own discount. Can two rebates use separate
    // targets of this very group?
    multiple: bool,
}

/// CR 115.3. Each target can fill one slot in each separate
/// group of choices. Track deficits and which shared taxes are
/// already paid. Keep alternatives trading life for mana, discarding
/// only prices for which another requires no more of either.
fn affordable(
    taxes: &Charges,
    chosen: &[Target],
    needs: &[Need],
    cut: u32,
    pay: &mut dyn FnMut(Price, u32) -> bool,
) -> bool {
    let mut missing = Vec::new();
    for n in needs {
        let free = n
            .choices
            .iter()
            .filter(|t| !taxes.targets.contains_key(t) || chosen.contains(t))
            .count();
        if free < n.min {
            missing.push((n, n.min - free));
        }
    }
    let (base, paid) = taxes.chosen(chosen);
    if missing.is_empty() {
        return pay(base, cut);
    }
    let start = missing.iter().map(|(_, n)| *n).collect::<Vec<_>>();
    let mut prices = BTreeMap::from([((start, paid), vec![base])]);
    for (target, charge) in &taxes.targets {
        if chosen.contains(target) {
            continue;
        }
        let mut next = Vec::new();
        for ((need, paid), options) in &prices {
            let mut after = need.clone();
            for (i, (set, _)) in missing.iter().enumerate() {
                if set.choices.contains(target) {
                    after[i] = after[i].saturating_sub(1);
                }
            }
            if after == *need {
                continue;
            }
            for mut price in options.iter().copied() {
                let mut used = paid.clone();
                taxes.add(&mut price, &mut used, charge);
                if after.iter().all(|&n| n == 0) {
                    if pay(price, cut) {
                        return true;
                    }
                } else {
                    next.push(((after.clone(), used), price));
                }
            }
        }
        for (state, price) in next {
            let options = prices.entry(state).or_default();
            if !options.iter().any(|old| old.dominates(price)) {
                options.retain(|&old| !price.dominates(old));
                options.push(price);
            }
        }
    }
    false
}

impl CastFrame {
    /// D-317. Two differently restricted targets of an ordered pair
    /// need one candidate for each filter and at least two in their union.
    fn target_needs(&self, st: &GameState, body: &Body, x: u32, kicks: u32) -> Vec<Need> {
        let mut needs = Vec::new();
        let legal = |filter| {
            let mut options = crate::targeting::candidates_at_x(
                st,
                filter,
                self.player,
                self.object,
                ability_source(st, &self.source),
                Some(x),
            );
            crate::targeting::restrict_x(st, filter, x, &mut options);
            options
        };
        for (k, &m) in self.modes.iter().enumerate() {
            if self.targets_closed.get(k) == Some(&true) {
                continue;
            }
            let mode = &body.modes()[m as usize];
            let picked = self.targets.get(k).map_or(&[][..], Vec::as_slice);
            if let Some(bound) = mode.variable_targets() {
                let mut choices = legal(&mode.targets[0]);
                if let Some(required) = bound.per_seat() {
                    let next = self.target_gaps.slot(k, picked.len());
                    for seat in st.players.iter().skip(next).filter(|p| {
                        !p.has_lost
                            && (p.id != self.player
                                || !matches!(
                                    bound,
                                    card_model::VariableTargets::PerOpponent { .. }
                                ))
                    }) {
                        needs.push(Need {
                            choices: choices
                                .iter()
                                .copied()
                                .filter(|&t| crate::targeting::for_seat(st, t, seat.id.index()))
                                .collect(),
                            min: usize::from(required),
                            multiple: false,
                        });
                    }
                    continue;
                }
                let limit = if bound == card_model::VariableTargets::OnePlusKicks {
                    kicks
                } else if let card_model::VariableTargets::UpToArtifactsOfType(kind) = bound {
                    super::artifact_count(st, self.player, kind)
                } else if bound == card_model::VariableTargets::UpToOpponentCount {
                    st.opponents(self.player).len() as u32
                } else if let card_model::VariableTargets::UpToControlledType(ty) = bound {
                    super::controlled_type_count(st, self.player, ty)
                } else if bound == card_model::VariableTargets::UpToGreatestPower {
                    super::greatest_creature_power(st, self.player)
                } else {
                    x
                };
                let (min, max) = bound.bounds(limit, choices.len());
                if picked.len() < max || picked.len() < min {
                    choices.retain(|t| !picked.contains(t));
                    needs.push(Need {
                        choices,
                        min: min.saturating_sub(picked.len()),
                        multiple: max > picked.len() + 1,
                    });
                }
                continue;
            }
            let mut i = self.target_gaps.slot(k, picked.len());
            while i < mode.targets.len() {
                let mut choices = legal(&mode.targets[i]);
                let mut min = 1;
                let mut end = i + 1;
                let mut multiple = false;
                if let Some(g) = mode.group_of(i) {
                    let taken = &picked[self
                        .target_gaps
                        .before(k, g.first as usize)
                        .min(picked.len())..];
                    if let Some(pair) = g.pair {
                        crate::targeting::pair_candidates(st, pair, &mut choices, taken);
                    }
                    if g.one_graveyard {
                        crate::targeting::one_graveyard(st, &mut choices, taken, g.min as usize);
                    }
                    choices.retain(|t| !taken.contains(t));
                    min = usize::from(g.min).saturating_sub(taken.len());
                    end = usize::from(g.first) + usize::from(g.count);
                    multiple = end > i + 1;
                    if let Some(partner) = mode.distinct_partner(i) {
                        let second = legal(partner);
                        needs.push(Need {
                            choices: choices.clone(),
                            min: 1,
                            multiple: false,
                        });
                        choices.extend_from_slice(&second);
                        choices.sort_unstable();
                        choices.dedup();
                        needs.push(Need {
                            choices: second,
                            min: 1,
                            multiple: false,
                        });
                    }
                }
                needs.push(Need {
                    choices,
                    min,
                    multiple,
                });
                i = end;
            }
        }
        needs
    }

    /// A qualifying target for a generic mana reduction can itself
    /// require life. Check both prices, never independently assume
    /// the largest discount and the smallest life payment.
    fn priced(
        &self,
        st: &GameState,
        body: Option<&Body>,
        x: u32,
        kicks: u32,
        mut pay: impl FnMut(Price, u32) -> bool,
    ) -> bool {
        let Some(body) = body.filter(|_| self.target_life.is_some()) else {
            return pay(Price::default(), self.discount);
        };
        self.price_pairs(st, body, x, kicks, &mut pay)
    }

    /// D-563. Two cheap targets might not form a legal pair.
    /// Commit a provisional first choice before pricing the rest.
    fn price_pairs(
        &self,
        st: &GameState,
        body: &Body,
        x: u32,
        kicks: u32,
        pay: &mut dyn FnMut(Price, u32) -> bool,
    ) -> bool {
        for (k, &m) in self.modes.iter().enumerate() {
            let mode = &body.modes()[m as usize];
            if mode.groups.iter().any(|g| g.pair.is_some())
                && self.targets.get(k).is_none_or(Vec::is_empty)
            {
                return crate::targeting::candidates_at_x(
                    st,
                    &mode.targets[0],
                    self.player,
                    self.object,
                    ability_source(st, &self.source),
                    Some(x),
                )
                .into_iter()
                .any(|t| {
                    let mut trial = self.clone();
                    trial.targets.resize_with(self.modes.len(), Vec::new);
                    trial.targets[k].push(t);
                    trial.price_pairs(st, body, x, kicks, pay)
                });
            }
        }
        let activation = matches!(self.source, CastSource::Ability { .. });
        let taxes = charges(st, self.player, activation);
        let chosen = self.targets.iter().flatten().copied().collect::<Vec<_>>();
        let needs = self.target_needs(st, body, x, kicks);
        if activation {
            if taxes.creature_activation_cut == 0
                || chosen.iter().any(|&t| your_creature(st, self.player, t))
            {
                return affordable(&taxes, &chosen, &needs, self.discount, pay);
            }
            let base = ActivationDiscount::best(st, self.player, &self.source, 0).amount;
            if affordable(&taxes, &chosen, &needs, base, pay) {
                return true;
            }
            // CR 601.2c,f. The discounted option requires a legal
            // creature in a slot still open, even an optional one.
            let choices = needs
                .iter()
                .flat_map(|need| need.choices.iter().copied())
                .filter(|&t| your_creature(st, self.player, t))
                .collect::<Vec<_>>();
            if choices.is_empty() {
                return false;
            }
            let mut with_creature = needs;
            with_creature.push(Need {
                choices,
                min: 1,
                multiple: false,
            });
            return affordable(&taxes, &chosen, &with_creature, self.discount, pay);
        }
        let spell = self.object.expect("spell on stack");
        // CR 115.1b. Check each candidate for the Aura's one
        // required target with both its own tax and its own reduction.
        if chosen.is_empty()
            && let [need] = needs.as_slice()
            && need.min == 1
            && chars(st, spell).has_subtype("Aura")
            && aura_discount(st, self.player, None) > 0
        {
            return need.choices.iter().any(|t| {
                let target = core::slice::from_ref(t);
                affordable(&taxes, target, &[], self.earned_discount(st, target), pay)
            });
        }
        let base = self.earned_discount(st, &chosen);
        if affordable(&taxes, &chosen, &needs, base, pay) {
            return true;
        }
        if base == self.discount {
            return false;
        }
        let creature = |&t: &Target| {
            matches!(t,Target::Object(id) if
            st.objects.get(&id).is_some_and(|o|o.zone==Zone::Battlefield) &&
            chars(st,id).is(CardType::Creature))
        };
        let valid = self.target_reduction(st);
        let printed = |&t: &Target| {
            valid.is_some_and(|f| {
                crate::targeting::describes(st, f, t, self.player, Some(spell), None)
            })
        };
        let open = needs
            .iter()
            .flat_map(|n| n.choices.iter().copied())
            .collect::<Vec<_>>();
        // A tentative new strive target also increases the cost.
        // Once it is a creature the entire discount is fixed.
        if !chosen.is_empty() && st.card_def(spell).extra_target_cost().is_some() {
            return open.iter().filter(|t| creature(t)).any(|&t| {
                let mut f = self.clone();
                f.targets[0].push(t);
                f.remaining_payable(st)
            });
        }
        if valid.is_none() {
            // No competing target discount. Requiring a creature
            // in any open group is sufficient, even for X targets.
            let choices = open.into_iter().filter(creature).collect();
            let mut rest = needs;
            rest.push(Need {
                choices,
                min: 1,
                multiple: false,
            });
            return affordable(&taxes, &chosen, &rest, self.discount, pay);
        }
        // CR 115.3. A single target may earn one or both
        // discounts. Force the candidate into the relevant group
        // before asking whether a second target can supply the rest.
        for (i, n) in needs.iter().enumerate() {
            for &t in &n.choices {
                if !creature(&t) && !printed(&t) {
                    continue;
                }
                let mut selected = chosen.clone();
                selected.push(t);
                let cut = self.earned_discount(st, &selected);
                if cut <= base {
                    continue;
                }
                let mut rest = needs.clone();
                rest[i].min = rest[i].min.saturating_sub(1);
                if rest[i].multiple {
                    rest[i].choices.retain(|&other| other != t);
                } else {
                    rest[i].choices.clear();
                }
                if affordable(&taxes, &selected, &rest, cut, pay) {
                    return true;
                }
                if cut == self.discount {
                    continue;
                }
                // Printed reductions require independent fixed
                // groups. At most one other rebate remains.
                let first_is_creature = creature(&t);
                let candidates = rest
                    .iter()
                    .flat_map(|n| n.choices.iter().copied())
                    .filter(|t| {
                        if first_is_creature {
                            printed(t)
                        } else {
                            creature(t)
                        }
                    })
                    .collect();
                rest.push(Need {
                    choices: candidates,
                    min: 1,
                    multiple: false,
                });
                if affordable(&taxes, &selected, &rest, self.discount, pay) {
                    return true;
                }
            }
        }
        false
    }

    /// CR 109.2, 601.2f. Only creature permanents qualify. Keep
    /// reductions from choices such as a harmonize tap intact.
    pub(super) fn earned_discount(&self, st: &GameState, chosen: &[Target]) -> u32 {
        let spell = self.object.expect("announced");
        let mut total = self.discount;
        if !chosen.iter().any(|t|matches!(t,Target::Object(id) if
            st.objects.get(id).is_some_and(|o|o.zone==Zone::Battlefield)&&chars(st,*id).is(CardType::Creature))){
            total=total.saturating_sub(crate::players::creature_discount(st,self.player));
        }
        if self.target_reduction(st).is_some()
            || chars(st, spell).has_subtype("Aura") && aura_discount(st, self.player, None) > 0
        {
            let actual = reductions(
                st,
                self.player,
                spell,
                st.object(spell).face,
                self.alt,
                Some(chosen),
            )
            .expect("announced")
            .0;
            let offered = cost_reduction(st, self.player, spell, st.object(spell).face, self.alt);
            total = total.saturating_sub(offered.saturating_sub(actual));
        }
        total
    }

    /// Use the spell's announced identity, or retain the activation's
    /// original source and ability even before placing it on the stack.
    pub(super) fn priced_source(&self) -> CastSource {
        if self.source.spell().is_some() {
            CastSource::Card(self.object.expect("announced"))
        } else {
            self.source.clone()
        }
    }

    /// Can this selection be completed to the mandatory number
    /// of modes? A single additional mode may supply a
    /// creature target that reduces the price of the whole spell.
    pub(super) fn modes_payable(
        &mut self,
        st: &GameState,
        prop: &Proposal,
        legal: &[u8],
        min: usize,
    ) -> bool {
        if self.modes.len() + legal.len() < min {
            return false;
        }
        if self.modes.len() >= min {
            let source = self.priced_source();
            if self.initial_payment(st, prop, &source, 0, true) {
                return true;
            }
            // One extra mode is enough to expose a possible
            // creature discount. Printed reductions are nonmodal.
            if legal.is_empty() || self.modes.len() > min || !self.has_creature_discount(st) {
                return false;
            }
            let Some(Body::Modal { max, more, .. }) = prop.body.as_ref() else {
                return false;
            };
            let max = more
                .as_ref()
                .filter(|m| {
                    crate::triggers::condition_holds(
                        st,
                        Some(&m.only_if),
                        self.player,
                        self.object.expect("announced"),
                    )
                })
                .map_or(*max, |m| m.max);
            if self.modes.len() >= usize::from(max) {
                return false;
            }
        }
        for (i, &index) in legal.iter().enumerate() {
            if self.modes.contains(&index) {
                continue;
            }
            self.modes.push(index);
            let ok = self.modes_payable(st, prop, &legal[i + 1..], min);
            self.modes.pop();
            if ok {
                return true;
            }
        }
        false
    }

    /// CR 601.2b, 700.2d, 702.172a. Price each group with exactly its
    /// additional mana and its own targets, including life paid
    /// for targeting distinct opposing permanents (D-368, D-442).
    pub(super) fn group_options(
        &mut self,
        st: &GameState,
        prop: &Proposal,
    ) -> Option<Vec<OptionDesc>> {
        let source = self.priced_source();
        prop.mode_groups(st, self.player, &source, |modes, cost| {
            let prior = core::mem::replace(&mut self.modes, modes.to_vec());
            let ok = self.addition_payable(st, prop, cost);
            self.modes = prior;
            ok
        })
    }

    pub(super) fn initial_price(&mut self, st: &GameState, prop: &Proposal) -> bool {
        let Some(body) = &prop.body else { return false };
        if let Some(choices) = self.group_options(st, prop) {
            return !choices.is_empty();
        }
        let legal = legal_modes(
            st,
            body,
            self.player,
            self.object,
            ability_source(st, &self.source),
            self.source.mode_key(),
            prop.permission_min_x,
        );
        let min = match body {
            Body::Effect(_) | Body::RandomMode(_) | Body::DistinctOpponentModes(_) => 1,
            Body::Fused(_) | Body::Simultaneous(_) | Body::OptionalPlayerPair(_) => 2,
            Body::Modal { min, .. } => *min as usize,
        };
        self.modes_payable(st, prop, &legal, min)
    }

    /// CR 601.2b. Each choice of optional, additional or repeated
    /// payment still needs a complete target assignment.
    pub(super) fn addition_payable(&self, st: &GameState, prop: &Proposal, cost: &Cost) -> bool {
        self.addition_for_kicks(st, prop, cost, 0)
    }

    pub(super) fn announced_kicks(&self, st: &GameState) -> u32 {
        self.object
            .and_then(|id| st.stack_object(id))
            .map_or(0, |so| so.multikicker())
    }

    /// Price a proposed number of payments before it is recorded
    /// on the stack object. Each payment can require a taxed target.
    pub(super) fn addition_for_kicks(
        &self,
        st: &GameState,
        prop: &Proposal,
        cost: &Cost,
        kicks: u32,
    ) -> bool {
        self.chosen_payment(st, &prop.clone().with_addition(cost), kicks)
    }

    /// D-1785. Also test a specific reserved hand card after an
    /// additional payment and all modes have been selected.
    pub(super) fn chosen_payment(&self, st: &GameState, prop: &Proposal, kicks: u32) -> bool {
        let source = self.priced_source();
        if self.target_life.is_none() {
            return prop.payable(st, self.player, &source, self.tax, self.discount);
        }
        self.initial_payment(st, prop, &source, kicks, false)
    }

    /// D-885, D-952. The same X must permit both the activation
    /// payment and the required targets.
    pub(super) fn choice_x_price(&self, st: &GameState, prop: &Proposal, x: u32) -> bool {
        let mut extra = prop.clone();
        extra.priced_x = Some(x);
        extra.extra.set_choice_count(x);
        self.priced(st, prop.body.as_ref(), x, 0, |price, cut| {
            extra.payable(
                st,
                self.player,
                &self.source,
                self.tax.saturating_add(price.mana),
                cut,
            )
        })
    }

    /// D-1011. An additional legal target can open a new
    /// payable range, even if cheaper X values had no completion.
    pub(super) fn target_x_starts(&self, st: &GameState, prop: &Proposal) -> Vec<u32> {
        let mut values = Vec::new();
        if let Some(id) = self.object
            && self.source.spell().is_some()
            && prop.cost.as_ref().is_some_and(ManaCost::has_x)
        {
            values = protection_starts(st, id, st.object(id).face);
        }
        if let Some(body) = &prop.body {
            for &m in &self.modes {
                let [filter] = body.modes()[m as usize].targets.as_slice() else {
                    continue;
                };
                if filter.ceiling_x() {
                    for t in before_x(
                        st,
                        filter,
                        self.player,
                        self.object,
                        ability_source(st, &self.source),
                    ) {
                        if let Target::Object(id) = t {
                            values.push(crate::targeting::target_x_floor(st, filter, id));
                        }
                    }
                }
            }
        }
        values.sort_unstable();
        values.dedup();
        values
    }

    /// CR 601.2b–c. Zero is usually the cheapest X, except
    /// when X=1 opens a creature target. A mana-value filter
    /// instead constrains the price to a discrete set of X values.
    fn initial_payment(
        &self,
        st: &GameState,
        prop: &Proposal,
        source: &CastSource,
        kicks: u32,
        check_additions: bool,
    ) -> bool {
        if prop.extra.pays_object_mana_value_x() {
            return prop
                .object_mana_values(st, self.player, source, self.tax, self.discount)
                .into_iter()
                .any(|x| self.choice_x_price(st, prop, x));
        }
        let limits = prop.x_requirements(st, self.player, source);
        let values = prop
            .target_values(st, self.player, source)
            .unwrap_or_else(|| {
                let mut values = if self.can_discount_x(st, prop) {
                    vec![limits.next(0), limits.next(1)]
                } else {
                    vec![limits.next(u32::from(prop.extra.positive_x))]
                };
                if prop.cost.as_ref().is_some_and(ManaCost::has_x)
                    || prop.extra.choice_x.is_some()
                    || prop.extra.remove_x_counters.is_some()
                {
                    values.extend(
                        prop.reductions
                            .starts()
                            .chain(self.target_x_starts(st, prop))
                            .map(|x| limits.next(x)),
                    );
                }
                values
            });
        values.into_iter().any(|x| {
            if !limits.permits(x) || (prop.extra.positive_x && x == 0) {
                return false;
            }
            self.priced(st, prop.body.as_ref(), x, kicks, |price, cut| {
                let tax = self.tax.saturating_add(price.mana);
                let mut prop = prop.clone();
                prop.priced_x = Some(x);
                prop.extra.set_choice_count(x);
                prop.price_x_counters(x);
                if prop.extra.life_x {
                    prop.extra.life = prop.extra.life.saturating_add(x);
                }
                prop.extra.life = prop.extra.life.saturating_add(price.life);
                prop.extra.life <= i32::MAX as u32
                    && if check_additions {
                        prop.can_begin(st, self.player, source, tax, cut)
                    } else {
                        prop.payable(st, self.player, source, tax, cut)
                    }
            })
        })
    }

    fn has_creature_discount(&self, st: &GameState) -> bool {
        if self.source.spell().is_some() {
            crate::players::creature_discount(st, self.player) > 0
        } else {
            matches!(self.source, CastSource::Ability { .. })
                && charges(st, self.player, true).creature_activation_cut > 0
        }
    }

    pub(super) fn can_discount_x(&self, st: &GameState, prop: &Proposal) -> bool {
        self.target_life.is_some()
            && prop.cost.as_ref().is_some_and(|p| p.has_x())
            && prop.body.as_ref().is_some_and(|body| {
                self.modes.iter().any(|&k| {
                    matches!(
                        body.modes()[k as usize].variable_targets(),
                        Some(
                            card_model::VariableTargets::ExactlyX
                                | card_model::VariableTargets::UpToX
                        )
                    )
                })
            })
            && self.has_creature_discount(st)
    }

    /// Hybrid, Phyrexian and X announcements already account for
    /// the best possible discount. Adjust generic mana only.
    pub(super) fn priced_goal(
        &self,
        st: &GameState,
        prop: &Proposal,
        x: u32,
        g: &PayGoal,
        groups: &[(card_model::Color, u32)],
        floor: bool,
    ) -> bool {
        if self.target_life.is_none() {
            return can_finish(
                st,
                self.player,
                g,
                groups,
                floor,
                &self.life_for_color,
                prop.activations,
            );
        }
        let activation = matches!(self.source, CastSource::Ability { .. })
            .then(|| ActivationDiscount::best(st, self.player, &self.source, 0));
        self.priced(
            st,
            prop.body.as_ref(),
            x,
            self.announced_kicks(st),
            |price, cut| {
                let mut g = g.clone();
                g.life = g.life.saturating_add(price.life);
                let tax = self.tax.saturating_add(price.mana);
                let floor = activation.map_or(floor, |base| {
                    base.minimum_one
                        && cut <= base.amount
                        && (floor || tax > 0 || requirement(&prop.cost, x).generic > 0)
                });
                if prop.extra.spend_chosen || prop.extra.spend_x_color.is_some() {
                    // First compute the final price, including target taxes.
                    g.req = total(&prop.cost, x, tax, cut);
                    if floor && g.req.total() == 0 {
                        g.req.generic = 1;
                    }
                    if !prop.restrict_payment(&mut g.req, tax) {
                        return false;
                    }
                } else if cut != self.discount || price.mana > 0 {
                    g.req.generic = total(&prop.cost, x, tax, cut).generic;
                }
                g.life <= i32::MAX as u32
                    && can_finish(
                        st,
                        self.player,
                        &g,
                        groups,
                        floor,
                        &self.life_for_color,
                        prop.activations,
                    )
            },
        )
    }

    pub(super) fn remaining_payable(&self, st: &GameState) -> bool {
        let prop = self.proposal(st);
        let g = goal(
            st,
            &self.source,
            &prop,
            self.payee(),
            &self.requirement(&prop),
            self.x,
        );
        self.priced_goal(st, &prop, self.x, &g, &[], false)
    }

    /// CR 601.2f. Freeze the price before the first mana ability.
    pub(super) fn lock_target_life(&mut self, st: &GameState, targets: &[Target]) {
        if self.target_life.is_some() {
            let taxes = charges(
                st,
                self.player,
                matches!(self.source, CastSource::Ability { .. }),
            );
            let (price, _) = taxes.chosen(targets);
            self.target_life = Some(price.life);
            if price.life > 0 && taxes.life_prices.len() > 1 {
                self.target_life_parts = taxes
                    .life_prices
                    .into_iter()
                    .filter_map(|(t, n)| (n > 0 && targets.contains(&t)).then_some(n))
                    .collect();
                if self.target_life_parts.len() == 1 {
                    self.target_life_parts.clear();
                }
            }
            if price.mana > 0 && self.source.spell().is_some() {
                // Event::SpellCast reports only the commander component.
                self.commander_component.get_or_insert(self.tax);
            }
            self.tax = self.tax.saturating_add(price.mana);
        }
    }
}
