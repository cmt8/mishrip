//! CR 120.3, 702.15. Damage and its results, including simultaneous lifelink.

use super::*;

/// CR 120.4. The shared properties of a simultaneous damage batch.
pub(super) struct Damage<'a> {
    damage_as_wither: bool,
    damage_losses: &'a [u32],
    lifelink_totals: BTreeMap<ObjectId, u32>,
    pub(super) hits: Vec<(ObjectId, DamageTarget, u32, bool)>,
    pub(super) dealers: BTreeMap<ObjectId, crate::layers::Characteristics>,
}
impl<'a> Damage<'a> {
    pub(super) fn new(st: &GameState, events: &[Proposed], damage_losses: &'a [u32]) -> Self {
        // D-1808. Read the battlefield once for simultaneous hits. The
        // global rule applies to damage, even from a nonpermanent or a
        // departed source. It never changes the source's actual keywords.
        let damage_as_wither = events.iter().any(|ev| {
            matches!(
                ev,
                Proposed::Damage {
                    target: DamageTarget::Object(_),
                    ..
                }
            )
        }) && crate::layers::view(st).values().any(|c| {
            c.abilities.iter().any(|&a| {
                matches!(
                    st.catalog.ability(a),
                    card_model::AbilityDef::DamageAsWither
                )
            })
        });
        // CR 119.9, 702.15b–e. All damage replacements have
        // been applied. A source dealing damage to several
        // recipients at once produces one gain for that batch.
        let mut lifelink_totals = BTreeMap::<ObjectId, u32>::new();
        for ev in events {
            if let Proposed::Damage {
                source,
                amount,
                lifelink: true,
                ..
            } = ev
            {
                let total = lifelink_totals.entry(*source).or_default();
                *total = total.saturating_add(*amount);
            }
        }

        Self {
            damage_as_wither,
            damage_losses,
            lifelink_totals,
            hits: Vec::new(),
            dealers: BTreeMap::new(),
        }
    }

    pub(super) fn deal(
        &mut self,
        st: &mut GameState,
        i: usize,
        event: Proposed,
        lki: &BTreeMap<ObjectId, Lki>,
        caused: &mut Vec<Proposed>,
    ) {
        let Proposed::Damage {
            source,
            deathtouch,
            lifelink,
            target,
            amount,
            combat,
            traits,
            source_lki,
            ..
        } = event
        else {
            unreachable!("dispatched by perform")
        };
        // CR 702.15b: lifelink's life gain is part of the damage event; the source's
        // controller (its owner if it has none) gains the life.
        let gainer = lki
            .get(&source)
            .map(|l| l.controller)
            .or_else(|| source_lki.as_ref().map(|c| c.controller))
            .or_else(|| st.objects.get(&source).map(|o| controller_of(st, o.id)));
        // D-597, D-603. Include departed sources from
        // any zone. Trigger detection checks the zone
        // when a creature on the battlefield is required.
        if let Some(c) = source_lki.as_deref()
            && !st.still_there(source)
        {
            self.dealers.insert(source, c.clone());
        }
        // CR 120.3d: to a creature, with wither or infect, the damage isn't marked.
        let wither = traits.wither || self.damage_as_wither;
        let creature = match target {
            DamageTarget::Object(o) => {
                st.objects
                    .get(&o)
                    .is_some_and(|x| x.zone == Zone::Battlefield)
                    && chars(st, o).is(card_model::CardType::Creature)
            }
            DamageTarget::Player(_) => false,
        };
        crate::actions::execute_in_batch(
            st,
            GameAction::Damage {
                source,
                target,
                amount,
                combat,
                deathtouch,
                infect: traits.infect,
                wither,
            },
            crate::actions::MoveContext::default(),
            Some(&mut self.hits),
            self.damage_losses.binary_search(&(i as u32)).is_ok(),
        );
        // CR 120.4c: what the damage results in, as replaceable events of their
        // own — poison counters for infect to a player (120.3b) and for toxic combat
        // damage to a player (120.3g, in addition), -1/-1 counters for infect or
        // wither to a creature (120.3d).
        if amount > 0 {
            match target {
                DamageTarget::Player(player) => {
                    let poison = if traits.infect { amount } else { 0 }
                        + if combat { traits.toxic } else { 0 };
                    if poison > 0 && st.in_game(player) {
                        caused.push(Proposed::PlayerCounters {
                            by: gainer,
                            player,
                            kind: CounterKind::POISON,
                            count: poison,
                        });
                    }
                }
                DamageTarget::Object(object) => {
                    if creature && (traits.infect || wither) {
                        caused.push(Proposed::PutCounters {
                            by: gainer,
                            from_effect: !combat,
                            object,
                            kind: CounterKind::MinusOne,
                            count: amount,
                        });
                    }
                }
            }
        }
        // Consume each total at the source's first
        // positive hit, preserving distinct source order.
        if lifelink
            && amount > 0
            && let Some(player) = gainer
            && let Some(amount) = self.lifelink_totals.remove(&source)
        {
            let gain = Proposed::GainLife { player, amount };
            let modified = !crate::replacement::applicable(
                st,
                &Pending {
                    event: gain.clone(),
                    applied: Vec::new(),
                },
            )
            .is_empty();
            if modified {
                caused.push(gain);
            } else {
                execute(st, GameAction::GainLife { player, amount });
            }
        }
    }
}
