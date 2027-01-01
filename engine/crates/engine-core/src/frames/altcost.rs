//! Alternative costs (CR 118.9, 601.2b, 601.2f (2026-11-06)): "rather than pay this spell's
//! mana cost", "without paying its mana cost", flashback (702.34a), evoke (702.74a),
//! overload (702.96a). Text: docs/rules-notes/118.9-alternative-costs.md; D-072.
//!
//! An alternative cost is chosen as the player begins to cast the spell — it is its own
//! priority option (`OptionDesc::CastWith`), so the choice is announced before anything
//! else (CR 601.2b) and is only offered when the cast could be completed with it (D-019).
//! It yields an ordinary mana cost and extra costs for the cast frame to pay: nothing in
//! the payment is specific to it. Commander tax and cost reductions still apply (CR 118.9d,
//! 903.8); with no mana cost there is no X to announce (CR 107.3b).

use crate::ids::{ObjectId, PlayerId};
use crate::state::GameState;
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::{AbilityDef, AbilityId, AltCost, AltKind, AltKindName, Body, Cost, ManaCost};

/// D-1839. Retain every applicable grant, including when the card's
/// own evoke price was chosen. Two instances give two triggers but
/// indistinguishable casting choices (CR 113.2c, 611.3d, 702.74a).
pub(crate) fn hand_evokes(st: &GameState, card: ObjectId, face: u8) -> Vec<AbilityId> {
    let collect = |c: &crate::layers::Characteristics| {
        c.abilities
            .iter()
            .copied()
            .filter(|&id| {
                id.granted
                    && matches!(
                        st.catalog.ability(id),
                        AbilityDef::AlternativeCost(AltCost {
                            kind: AltKind::Evoke,
                            ..
                        })
                    )
            })
            .collect()
    };
    if st.object(card).face == face {
        crate::layers::view(st)
            .get(&card)
            .map_or_else(Vec::new, collect)
    } else {
        crate::layers::proposed_face(st, card, face)
            .as_ref()
            .map_or_else(Vec::new, collect)
    }
}

