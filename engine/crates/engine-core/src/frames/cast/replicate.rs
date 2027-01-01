//! CR 601.2b, 702.56. See docs/rules-notes/d2403-granted-replicate.md.
use super::*;
use card_model::{ManaSymbol, Trigger};

impl CastFrame {
    /// At announcement the selected face is already on the stack.
    /// Another grant cannot appear between these decisions. No mana
    /// abilities or costs are executed until the total has been fixed.
    pub(super) fn replicate_grant(
        &self,
        st: &GameState,
        index: usize,
    ) -> Option<(AbilityId, ManaCost)> {
        let grant = self.stack_cast_grant(st, &Trigger::CastThisReplicate, index)?;
        let view = crate::layers::view(st);
        let spell = view.get(&self.object?)?;
        // CR 107.3, 118.6. Missing and zero costs differ. All
        // instances of X take the value already chosen for the spell.
        let mut unit = spell.mana_cost.clone()?;
        for symbol in &mut unit.symbols {
            if *symbol == ManaSymbol::X {
                *symbol = ManaSymbol::Generic(self.x);
            }
        }
        Some((grant, unit))
    }

    /// Check each whole additional payment against the complete bill,
    /// including printed costs, previous grants, taxes and reductions.
    pub(super) fn replicate_limit(&self, st: &GameState, unit: &ManaCost) -> u32 {
        if unit.mana_value() == 0 {
            // CR 118.5. The player may name any finite representable
            // number. Do not expand a zero price into that many symbols.
            return u32::MAX;
        }
        let mut price = self.proposal(st);
        price.priced_x = Some(self.x);
        // X-specific discounts and taxes were fixed on leaving X.
        price.reductions = XAdjustments::default();
        let open = ManaRequirement {
            generic: u32::MAX,
            ..Default::default()
        };
        let g = goal(st, &self.source, &price, self.payee(), &open, self.x);
        let bound = self.discount.saturating_add(
            ColorReductions::for_spell(st, self.player, self.payee(), &[]).upper_bound(),
        );
        // Each nonzero payment needs at least one resource. Hybrid
        // prices can use fewer resources than their mana value.
        let mut limit = super::super::mana::finite_x_limit(st, self.player, &g, bound);
        if unit.has_phyrexian() {
            limit = limit.saturating_add(st.player(self.player).life.max(0) as u32 / 2);
        }
        let mut max = 0;
        while max < limit {
            price
                .cost
                .get_or_insert_default()
                .symbols
                .extend_from_slice(&unit.symbols);
            if !self.chosen_payment(st, &price, self.announced_kicks(st)) {
                break;
            }
            max += 1;
        }
        max
    }

    pub(super) fn record_replicate(
        &mut self,
        st: &mut GameState,
        grant: AbilityId,
        mut unit: ManaCost,
        count: u32,
    ) {
        let object = self.object.expect("announced spell");
        execute(
            st,
            GameAction::NoteGrantedReplicate {
                object,
                grant,
                count,
            },
        );
        if count == 0 {
            return;
        }
        if unit.mana_value() != 0 {
            unit.symbols = unit.symbols.repeat(count as usize);
        }
        self.add_granted_mana(st, object, unit);
    }
}