/// The alternative costs of face `face` of the card (0: its front face), in printed order
/// (CLAUDE.md invariant 5). An alternative cost belongs to the face being cast (CR 601.2b,
/// 712.8c).
pub(crate) fn alternatives(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Vec<AbilityId> {
    let front = st.object(card).card;
    // CR 712.8d. Only front-face abilities specifically casting a
    // nonmodal card transformed or converted can supply this price.
    if face == 1 && st.catalog.get(front).layout == card_model::Layout::Transform {
        return crate::layers::abilities(st, card)
            .into_iter()
            .filter_map(|(id, a)| {
                matches!(
                    a,
                    AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::Disturb | AltKind::MoreThanMeetsTheEye,
                        ..
                    })
                )
                .then_some(id)
            })
            .collect();
    }
    let def = st.catalog.face(front, face);
    let mut out: Vec<AbilityId> = st
        .catalog
        .get(def)
        .abilities
        .iter()
        .enumerate()
        // D-322. The permission belongs to another permanent on
        // the battlefield. Never offer it as a cost printed on this spell.
        .filter(|(_, a)| {
            matches!(a, AbilityDef::AlternativeCost(cost) if !matches!(
                cost.kind, AltKind::MoreThanMeetsTheEye | AltKind::ResolvingLife | AltKind::LibraryTopLife | AltKind::LinkedExileLife | AltKind::ExileChoice(_) | AltKind::WithoutManaCost(_) | AltKind::LimitedPrice(_) | AltKind::FixedSpellPrice | AltKind::PermanentEnergyPrice | AltKind::Prowl(Some(_))
            ))
        })
        .map(|(i, _)| AbilityId::printed(def, i as u16))
        .collect();
    // CR 601.3e, 712.8c. A card may receive an alternative cost
    // as a split half, modal face, Adventure, or Omen in hand or in its graveyard.
    let grants = if face == st.object(card).face {
        crate::layers::chars(st, card).abilities
    } else if matches!(st.object(card).zone, Zone::Graveyard | Zone::Hand) {
        crate::layers::proposed_face(st, card, face).map_or_else(Vec::new, |c| c.abilities)
    } else {
        Vec::new()
    };
    // CR 113.2c. Identical grants from multiple copies of a source
    // remain separate abilities but offer the same casting decision.
    for id in grants {
        if id.granted
            && matches!(st.catalog.ability(id), AbilityDef::AlternativeCost(_))
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    if let Some((preview, spell)) = stack_price_preview(st, p, card, face) {
        for (id, ability) in crate::layers::abilities(&preview, spell) {
            if id.granted
                && let AbilityDef::AlternativeCost(alt) = ability
                && match alt.kind {
                    AltKind::GrantedBlitz { .. } | AltKind::Freerunning => true,
                    AltKind::WebSlinging => supports_tapped_return(st.catalog.get(def)),
                    // Offering and emerge would each need a separately
                    // reserved sacrifice and different forms of reduction.
                    AltKind::Emerge(_) => st.catalog.get(def).offering().is_none(),
                    _ => false,
                }
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
    }
    // CR 702.143e. The grant persists for every castable face independently
    // of its source after the card leaves the hand.
    if matches!(
        st.object(card).special_exile,
        Some(crate::objects::SpecialExile::ForetoldForLess { .. })
    ) {
        out.push(AbilityId::GRANTED_FORETELL);
    }
    // CR 702.170c–d. A card made plotted by another effect
    // may lack printed plot. Offer one cost for the selected face.
    if matches!(
        st.object(card).special_exile,
        Some(crate::objects::SpecialExile::Plotted { .. })
    ) && !out
        .iter()
        .any(|&id| matches!(alt_cost(st, id).kind, AltKind::Plot { .. }))
    {
        out.push(AbilityId::PLOTTED);
    }
    out
}

/// CR 106.6, 702.173a. Restricted mana can pay any price for a
/// spell with freerunning. Before announcement use the same grant
/// preview as the alternative price list. During payment consult the
/// actual spell so losing the grant is observed immediately.
pub(super) fn has_freerunning(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    abilities: &[AbilityId],
) -> bool {
    let is_freerunning = |&a: &AbilityId| {
        matches!(st.catalog.ability(a),
        AbilityDef::AlternativeCost(cost) if matches!(cost.kind, AltKind::Freerunning))
    };
    abilities.iter().any(is_freerunning)
        || (st.object(card).zone != Zone::Stack
            && stack_price_preview(st, p, card, face).is_some_and(|(preview, spell)| {
                crate::layers::chars(&preview, spell)
                    .abilities
                    .iter()
                    .any(is_freerunning)
            }))
}

/// CR 601.2a–b, 601.3e. A stack grant need not exist in
/// the previous zone. Only preview when a grant is active.
fn stack_price_preview(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> Option<(GameState, ObjectId)> {
    let view = crate::layers::view(st);
    let threshold = st
        .zones
        .battlefield
        .iter()
        .filter_map(|id| view.get(id))
        .filter(|c| c.controller == p)
        .flat_map(|c| &c.abilities)
        .filter_map(|&id| {
            let a = st.catalog.ability(id);
            let AbilityDef::Static {
                affected: card_model::Affected::InZones { cards, .. },
                ..
            } = a
            else {
                return None;
            };
            a.stack_price_grant(st.catalog.get(id.card))?;
            Some(cards.mana_value_min.unwrap_or(0))
        })
        .max()?;
    let (mut preview, spell) = super::cast::spell_preview(st, p, card, face, None);
    // CR 601.4. All supported grants have either no threshold
    // or a lower bound. Preview an X high enough to find each.
    // The actual price check and announcement enforce the bound
    // for the one instance selected by the caster.
    if threshold > 0
        && let Some(x @ 1..) = crate::layers::chars(&preview, spell).minimum_x_for_value(threshold)
    {
        crate::actions::execute(
            &mut preview,
            crate::actions::GameAction::SetStackChoices {
                object: spell,
                x,
                modes: Vec::new(),
                targets: Vec::new(),
                target_gaps: Default::default(),
            },
        );
    }
    Some((preview, spell))
}

/// D-072, D-087. A granted price can meet an additional cost on a
/// different card. Apply the same one-permanent-selection limit as
/// validation does to printed prices, before merging the costs.
fn supports_tapped_return(def: &card_model::CardDef) -> bool {
    let compatible = |c: &Cost| {
        c.return_to_hand.is_none()
            && c.sacrifice.is_none()
            && c.exile_permanents.is_none()
            && c.tap_others.is_none()
            && !c.discard_random
            && !c.forage
    };
    def.abilities.iter().all(|a| match a {
        AbilityDef::AdditionalCost(c) | AbilityDef::OptionalCost { cost: c, .. } => compatible(c),
        AbilityDef::AdditionalCostChoice(costs) => costs.iter().all(compatible),
        AbilityDef::SacrificeHalfOnCast(_) => false,
        _ => true,
    })
}

/// CR 118.9, 601.3. Prices compatible with an independent casting
/// permission. Exclude prices that require their own grant or trigger.
/// The caller still checks conditions and affordability.
pub(super) fn compatible_prices(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
) -> impl Iterator<Item = AbilityId> + '_ {
    alternatives(st, p, card, face)
        .into_iter()
        .chain(crate::players::matching_free_cost(st, p, card, face))
        .filter(|&id| {
            matches!(
                alt_cost(st, id).kind,
                AltKind::Rather
                    | AltKind::Evoke
                    | AltKind::Overload(_)
                    | AltKind::Cleave(_)
                    | AltKind::Dash { .. }
                    | AltKind::Blitz { .. }
                    | AltKind::GrantedBlitz { .. }
                    | AltKind::Mutate
                    | AltKind::Bestow { .. }
                    | AltKind::Sneak
                    | AltKind::Emerge(_)
                    | AltKind::WebSlinging
                    | AltKind::MoreThanMeetsTheEye
                    | AltKind::Spectacle
                    | AltKind::Freerunning
                    | AltKind::Prowl(None)
                    | AltKind::Impending { .. }
                    | AltKind::Warp { .. }
                    | AltKind::WithoutManaCost(
                        card_model::FreeCast::Subtype(_)
                            | card_model::FreeCast::CreatureSubtype(_)
                            | card_model::FreeCast::NextCreature(_)
                    )
            )
        })
}

pub(crate) fn alt_cost(st: &GameState, ability: AbilityId) -> &AltCost {
    match st.catalog.ability(ability) {
        AbilityDef::AlternativeCost(a) => a,
        other => unreachable!("not an alternative cost: {other:?}"),
    }
}

pub(super) fn sneak(st: &GameState, alt: Option<AbilityId>) -> bool {
    alt.is_some_and(|id| matches!(alt_cost(st, id).kind, AltKind::Sneak))
}

/// CR 702.103b–c. This is the granted ability, not the cost itself.
pub(crate) fn bestow(st: &GameState, alt: Option<AbilityId>) -> Option<AbilityId> {
    let id = alt?;
    let AltKind::Bestow { enchant } = alt_cost(st, id).kind else {
        return None;
    };
    Some(AbilityId::granted(id.card, enchant))
}

/// CR 601.3: may `p` begin to cast `card` from where it is with `ability`? `normally`
/// says whether they may cast it from there at all (their hand, their commander, a rule
/// such as "you may cast spells from your graveyard"). Flashback is itself the
/// permission to cast the card from its owner's graveyard (CR 702.34a), and only there;
/// warp works from hand or with an explicit graveyard extension. Other kinds work wherever the card may be cast.
/// The condition ("if you control a
/// commander", "if it's not your turn") is checked now, as casting begins.
pub(crate) fn may_begin(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    ability: AbilityId,
    normally: bool,
) -> bool {
    let a = alt_cost(st, ability);
    let o = st.object(card);
    if ability == AbilityId::AIRBEND {
        return o.owner == p
            && o.zone == Zone::Exile
            && o.special_exile == Some(crate::objects::SpecialExile::Airbent);
    }
    let from = match a.kind {
        AltKind::LimitedPrice(card_model::LimitedPrice::LinkedThisTurn(..)) => {
            crate::players::linked_price(st, p, card, face).is_some_and(|(_, id)| id == ability)
        }
        AltKind::LimitedPrice(_) | AltKind::FixedSpellPrice | AltKind::PermanentEnergyPrice => {
            normally
                && crate::players::battlefield_prices(st, p, card, face)
                    .iter()
                    .any(|&(_, id)| id == ability)
        }
        AltKind::ExileChoice(_) => {
            crate::players::exile_choices(st, p, card, face).contains(&ability)
        }
        AltKind::LinkedExileLife => crate::players::linked_life_cost(st, p, card) == Some(ability),
        AltKind::ResolvingLife => false,
        AltKind::LibraryTopLife => crate::players::library_life_cost(st, p, card) == Some(ability),
        AltKind::WithoutManaCost(
            card_model::FreeCast::Subtype(_)
            | card_model::FreeCast::CreatureSubtype(_)
            | card_model::FreeCast::NextCreature(_),
        ) => normally && crate::players::matching_free_cost(st, p, card, face) == Some(ability),
        AltKind::WithoutManaCost(_) => {
            crate::players::free_cast_cost(st, p, card, face) == Some(ability)
        }
        AltKind::Foretell => {
            o.owner == p
                && o.zone == Zone::Exile
                && match o.special_exile {
                    Some(crate::objects::SpecialExile::Foretold { turn }) => {
                        ability != AbilityId::GRANTED_FORETELL && turn < st.turn.turn_number
                    }
                    Some(crate::objects::SpecialExile::ForetoldForLess { turn }) => {
                        ability == AbilityId::GRANTED_FORETELL && turn < st.turn.turn_number
                    }
                    _ => false,
                }
        }
        // CR 702.170d. Flash cannot relax this explicit restriction.
        AltKind::Plot { .. } => {
            o.owner == p
                && o.zone == Zone::Exile
                && matches!(o.special_exile,Some(crate::objects::SpecialExile::Plotted{turn}) if turn<st.turn.turn_number)
                && super::cast::sorcery_timing(st, p)
        }
        // CR 702.185a. Even a warped card in exile can't use warp there.
        AltKind::Warp { .. } => {
            o.owner == p
                && match o.zone {
                    Zone::Hand => normally,
                    Zone::Graveyard => {
                        // CR 101.1, 113.6f. Both linked abilities must
                        // still be present in the graveyard.
                        let c = crate::layers::chars(st, card);
                        c.abilities.contains(&ability)
                            && c.abilities.iter().any(|id| {
                                matches!(st.catalog.ability(*id), AbilityDef::GraveyardWarp)
                            })
                    }
                    _ => false,
                }
        }
        // CR 702.35a. Offered only by its resolving trigger.
        AltKind::Madness { .. } | AltKind::Miracle { .. } | AltKind::ReducedMiracle { .. } => false,
        AltKind::Prowl(grant) => {
            normally
                && st.combat_damage_types_this_turn.enables_prowl(
                    st.turn.active,
                    p,
                    &crate::layers::chars_as(st, card, face),
                )
                && (grant.is_none()
                    || crate::players::battlefield_prices(st, p, card, face)
                        .iter()
                        .any(|&(_, id)| id == ability))
        }
        AltKind::Freerunning => normally && st.player(p).enabled_freerunning_this_turn,
        // CR 702.137a. The event is what matters. An opponent
        // who has since left still counts this turn.
        AltKind::Spectacle => {
            normally
                && st
                    .players
                    .iter()
                    .any(|other| other.id != p && other.life_lost_this_turn > 0)
        }
        AltKind::Sneak => {
            // CR 118.9d. A grant cannot displace a separate mandatory return.
            if ability.granted && st.catalog.get(st.catalog.face(o.card,face)).abilities.iter()
                .any(|a|matches!(a,AbilityDef::AdditionalCost(cost) if cost.return_to_hand.is_some())) {
                return false;
            }
            normally
                || (o.owner == p
                    && o.zone == Zone::Graveyard
                    && crate::layers::chars_as(st, card, face).is(card_model::CardType::Creature)
                    && crate::players::in_force(st).iter().any(|r| {
                        r.about(p) && matches!(r.rule, card_model::PlayerRule::GraveyardSneak)
                    }))
        }
        AltKind::Mayhem => {
            o.owner == p
                && o.zone == Zone::Graveyard
                && o.arrived.discarded
                && o.arrived.turn == st.turn.turn_number
        }
        AltKind::GraveyardExile { .. }
        | AltKind::Flashback
        | AltKind::CommanderReducedFlashback
        | AltKind::Harmonize
        | AltKind::Disturb
        | AltKind::Escape { .. } => o.owner == p && o.zone == Zone::Graveyard,
        _ => normally,
    };
    from && crate::triggers::condition_holds(st, a.only_if.as_ref(), p, card)
}

/// CR 601.2f, 118.9c–d: the spell's cost with the alternative cost `ability` chosen: its
/// mana part replaces the mana cost (none: "without paying its mana cost"); its other parts
/// are paid together with the spell's additional costs. Overload and cleave change
/// the instructions used for target selection (CR 702.96c, 702.148).
pub(super) fn apply(
    st: &GameState,
    ability: AbilityId,
    mana: &mut Option<ManaCost>,
    body: &mut Option<Body>,
    extra: &mut Cost,
) {
    let a = alt_cost(st, ability);
    // CR 107.3b, 118.9d, 202.3. Use the mana value of the
    // proposed face, with X zero. Additional costs still apply.
    if matches!(
        a.kind,
        AltKind::LibraryTopLife
            | AltKind::ResolvingLife
            | AltKind::LinkedExileLife
            | AltKind::ExileChoice(card_model::ExileChoice::Life)
    ) || matches!(a.kind,AltKind::LimitedPrice(price) if price.life())
    {
        extra.life = extra
            .life
            .saturating_add(mana.as_ref().map_or(0, ManaCost::mana_value));
    }
    if (ability == AbilityId::AIRBEND
        || matches!(a.kind, AltKind::Plot { .. })
        || matches!(
            a.kind,
            AltKind::LibraryTopLife
                | AltKind::ResolvingLife
                | AltKind::LinkedExileLife
                | AltKind::ExileChoice(_)
                | AltKind::WithoutManaCost(_)
                | AltKind::LimitedPrice(_)
                | AltKind::FixedSpellPrice
                | AltKind::PermanentEnergyPrice
                | AltKind::Prowl(_)
        )
        || (ability.granted && matches!(a.kind, AltKind::Miracle { .. })))
        && mana.as_ref().is_some_and(ManaCost::has_x)
    {
        extra.life_x = false;
        if extra.exile_x() {
            extra.exile_from_graveyard = None;
        }
    }
    // "The flashback cost is equal to that card's mana cost": the mana cost stays.
    if ability == AbilityId::GRANTED_FORETELL {
        *mana = mana.as_ref().map(ManaCost::granted_foretell);
    } else if let AltKind::ReducedMiracle { reduction, .. } = a.kind {
        *mana = mana.as_ref().map(|m| m.reduced_generic(reduction));
    } else if !a.own_mana {
        *mana = a.cost.mana.clone();
    }
    *extra = a
        .cost
        .with(extra)
        .expect("card-db refuses an alternative cost that clashes with the additional cost");
    if matches!(a.kind, AltKind::Bestow { .. } | AltKind::Mutate) {
        *body = Some(Body::Effect(card_model::Mode {
            targets: alloc::vec![if matches!(a.kind, AltKind::Mutate) {
                card_model::TargetFilter::Mutate
            } else {
                card_model::TargetFilter::Creature
            }],
            groups: Vec::new(),
            effect: card_model::Effect::Seq(Vec::new()),
        }));
    }
    if let AltKind::Overload(b) | AltKind::Cleave(b) = &a.kind {
        *body = Some(b.clone());
    }
}

/// What the spell `spell` on the stack does: its text, as changed by the alternative cost
/// it was cast with (CR 702.96c, 702.148, 707.10).
pub(crate) fn spell_body(st: &GameState, spell: ObjectId) -> Option<Body> {
    if let Some(a) = st.stack_object(spell).and_then(|s| s.alt)
        && let AltKind::Overload(b) | AltKind::Cleave(b) = &alt_cost(st, a).kind
    {
        return Some(b.clone());
    }
    // CR 702.33g,707.10. A copy keeps the same targeting instruction.
    if st.stack_object(spell)?.kicked()
        && let Some(b) = st.card_def(spell).kicked_spell()
    {
        return Some(b.clone());
    }
    // CR 608.2b, 702.174b. The recipient isn't a target. Only a spell
    // that resolves gives anything. Run the gift as its first instruction
    // so it shares normal replacement handling and the same stack source.
    if matches!(
        st.stack_object(spell)?.optional,
        Some(card_model::OptionalCostKind::Gift(_))
    ) {
        use card_model::Effect;
        let (gift, Body::Effect(mode)) = st.card_def(spell).gift()? else {
            unreachable!("gift requires a nonmodal spell")
        };
        let give = gift.effect();
        let mut mode = mode.clone();
        mode.effect = Effect::Seq(alloc::vec![give, mode.effect]);
        return Some(Body::Effect(mode));
    }
    st.card_def(spell).spell_ability().cloned()
}

/// CR 702.34a, 702.180a: flashback or harmonize, which exiles the card
/// instead of putting it anywhere else as it leaves the stack.
pub(crate) fn exiled_on_leaving(st: &GameState, spell: ObjectId) -> Option<AbilityId> {
    let o = st.objects.get(&spell)?;
    if o.zone != Zone::Stack {
        return None;
    }
    let a = st.stack_object(spell)?.alt?;
    matches!(
        alt_cost(st, a).kind,
        AltKind::Flashback | AltKind::CommanderReducedFlashback | AltKind::Harmonize
    )
    .then_some(a)
}

/// The chosen cost is known before payment and later by the permanent
/// the spell became (CR 400.7d, 702.74a, 702.109a).
pub(super) fn chosen(st: &GameState, alt: Option<AbilityId>, kind: AltKindName) -> bool {
    alt.is_some_and(|a| {
        matches!(
            (kind, &alt_cost(st, a).kind),
            (AltKindName::Rather, AltKind::Rather)
                | (AltKindName::Prowl, AltKind::Prowl(_))
                | (AltKindName::Evoke, AltKind::Evoke)
                | (AltKindName::Dash, AltKind::Dash { .. })
                | (
                    AltKindName::Blitz,
                    AltKind::Blitz { .. } | AltKind::GrantedBlitz { .. }
                )
                | (AltKindName::Escape, AltKind::Escape { .. })
        )
    })
}

/// CR 400.7d, 702.176a. The original spell's alternative
/// choice follows only the permanent that spell becomes.
pub(crate) fn impending_paid(st: &GameState, object: ObjectId) -> bool {
    st.stack_object(object)
        .and_then(|spell| spell.alt)
        .or_else(|| st.objects.get(&object).and_then(|o| o.cast_with))
        .is_some_and(|id| matches!(alt_cost(st, id).kind, AltKind::Impending { .. }))
}

pub(crate) fn impending(st: &GameState, object: ObjectId) -> bool {
    st.objects.get(&object).is_some_and(|o| {
        o.zone == Zone::Battlefield && o.counters_of(card_model::CounterKind::TIME) > 0
    }) && impending_paid(st, object)
}

pub(crate) fn cast_for(st: &GameState, object: ObjectId, kind: AltKindName) -> bool {
    let Some(o) = st.objects.get(&object) else {
        return false;
    };
    // CR 702.152b. A printed blitz ability checks only its
    // own payment. A paid grant supplies a separate static ability.
    if kind == AltKindName::Blitz {
        return chosen(st, o.cast_with.filter(|a| !a.granted), kind);
    }
    if kind == AltKindName::Prowl {
        return chosen(
            st,
            st.stack_object(object).and_then(|s| s.alt).or(o.cast_with),
            kind,
        );
    }
    if kind == AltKindName::Rather {
        // CR 118.9, 707.10 (2026-11-06). A copy keeps the choice.
        // Another effect allowing a free cast is a different price.
        let alt = st.stack_object(object).and_then(|s| s.alt);
        return chosen(st, alt.filter(|a| !a.granted), kind);
    }
    if kind == AltKindName::Escape {
        // CR 702.138b. A copied spell wasn't cast. Use the actual
        // stack choice until the permanent inherits it (400.7d).
        return o.arrived.cast.is_some_and(|c| c.from == Zone::Graveyard)
            && !o.spell_copy
            && chosen(
                st,
                st.stack_object(object).and_then(|s| s.alt).or(o.cast_with),
                kind,
            );
    }
    chosen(st, o.cast_with, kind)
}

/// CR 400.7b, 611.3d. Only the battlefield ability persists.
/// The stack ability is checked separately as the spell resolves.
pub(super) fn grant_paid_blitz(
    st: &mut GameState,
    spell: ObjectId,
    player: PlayerId,
    alt: AbilityId,
) {
    if let AltKind::GrantedBlitz { battlefield, .. } = alt_cost(st, alt).kind {
        crate::actions::execute(
            st,
            crate::actions::GameAction::GrantSpell {
                spell,
                source: ObjectId(alt.gained_from.expect("blitz grantor")),
                controller: player,
                effects: alloc::vec![card_model::ContinuousEffect::GrantAbilities(alloc::vec![
                    battlefield
                ])],
                until_end_of_turn: false,
                card: alt.card,
            },
        );
    }
}

/// CR 608.3g, 707.10. This ability of the resolving spell generates
/// a delayed trigger. A spell copy retains the choice of cost.
pub(super) fn permanent_delay(st: &GameState, spell: ObjectId) -> Option<AbilityId> {
    let alt = st.stack_object(spell)?.alt?;
    let end_step = match alt_cost(st, alt).kind {
        AltKind::Dash { end_step }
        | AltKind::Blitz { end_step, .. }
        | AltKind::GrantedBlitz { end_step, .. } => end_step,
        AltKind::Warp { end, .. } => end,
        _ => return None,
    };
    crate::layers::chars(st, spell)
        .abilities
        .contains(&alt)
        .then_some(AbilityId::granted(alt.card, end_step))
}
